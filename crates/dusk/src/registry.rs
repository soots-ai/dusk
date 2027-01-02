//! The resource registry: one row for every record that can be linked or guarded, so that the
//! policy interface decides on any record without knowing its table.
//!
//! [`register`], [`change`] and [`remove`] take the transaction that writes the record, so the
//! record and its row are committed together or not at all. [`resolve`], [`list`] and [`count`]
//! give a person only the records that the person may [`VIEW`]. A record that is hidden, one that
//! does not exist and one that cannot be decided all give the same answer. [`access`] tells them
//! apart, for an endpoint that records a refusal.
//!
//! What the policies see:
//!
//! - The action is `view`, or what [`access`] is asked, of a `Person` on a `Record`, with an
//!   empty context.
//! - A `Person` has the person's id as its id, and no attributes. The person who asks is in the
//!   `Role` that is active for them, when there is one.
//! - A `Record` of any type has the id `<type>:<id>`, such as `note:0190…`, and the attributes
//!   `type` (a `String`), `workspace` (the workspace's id, a `String`), `owner` (a `Person`) and,
//!   when it has one, `parent` (a `Record`). The attributes it was registered with come on top,
//!   each a `Bool`, `Long` or `String`.
//!
//! In Cedar's schema syntax, with one such attribute of the program's choice, `locked`:
//!
//! ```text
//! entity Role;
//! entity Person in [Role];
//! entity Record {
//!     type: String, workspace: String, owner: Person, parent?: Record, locked?: Bool
//! };
//! action view appliesTo { principal: Person, resource: Record };
//! ```
//!
//! The parent, its parent and so on are loaded with their attributes. A record whose chain of
//! parents has one that is not registered, or runs in a circle, is denied.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use sqlx::{types::Json, AssertSqlSafe, PgConnection, Postgres, Transaction};
use uuid::Uuid;

use crate::authorization::{roles, Authorization, Entity, EntityRef, Question, Value};

/// The one workspace of the deployment. There is no record of it yet.
pub(crate) const WORKSPACE: Uuid = Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_0001);
/// The action that a link, a list and a count ask for.
const VIEW: &str = "view";
/// The names the registry gives itself, which no other attribute can have.
const RESERVED: [&str; 4] = ["type", "workspace", "owner", "parent"];

/// A type of record with a title. Its table has the columns `id uuid` and `title text`.
pub(crate) struct RecordType {
    /// What the registry calls the type.
    pub(crate) name: &'static str,
    /// The type's own table.
    pub(crate) table: &'static str,
}

/// Names one record. Ids are unique within a type.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct RecordRef {
    pub(crate) record_type: String,
    pub(crate) id: Uuid,
}

impl RecordRef {
    pub(crate) fn new(record_type: impl Into<String>, id: Uuid) -> Self {
        Self {
            record_type: record_type.into(),
            id,
        }
    }

    fn entity(&self) -> EntityRef {
        EntityRef::new("Record", format!("{}:{}", self.record_type, self.id))
    }
}

/// An attribute of a record for the policies.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Attribute {
    Bool(bool),
    Long(i64),
    String(String),
}

/// What the registry holds about one record.
#[derive(Clone, Debug)]
pub(crate) struct Registration {
    pub(crate) record: RecordRef,
    pub(crate) workspace: Uuid,
    pub(crate) parent: Option<RecordRef>,
    pub(crate) owner: Uuid,
    /// None of them is named `type`, `workspace`, `owner` or `parent`.
    pub(crate) attributes: BTreeMap<String, Attribute>,
}

/// A link to a record that the person may view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Link {
    pub(crate) id: Uuid,
    pub(crate) title: String,
}

