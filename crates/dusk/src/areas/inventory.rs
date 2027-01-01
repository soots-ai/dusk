//! The inventory register: systems, third parties, data and operations, under `/api/inventory`.
//! See docs/inventory.md.

use std::{collections::HashSet, future::Future, sync::Arc};

use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::StatusCode,
    response::Response,
    routing::get,
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use tokio::time::timeout;
use uuid::Uuid;

use super::{Area, Server};
use crate::{
    refusal::{self, Guard},
    registry::{self, RecordRef, RecordType, Registration},
    sign_in::{self, Unavailable},
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

/// The one workspace of the deployment. There is no record of it yet.
const WORKSPACE: Uuid = Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_0001);
/// The most characters a name and a description can have.
const NAME_LIMIT: usize = 200;
const DESCRIPTION_LIMIT: usize = 10_000;

const fn record_type(name: &'static str) -> RecordType {
    RecordType {
        name,
        table: "inventory_record",
    }
}

/// One record type for each kind of record.
const SYSTEM: RecordType = record_type("system");
const THIRD_PARTY: RecordType = record_type("third_party");
const DATA: RecordType = record_type("data");
const OPERATION: RecordType = record_type("operation");

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    System,
    ThirdParty,
    Data,
    Operation,
}

impl Kind {
    fn record_type(self) -> &'static RecordType {
        match self {
            Self::System => &SYSTEM,
            Self::ThirdParty => &THIRD_PARTY,
            Self::Data => &DATA,
            Self::Operation => &OPERATION,
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Criticality {
    High,
    Medium,
    Low,
    Unknown,
}

impl Criticality {
    fn stored(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Lifecycle {
    Planned,
    InUse,
    Retired,
}

impl Lifecycle {
    fn stored(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::InUse => "in_use",
            Self::Retired => "retired",
        }
    }
}

/// What a person fills in, apart from what the record is.
#[derive(Deserialize)]
struct Fields {
    name: String,
    #[serde(default)]
    description: String,
    criticality: Criticality,
    lifecycle: Lifecycle,
}

/// A new record.
#[derive(Deserialize)]
struct New {
    kind: Kind,
    #[serde(flatten)]
    fields: Fields,
}

/// A record as the register shows it. A person is named by email address.
#[derive(Serialize, sqlx::FromRow)]
struct Item {
    id: Uuid,
    kind: String,
    name: String,
    description: String,
    criticality: String,
    lifecycle: String,
    /// The owner that the resource registry names.
    owner: String,
    created_by: String,
    /// The day in UTC, as `YYYY-MM-DD`.
    created_on: String,
    changed_by: String,
    changed_on: String,
}

const ITEMS: &str = "SELECT record.id, record.kind, record.name, record.description, \
            record.criticality, record.lifecycle, \
            owner.email AS owner, creator.email AS created_by, \
            to_char(record.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS created_on, \
            changer.email AS changed_by, \
            to_char(record.changed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS changed_on \
     FROM inventory_record record \
     JOIN resource_registry registry \
       ON registry.record_type = record.kind AND registry.record_id = record.id \
     JOIN person owner ON owner.id = registry.owner_id \
     JOIN person creator ON creator.id = record.created_by \
     JOIN person changer ON changer.id = record.changed_by";

fn routes(server: &Server) -> Router {
    Router::new()
        .route("/api/inventory", get(list).post(add))
        .route("/api/inventory/{id}", get(open).put(edit))
        .with_state(Guard::shipped(Arc::clone(&server.sign_in)))
}

/// `GET /api/inventory`: the records that the person may view, oldest first.
async fn list(State(guard): State<Guard>, jar: CookieJar) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "view").await?;
    let items = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let mut visible = HashSet::new();
        for record_type in [&SYSTEM, &THIRD_PARTY, &DATA, &OPERATION] {
            let links = registry::list(
                &mut connection,
                &guard.authorization,
                person.id,
                record_type,
                WORKSPACE,
            )
            .await
            .map_err(|_| Unavailable("the records could not be read"))?;
            visible.extend(links.into_iter().map(|link| link.id));
        }
        let statement = format!("{ITEMS} ORDER BY record.created_at, record.id");
        let mut items: Vec<Item> = sqlx::query_as(AssertSqlSafe(statement))
            .fetch_all(&mut connection)
            .await?;
        items.retain(|item| visible.contains(&item.id));
        let _ = connection.close().await;
        Ok(items)
    })
    .await?;
    Ok(sign_in::private(Json(items)))
}

