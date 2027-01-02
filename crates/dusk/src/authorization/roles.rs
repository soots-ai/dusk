//! The roles, the one table of what each may do, and the policies the server ships, which follow
//! from that table. A person holds at most one active role: a row of the table `role_assignment`
//! without `ended_at`. See docs/sign-in.md.

use std::collections::{BTreeMap, BTreeSet};

use sqlx::PgConnection;
use uuid::Uuid;

use super::{Authorization, Entity, EntityRef, Question};

// The names of the roles stay in this module: code elsewhere asks for a capability.
const ADMINISTRATOR: &str = "administrator";

/// Changing the status of a task. No capability of the table: whose task it is counts too.
pub(crate) const CHANGE_TASK_STATUS: &str = "change_task_status";

/// Each role and its capabilities. Nothing else says what a role may do: a new role is a new row.
const TABLE: &[(&str, &[&str])] = &[
    (
        ADMINISTRATOR,
        &[
            "view",
            "edit_records",
            "prefill",
            "ask_management",
            "export_report",
            "confirm_record",
            "review_evidence",
            "agree_decision",
            "accept_risk",
            "manage_procedure",
            "read_procedure_history",
            "invite_person",
            "read_security_events",
            "invite_administrator",
            "manage_people",
            "manage_security",
            "manage_packs",
        ],
    ),
    (
        "owner",
        &[
            "view",
            "edit_records",
            "prefill",
            "ask_management",
            "export_report",
            "confirm_record",
            "review_evidence",
            "agree_decision",
            "accept_risk",
            "manage_procedure",
            "read_procedure_history",
            "invite_person",
            "read_security_events",
        ],
    ),
    (
        "member",
        &[
            "view",
            "edit_records",
            "prefill",
            "ask_management",
            "export_report",
        ],
    ),
    ("viewer", &["view"]),
];

/// The whole table, for tests only.
#[cfg(test)]
pub(crate) fn table() -> &'static [(&'static str, &'static [&'static str])] {
    TABLE
}

/// Every capability of the table, each once, without the names of the roles.
pub(crate) fn capabilities() -> BTreeSet<&'static str> {
    TABLE
        .iter()
        .flat_map(|(_, capabilities)| capabilities.iter().copied())
        .collect()
}

/// Every role, in the order of the table.
pub(crate) fn names() -> Vec<&'static str> {
    TABLE.iter().map(|(role, _)| *role).collect()
}

/// The role of the table that is called `name`.
pub(crate) fn named(name: &str) -> Option<&'static str> {
    names().into_iter().find(|role| *role == name)
}

/// Whether `role` is that of an administrator: one who may manage people, of whom at least one
/// always remains.
pub(crate) fn administers(role: &str) -> bool {
    holders("manage_people").contains(&role)
}

/// The roles that have `capability`, to tell a person who can do what they were refused.
pub(crate) fn holders(capability: &str) -> Vec<&'static str> {
    // Beyond these, the owner of the task, who is no role.
    if capability == CHANGE_TASK_STATUS {
        return vec![ADMINISTRATOR];
    }
    TABLE
        .iter()
        .filter(|(_, capabilities)| capabilities.contains(&capability))
        .map(|(role, _)| *role)
        .collect()
}

/// The policy interface with the policies the server ships: a person may do in the organization,
/// and on any record, what the table gives to their role.
///
/// The schema is strict: a type of record that registers an attribute of its own has to declare
/// it on `Record`, as an optional one.
pub(crate) fn authorization() -> anyhow::Result<Authorization> {
    let capabilities = Vec::from_iter(capabilities());
    let schema = format!(
        "entity Organization; \
         entity Role; \
         entity Person in [Role]; \
         entity Record {{ type: String, workspace: String, owner: Person, parent?: Record }}; \
         action {} appliesTo {{ principal: Person, resource: [Organization, Record] }}; \
         action {CHANGE_TASK_STATUS} appliesTo {{ principal: Person, resource: Record }};",
        capabilities.join(", ")
    );
    let policies: String = TABLE
        .iter()
        .map(|(role, capabilities)| {
            let actions: Vec<String> = capabilities
                .iter()
                .map(|capability| format!("Action::\"{capability}\""))
                .collect();
            format!(
                "@id(\"{role}\") permit(principal in Role::\"{role}\", action in [{}], resource);\n",
                actions.join(", ")
            )
        })
        .collect();
    Authorization::load(&schema, &(policies + &task_status_policies()))
}

/// Who may change the status of a task: an administrator, and the person who owns it while their
/// role lets them change records.
fn task_status_policies() -> String {
    let action = format!("action == Action::\"{CHANGE_TASK_STATUS}\"");
    let any = format!(
        "@id(\"task-status-{ADMINISTRATOR}\") \
         permit(principal in Role::\"{ADMINISTRATOR}\", {action}, resource) \
         when {{ resource.type == \"task\" }};\n"
    );
    let own = holders("edit_records").into_iter().map(|role| {
        format!(
            "@id(\"task-status-owner-{role}\") \
             permit(principal in Role::\"{role}\", {action}, resource) \
             when {{ resource.type == \"task\" && resource.owner == principal }};\n"
        )
    });
    std::iter::once(any).chain(own).collect()
}

/// `person` as the policies see them now: a `Person` in the active role, and that role. Without
/// an active role the person is in none, so nothing of the table applies.
pub(crate) async fn person(
    connection: &mut PgConnection,
    person: Uuid,
) -> Result<Vec<Entity>, sqlx::Error> {
    let role: Option<String> = sqlx::query_scalar(
        "SELECT role FROM role_assignment WHERE person_id = $1 AND ended_at IS NULL",
    )
    .bind(person)
    .fetch_optional(connection)
    .await?;
    let role = role.map(|role| EntityRef::new("Role", role));
    let mut entities = vec![Entity {
        uid: EntityRef::new("Person", person.to_string()),
        parents: role.iter().cloned().collect(),
        attributes: BTreeMap::new(),
    }];
    entities.extend(role.map(|uid| Entity {
        uid,
        parents: Vec::new(),
        attributes: BTreeMap::new(),
    }));
    Ok(entities)
}

/// May `person` do `capability` in the organization?
pub(crate) async fn question(
    connection: &mut PgConnection,
    person: Uuid,
    capability: &str,
) -> Result<Question, sqlx::Error> {
    let organization = EntityRef::new("Organization", "organization");
    let mut entities = self::person(connection, person).await?;
    entities.push(Entity {
        uid: organization.clone(),
        parents: Vec::new(),
        attributes: BTreeMap::new(),
    });
    Ok(Question {
        principal: EntityRef::new("Person", person.to_string()),
        action: capability.to_string(),
        resource: organization,
        context: BTreeMap::new(),
        entities,
    })
}

#[cfg(test)]
mod tests;