/// What a record is to a person who asks to do something with it.
#[derive(Debug)]
pub(crate) enum Access {
    /// There is no such record.
    Missing,
    /// The person may not view it, or that cannot be decided. They are answered as when it is
    /// missing.
    Hidden,
    /// The person may view it, but not do what they asked.
    Refused,
    Allowed(Link),
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("the record is already registered")]
    AlreadyRegistered,
    #[error("the record is not registered")]
    NotRegistered,
    #[error("the owner is removed")]
    RemovedOwner,
    #[error("an attribute cannot be named \"{0}\"")]
    ReservedAttribute(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Registers a new record, in the transaction that writes it.
pub(crate) async fn register(
    transaction: &mut Transaction<'_, Postgres>,
    registration: &Registration,
) -> Result<(), Error> {
    let written = write(
        transaction,
        "INSERT INTO resource_registry \
             (record_type, record_id, workspace_id, parent_type, parent_id, owner_id, attributes) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (record_type, record_id) DO NOTHING",
        registration,
    )
    .await?;
    written.then_some(()).ok_or(Error::AlreadyRegistered)
}

/// Replaces what is registered about a record, in the transaction that changes it.
pub(crate) async fn change(
    transaction: &mut Transaction<'_, Postgres>,
    registration: &Registration,
) -> Result<(), Error> {
    let written = write(
        transaction,
        "UPDATE resource_registry SET workspace_id = $3, parent_type = $4, parent_id = $5, \
             owner_id = $6, attributes = $7 \
         WHERE record_type = $1 AND record_id = $2",
        registration,
    )
    .await?;
    written.then_some(()).ok_or(Error::NotRegistered)
}

/// Runs a statement that writes one row from `registration`. Returns whether it wrote it.
async fn write(
    transaction: &mut Transaction<'_, Postgres>,
    statement: &'static str,
    registration: &Registration,
) -> Result<bool, Error> {
    let reserved = |name: &&String| RESERVED.contains(&name.as_str());
    if let Some(name) = registration.attributes.keys().find(reserved) {
        return Err(Error::ReservedAttribute(name.clone()));
    }
    // Held until the record is written: a removal of the owner waits, or is waited for.
    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM person WHERE id = $1 FOR SHARE")
            .bind(registration.owner)
            .fetch_optional(&mut **transaction)
            .await?;
    if status.as_deref() == Some("removed") {
        return Err(Error::RemovedOwner);
    }
    let parent = registration.parent.as_ref();
    let done = sqlx::query(statement)
        .bind(&registration.record.record_type)
        .bind(registration.record.id)
        .bind(registration.workspace)
        .bind(parent.map(|parent| &parent.record_type))
        .bind(parent.map(|parent| parent.id))
        .bind(registration.owner)
        .bind(Json(&registration.attributes))
        .execute(&mut **transaction)
        .await?;
    Ok(done.rows_affected() == 1)
}

/// Gives every record of `from`, of whatever type, to `to`.
pub(crate) async fn hand_over(
    transaction: &mut Transaction<'_, Postgres>,
    from: Uuid,
    to: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE resource_registry SET owner_id = $2 WHERE owner_id = $1")
        .bind(from)
        .bind(to)
        .execute(&mut **transaction)
        .await?;
    Ok(())
}

/// Removes a record from the registry, in the transaction that removes it.
pub(crate) async fn remove(
    transaction: &mut Transaction<'_, Postgres>,
    record: &RecordRef,
) -> Result<(), Error> {
    let done =
        sqlx::query("DELETE FROM resource_registry WHERE record_type = $1 AND record_id = $2")
            .bind(&record.record_type)
            .bind(record.id)
            .execute(&mut **transaction)
            .await?;
    (done.rows_affected() == 1)
        .then_some(())
        .ok_or(Error::NotRegistered)
}

/// The link to one record, or `None` when `person` may not view it or there is no such record.
pub(crate) async fn resolve(
    connection: &mut PgConnection,
    authorization: &Authorization,
    person: Uuid,
    record_type: &RecordType,
    id: Uuid,
) -> Result<Option<Link>, Error> {
    let access = access(connection, authorization, person, record_type, id, VIEW).await?;
    Ok(match access {
        Access::Allowed(link) => Some(link),
        Access::Missing | Access::Hidden | Access::Refused => None,
    })
}

/// Whether `person` may do `action` on one record. Doing anything with it takes [`VIEW`] too.
pub(crate) async fn access(
    connection: &mut PgConnection,
    authorization: &Authorization,
    person: Uuid,
    record_type: &RecordType,
    id: Uuid,
    action: &str,
) -> Result<Access, Error> {
    let person = roles::person(connection, person).await?;
    let rows = load(connection, record_type, Wanted::One(id)).await?;
    let record = RecordRef::new(record_type.name, id);
    let Some(title) = rows.get(&record).and_then(|row| row.title.clone()) else {
        return Ok(Access::Missing);
    };
    if !may(authorization, &person, &rows, &record, VIEW).await {
        return Ok(Access::Hidden);
    }
    if action != VIEW && !may(authorization, &person, &rows, &record, action).await {
        return Ok(Access::Refused);
    }
    Ok(Access::Allowed(Link { id, title }))
}

/// The records of a type in a workspace that `person` may view, ordered by id.
pub(crate) async fn list(
    connection: &mut PgConnection,
    authorization: &Authorization,
    person: Uuid,
    record_type: &RecordType,
    workspace: Uuid,
) -> Result<Vec<Link>, Error> {
    let person = roles::person(connection, person).await?;
    let rows = load(connection, record_type, Wanted::Workspace(workspace)).await?;
    // The parents that were loaded along can be of the same type, but of another workspace.
    let mut records: Vec<&RecordRef> = rows
        .iter()
        .filter(|(record, row)| {
            record.record_type == record_type.name && row.workspace == workspace
        })
        .map(|(record, _)| record)
        .collect();
    records.sort();
    let mut links = Vec::new();
    for record in records {
        links.extend(link(authorization, &person, &rows, record).await);
    }
    Ok(links)
}

/// How many records [`list`] gives.
pub(crate) async fn count(
    connection: &mut PgConnection,
    authorization: &Authorization,
    person: Uuid,
    record_type: &RecordType,
    workspace: Uuid,
) -> Result<usize, Error> {
    let links = list(connection, authorization, person, record_type, workspace).await?;
    Ok(links.len())
}

#[derive(Clone, Copy)]
enum Wanted {
    One(Uuid),
    Workspace(Uuid),
}

/// A registry row, with the record's title when it is of the type that was asked for.
struct Row {
    workspace: Uuid,
    parent: Option<RecordRef>,
    owner: Uuid,
    attributes: BTreeMap<String, Attribute>,
    title: Option<String>,
}

#[derive(sqlx::FromRow)]
struct Columns {
    record_type: String,
    record_id: Uuid,
    workspace_id: Uuid,
    parent_type: Option<String>,
    parent_id: Option<Uuid>,
    owner_id: Uuid,
    attributes: Json<BTreeMap<String, Attribute>>,
    title: Option<String>,
}

/// The rows of the wanted records and of all their parents, with the titles, in one statement: so
/// a decision and the title it gives away are of the same moment.
async fn load(
    connection: &mut PgConnection,
    record_type: &RecordType,
    wanted: Wanted,
) -> Result<HashMap<RecordRef, Row>, Error> {
    let (column, value) = match wanted {
        Wanted::One(id) => ("record_id", id),
        Wanted::Workspace(workspace) => ("workspace_id", workspace),
    };
    // UNION drops a row that is there already, so parents in a circle end the recursion.
    let statement = format!(
        "WITH RECURSIVE chain AS ( \
             SELECT record_type, record_id, workspace_id, parent_type, parent_id, owner_id, \
                    attributes \
             FROM resource_registry WHERE record_type = $1 AND {column} = $2 \
           UNION \
             SELECT parent.record_type, parent.record_id, parent.workspace_id, \
                    parent.parent_type, parent.parent_id, parent.owner_id, parent.attributes \
             FROM resource_registry parent JOIN chain \
               ON parent.record_type = chain.parent_type AND parent.record_id = chain.parent_id \
         ) \
         SELECT chain.*, titled.title FROM chain \
         LEFT JOIN {table} titled ON chain.record_type = $1 AND titled.id = chain.record_id",
        table = record_type.table,
    );
    // Only the column and the table are put into the text, and both come from the program.
    let rows: Vec<Columns> = sqlx::query_as(AssertSqlSafe(statement))
        .bind(record_type.name)
        .bind(value)
        .fetch_all(connection)
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let parent = row
                .parent_type
                .zip(row.parent_id)
                .map(|(record_type, id)| RecordRef::new(record_type, id));
            (
                RecordRef::new(row.record_type, row.record_id),
                Row {
                    workspace: row.workspace_id,
                    parent,
                    owner: row.owner_id,
                    attributes: row.attributes.0,
                    title: row.title,
                },
            )
        })
        .collect())
}

