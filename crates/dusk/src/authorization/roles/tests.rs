//! The table against the list of capabilities, and the decisions about persons in a database.

use sqlx::Connection;

use super::*;
use crate::{invite, registry::tests::Postgres17};

const ROLES: [&str; 4] = ["administrator", "owner", "member", "viewer"];
/// Each capability and the roles that have it, written out apart from the table: as many of
/// `ROLES` from the start as the number says.
const EXPECTED: [(&str, usize); 17] = [
    ("view", 4),
    ("edit_records", 3),
    ("prefill", 3),
    ("ask_management", 3),
    ("export_report", 3),
    ("confirm_record", 2),
    ("review_evidence", 2),
    ("agree_decision", 2),
    ("accept_risk", 2),
    ("manage_procedure", 2),
    ("read_procedure_history", 2),
    ("invite_person", 2),
    ("read_security_events", 2),
    ("invite_administrator", 1),
    ("manage_people", 1),
    ("manage_security", 1),
    ("manage_packs", 1),
];

#[test]
fn the_table_gives_each_role_its_capabilities() {
    let mut granted: Vec<(&str, &str)> = TABLE
        .iter()
        .flat_map(|(role, capabilities)| capabilities.iter().map(|c| (*role, *c)))
        .collect();
    let mut expected: Vec<(&str, &str)> = EXPECTED
        .iter()
        .flat_map(|(capability, roles)| ROLES[..*roles].iter().map(|role| (*role, *capability)))
        .collect();
    granted.sort_unstable();
    expected.sort_unstable();
    assert_eq!(granted, expected);
    assert_eq!(TABLE.len(), ROLES.len());
}

async fn new_person(connection: &mut PgConnection) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO person (email, status) VALUES ('ann@example.test', 'active') RETURNING id",
    )
    .fetch_one(connection)
    .await
    .unwrap()
}

async fn assign(
    connection: &mut PgConnection,
    person: Uuid,
    role: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO role_assignment (person_id, role) VALUES ($1, $2)")
        .bind(person)
        .bind(role)
        .execute(connection)
        .await?;
    Ok(())
}

async fn allows(
    connection: &mut PgConnection,
    authorization: &Authorization,
    person: Uuid,
    capability: &str,
) -> bool {
    let question = question(connection, person, capability).await.unwrap();
    authorization.decide(question).await.is_allowed()
}

#[tokio::test]
async fn every_role_is_allowed_its_capabilities_and_no_others() {
    let postgres = Postgres17::start().await;
    let mut connection = postgres.connect().await;
    let authorization = authorization().expect("the shipped policies load");
    for (rank, role) in ROLES.into_iter().enumerate() {
        let person = new_person(&mut connection).await;
        assign(&mut connection, person, role).await.unwrap();
        for (capability, roles) in EXPECTED {
            let allowed = allows(&mut connection, &authorization, person, capability).await;
            assert_eq!(allowed, rank < roles, "{role} {capability}");
        }
        for unknown in [role, "fly"] {
            assert!(!allows(&mut connection, &authorization, person, unknown).await);
        }
    }
}

#[tokio::test]
async fn a_person_has_one_active_role_and_without_one_no_capability() {
    let postgres = Postgres17::start().await;
    let mut connection = postgres.connect().await;
    let authorization = authorization().expect("the shipped policies load");
    let never = new_person(&mut connection).await;
    let ended = new_person(&mut connection).await;
    assign(&mut connection, ended, ADMINISTRATOR).await.unwrap();

    for role in ["viewer", ADMINISTRATOR] {
        let second = assign(&mut connection, ended, role).await.unwrap_err();
        let code = second.as_database_error().and_then(|error| error.code());
        assert_eq!(code.as_deref(), Some("23505"), "{second}");
    }

    sqlx::query("UPDATE role_assignment SET ended_at = now()")
        .execute(&mut connection)
        .await
        .unwrap();
    for person in [never, ended] {
        for (capability, _) in EXPECTED {
            let allowed = allows(&mut connection, &authorization, person, capability).await;
            assert!(!allowed, "{capability}");
        }
    }
    assign(&mut connection, ended, "viewer").await.unwrap();
    assert!(allows(&mut connection, &authorization, ended, "view").await);
}

#[tokio::test]
async fn joining_gives_the_first_administrator_that_role() {
    let postgres = Postgres17::start().await;
    let mut connection = postgres.connect().await;
    for (email, first) in [("first@example.test", true), ("other@example.test", false)] {
        sqlx::query(
            "INSERT INTO invitation \
                 (email, account, becomes_first_administrator, status, expires_at) \
             VALUES ($1, $1, $2, 'pending', now())",
        )
        .bind(email)
        .bind(first)
        .execute(&mut connection)
        .await
        .unwrap();
        // A second join of the same invitation changes nothing.
        for _ in 0..2 {
            invite::join(&mut connection, "https://issuer.test", email, email, 1)
                .await
                .unwrap();
        }
    }
    let roles: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT email, role FROM person LEFT JOIN role_assignment ON person_id = person.id \
         ORDER BY email",
    )
    .fetch_all(&mut connection)
    .await
    .unwrap();
    assert_eq!(
        roles,
        [
            (
                "first@example.test".to_string(),
                Some(ADMINISTRATOR.to_string())
            ),
            ("other@example.test".to_string(), None),
        ]
    );
    connection.close().await.unwrap();
}

#[tokio::test]
async fn joining_gives_the_invited_role_once_and_records_it_only_with_the_account() {
    let postgres = Postgres17::start().await;
    let mut connection = postgres.connect().await;
    sqlx::query(
        "INSERT INTO invitation (email, account, role, status, expires_at) \
         VALUES ('kim@example.test', 'kim1', 'viewer', 'pending', now())",
    )
    .execute(&mut connection)
    .await
    .unwrap();
    for account in ["other1", "kim1", "kim1"] {
        let issuer = "https://issuer.test";
        invite::join(&mut connection, issuer, "kim@example.test", account, 1)
            .await
            .unwrap();
    }
    let joined: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT i.subject, r.role, c.content::json ->> 'role', e.action FROM person p \
         JOIN person_identity i ON i.person_id = p.id \
         JOIN role_assignment r ON r.person_id = p.id \
         JOIN security_event e ON e.actor_id = p.id \
         JOIN security_event_payload c ON c.sequence = e.sequence",
    )
    .fetch_all(&mut connection)
    .await
    .unwrap();
    let viewer = "viewer".to_string();
    let accepted = "invitation.accepted".to_string();
    let account = "kim1".to_string();
    assert_eq!(joined, [(account, viewer.clone(), viewer, accepted)]);
    connection.close().await.unwrap();
}