/// `POST /api/inventory`: adds a record and registers it.
async fn add(
    State(guard): State<Guard>,
    jar: CookieJar,
    body: Result<Json<New>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "edit_records").await?;
    let New { kind, fields } = read(body)?;
    let fields = checked(fields)?;
    let item = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let record = RecordRef::new(kind.record_type().name, Uuid::now_v7());
        let mut transaction = connection.begin().await?;
        sqlx::query(
            "INSERT INTO inventory_record \
                 (id, kind, name, description, criticality, lifecycle, created_by, changed_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $7)",
        )
        .bind(record.id)
        .bind(kind.record_type().name)
        .bind(&fields.name)
        .bind(&fields.description)
        .bind(fields.criticality.stored())
        .bind(fields.lifecycle.stored())
        .bind(person.id)
        .execute(&mut *transaction)
        .await?;
        let registration = Registration {
            record: record.clone(),
            workspace: WORKSPACE,
            parent: None,
            owner: person.id,
            attributes: Default::default(),
        };
        registry::register(&mut transaction, &registration)
            .await
            .map_err(|_| Unavailable("the record could not be registered"))?;
        transaction.commit().await?;
        let item = item(&mut connection, record.id).await?;
        let _ = connection.close().await;
        Ok(item)
    })
    .await?;
    Ok(sign_in::private((StatusCode::CREATED, Json(item))))
}

/// `GET /api/inventory/{id}`: one record.
async fn open(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let (id, record_type) = find(&guard, &id).await?;
    guard
        .require_on_record(person.id, record_type, id, "view")
        .await?;
    let item = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let item = item(&mut connection, id).await?;
        let _ = connection.close().await;
        Ok(item)
    })
    .await?;
    Ok(sign_in::private(Json(item)))
}

/// `PUT /api/inventory/{id}`: changes what was filled in. What the record is stays.
async fn edit(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
    body: Result<Json<Fields>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let (id, record_type) = find(&guard, &id).await?;
    guard
        .require_on_record(person.id, record_type, id, "edit_records")
        .await?;
    let fields = checked(read(body)?)?;
    let item = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        sqlx::query(
            "UPDATE inventory_record SET name = $2, description = $3, criticality = $4, \
                 lifecycle = $5, changed_by = $6, changed_at = now() \
             WHERE id = $1",
        )
        .bind(id)
        .bind(&fields.name)
        .bind(&fields.description)
        .bind(fields.criticality.stored())
        .bind(fields.lifecycle.stored())
        .bind(person.id)
        .execute(&mut connection)
        .await?;
        let item = item(&mut connection, id).await?;
        let _ = connection.close().await;
        Ok(item)
    })
    .await?;
    Ok(sign_in::private(Json(item)))
}

/// The record at the address `id` and its type, or the answer for a record that does not exist.
async fn find(guard: &Guard, id: &str) -> Result<(Uuid, &'static RecordType), Response> {
    let id: Uuid = id.parse().map_err(|_| refusal::not_found())?;
    let kind: Option<String> = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let kind = sqlx::query_scalar("SELECT kind FROM inventory_record WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut connection)
            .await?;
        let _ = connection.close().await;
        Ok(kind)
    })
    .await?;
    let record_type = [&SYSTEM, &THIRD_PARTY, &DATA, &OPERATION]
        .into_iter()
        .find(|record_type| kind.as_deref() == Some(record_type.name));
    record_type
        .map(|record_type| (id, record_type))
        .ok_or_else(refusal::not_found)
}

async fn item(connection: &mut PgConnection, id: Uuid) -> Result<Item, Unavailable> {
    let statement = format!("{ITEMS} WHERE record.id = $1");
    Ok(sqlx::query_as(AssertSqlSafe(statement))
        .bind(id)
        .fetch_one(connection)
        .await?)
}

/// What `work` gives, or 503 when the database does not give it in time.
async fn within<T>(work: impl Future<Output = Result<T, Unavailable>>) -> Result<T, Response> {
    let done = timeout(sign_in::LIMIT, work).await;
    done.unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| {
            tracing::warn!("the inventory could not be used: {why}");
            sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
        })
}

/// The body of a request. Read only once the person is allowed to send it.
fn read<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, Response> {
    body.map(|Json(body)| body)
        .map_err(|rejection| sign_in::private((rejection.status(), "Not a record.\n")))
}

/// The fields as they are stored, or 422 with the reason they cannot be.
fn checked(mut fields: Fields) -> Result<Fields, Response> {
    fields.name = fields.name.trim().to_string();
    let reason = if fields.name.is_empty() {
        "name_required"
    } else if fields.name.chars().count() > NAME_LIMIT {
        "name_too_long"
    } else if fields.description.chars().count() > DESCRIPTION_LIMIT {
        "description_too_long"
    } else if fields.name.contains('\0') || fields.description.contains('\0') {
        // PostgreSQL stores no such character.
        "unreadable_text"
    } else {
        return Ok(fields);
    };
    let body = Json(json!({ "reason": reason }));
    Err(sign_in::private((StatusCode::UNPROCESSABLE_ENTITY, body)))
}