/// The link to `record`, when it is there and `person` may view it.
async fn link(
    authorization: &Authorization,
    person: &[Entity],
    rows: &HashMap<RecordRef, Row>,
    record: &RecordRef,
) -> Option<Link> {
    let title = rows.get(record)?.title.as_ref()?;
    let allowed = may(authorization, person, rows, record, VIEW).await;
    allowed.then(|| Link {
        id: record.id,
        title: title.clone(),
    })
}

/// Whether the policies let `person` do `action` on `record`. A record that cannot be decided is
/// denied.
async fn may(
    authorization: &Authorization,
    person: &[Entity],
    rows: &HashMap<RecordRef, Row>,
    record: &RecordRef,
    action: &str,
) -> bool {
    match question(person, rows, record, action) {
        Some(question) => authorization.decide(question).await.is_allowed(),
        None => false,
    }
}

/// May `person` do `action` on `record`? The first entity of `person` is the person. `None` when
/// the record's chain of parents is broken or runs in a circle.
fn question(
    person: &[Entity],
    rows: &HashMap<RecordRef, Row>,
    record: &RecordRef,
    action: &str,
) -> Option<Question> {
    let principal = person.first()?.uid.clone();
    let mut owners = HashSet::new();
    let mut entities = Vec::new();
    let mut seen = HashSet::new();
    let mut next = Some(record);
    while let Some(record) = next {
        if !seen.insert(record) {
            return None;
        }
        let row = rows.get(record)?;
        let owner = EntityRef::new("Person", row.owner.to_string());
        owners.insert(owner.clone());
        let mut attributes: BTreeMap<String, Value> = row
            .attributes
            .iter()
            .map(|(name, attribute)| {
                let value = match attribute {
                    Attribute::Bool(value) => Value::Bool(*value),
                    Attribute::Long(value) => Value::Long(*value),
                    Attribute::String(value) => Value::String(value.clone()),
                };
                (name.clone(), value)
            })
            .collect();
        let mut set = |name: &str, value| attributes.insert(name.to_string(), value);
        set("type", Value::String(record.record_type.clone()));
        set("workspace", Value::String(row.workspace.to_string()));
        set("owner", Value::Entity(owner));
        if let Some(parent) = &row.parent {
            set("parent", Value::Entity(parent.entity()));
        }
        entities.push(Entity {
            uid: record.entity(),
            parents: Vec::new(),
            attributes,
        });
        next = row.parent.as_ref();
    }
    // The person who asks can own a record too, and is given once.
    owners.remove(&principal);
    entities.extend(owners.into_iter().map(|uid| Entity {
        uid,
        parents: Vec::new(),
        attributes: BTreeMap::new(),
    }));
    entities.extend_from_slice(person);
    Some(Question {
        principal,
        action: action.to_string(),
        resource: record.entity(),
        context: BTreeMap::new(),
        entities,
    })
}

#[cfg(test)]
pub(crate) mod tests;
