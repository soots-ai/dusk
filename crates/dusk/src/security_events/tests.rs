//! The chain of security events on a PostgreSQL of its own. The hashes are recomputed here as
//! docs/security-events.md says, not with the code that wrote them.

use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{AssertSqlSafe, Connection, PgConnection};

use super::*;
use crate::{ready::Database, registry::tests::Postgres17};

/// The application role's connections to the same database.
async fn application(owner: &mut PgConnection) -> Database {
    let port: String = sqlx::query_scalar("SHOW port")
        .fetch_one(owner)
        .await
        .unwrap();
    let url = format!("postgres://postgres@127.0.0.1:{port}/postgres");
    Database::from_url(&url).unwrap()
}

async fn add(connection: &mut PgConnection, actor: Option<Uuid>) {
    let mut transaction = connection.begin().await.unwrap();
    let event = Event {
        action: PERSON_SIGNED_IN,
        actor,
        initiator: actor,
        payload: json!({ "n": 1 }),
    };
    write(&mut transaction, event).await.unwrap();
    transaction.commit().await.unwrap();
}

/// A column as the bytes that go into the hash.
fn field(hash: &mut Sha256, value: Option<&[u8]>) {
    match value {
        Some(value) => {
            hash.update((value.len() as u32).to_be_bytes());
            hash.update(value);
        }
        None => hash.update([0xff; 4]),
    }
}

/// The numbers of the events whose hashes or payload hash do not fit, and of those whose number
/// or link to the one before does not.
async fn disagreeing(connection: &mut PgConnection) -> (Vec<i64>, Vec<i64>) {
    type Row = (
        i64,
        i64,
        Option<String>,
        Option<String>,
        String,
        String,
        Vec<u8>,
        Vec<u8>,
        Vec<u8>,
        String,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT sequence, (extract(epoch FROM occurred_at) * 1000000)::bigint, actor_id::text, \
         initiator_id::text, action, policy_version, payload_hash, previous_hash, hash, content \
         FROM security_event JOIN security_event_payload USING (sequence) ORDER BY sequence",
    )
    .fetch_all(connection)
    .await
    .unwrap();

    let (mut changed, mut unlinked) = (Vec::new(), Vec::new());
    let (mut number, mut before) = (0, vec![0; 32]);
    for row in rows {
        let mut hash = Sha256::new();
        field(&mut hash, Some(row.0.to_string().as_bytes()));
        field(&mut hash, Some(row.1.to_string().as_bytes()));
        field(&mut hash, row.2.as_deref().map(str::as_bytes));
        field(&mut hash, row.3.as_deref().map(str::as_bytes));
        field(&mut hash, Some(row.4.as_bytes()));
        field(&mut hash, Some(row.5.as_bytes()));
        field(&mut hash, Some(&row.6));
        field(&mut hash, Some(&row.7));
        if hash.finalize().to_vec() != row.8 || Sha256::digest(&row.9).to_vec() != row.6 {
            changed.push(row.0);
        }
        number += 1;
        if row.0 != number || row.7 != before {
            unlinked.push(row.0);
            number = row.0;
        }
        before = row.8;
    }
    (changed, unlinked)
}

async fn execute(connection: &mut PgConnection, statement: &str) -> Result<(), sqlx::Error> {
    sqlx::query(AssertSqlSafe(statement.to_string()))
        .execute(connection)
        .await?;
    Ok(())
}

#[tokio::test]
async fn events_of_writers_at_the_same_time_form_one_chain_without_gaps() {
    let postgres = Postgres17::start().await;
    let mut owner = postgres.connect().await;
    let database = application(&mut owner).await;

    let writers = (0..8_u128).map(|writer| {
        let database = database.clone();
        tokio::spawn(async move {
            let mut connection = database.connect_as_application().await.unwrap();
            for _ in 0..125 {
                add(&mut connection, Some(Uuid::from_u128(writer))).await;
            }
        })
    });
    for writer in writers.collect::<Vec<_>>() {
        writer.await.unwrap();
    }

    let numbers: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(*), count(DISTINCT sequence), min(sequence), max(sequence) \
         FROM security_event",
    )
    .fetch_one(&mut owner)
    .await
    .unwrap();
    assert_eq!(numbers, (1000, 1000, 1, 1000));
    assert_eq!(disagreeing(&mut owner).await, (vec![], vec![]));
}

#[tokio::test]
async fn the_application_role_can_only_read_and_add() {
    let postgres = Postgres17::start().await;
    let mut owner = postgres.connect().await;
    let database = application(&mut owner).await;
    let mut connection = database.connect_as_application().await.unwrap();
    add(&mut connection, None).await;
    execute(&mut connection, "RESET ROLE").await.unwrap();
    let role: String = sqlx::query_scalar("SELECT current_user::text")
        .fetch_one(&mut connection)
        .await
        .unwrap();
    assert_eq!(role, "dusk_app");

    for statement in [
        "UPDATE security_event SET action = 'x'",
        "DELETE FROM security_event",
        "TRUNCATE security_event CASCADE",
        "UPDATE security_event_payload SET content = 'x'",
        "DELETE FROM security_event_payload",
        "TRUNCATE security_event_payload",
    ] {
        let refused = execute(&mut connection, statement).await.unwrap_err();
        let code = refused.as_database_error().and_then(|error| error.code());
        assert_eq!(code.as_deref(), Some("42501"), "{statement}");
    }
    assert_eq!(disagreeing(&mut connection).await, (vec![], vec![]));

    // A table of a later migration is the role's to change.
    execute(&mut owner, "CREATE TABLE later (id int)")
        .await
        .unwrap();
    for statement in [
        "INSERT INTO later VALUES (1)",
        "UPDATE later SET id = 2",
        "DELETE FROM later",
    ] {
        execute(&mut connection, statement).await.unwrap();
    }
}

#[tokio::test]
async fn a_changed_column_or_a_removed_event_shows() {
    let postgres = Postgres17::start().await;
    let mut owner = postgres.connect().await;
    for _ in 0..5 {
        add(&mut owner, Some(Uuid::from_u128(1))).await;
    }
    assert_eq!(disagreeing(&mut owner).await, (vec![], vec![]));

    for change in [
        "security_event SET occurred_at = occurred_at + interval '1 microsecond'",
        "security_event SET actor_id = NULL",
        "security_event SET initiator_id = actor_id",
        "security_event SET action = 'invitation.sent'",
        "security_event SET policy_version = ''",
        "security_event SET payload_hash = previous_hash",
        "security_event SET previous_hash = hash",
        "security_event SET hash = previous_hash",
        "security_event_payload SET content = '{}'",
    ] {
        let mut transaction = owner.begin().await.unwrap();
        let statement = format!("UPDATE {change} WHERE sequence = 3");
        execute(&mut transaction, &statement).await.unwrap();
        let (changed, _) = disagreeing(&mut transaction).await;
        assert_eq!(changed, [3], "{change}");
        transaction.rollback().await.unwrap();
    }

    execute(
        &mut owner,
        "DELETE FROM security_event_payload WHERE sequence = 3",
    )
    .await
    .unwrap();
    execute(&mut owner, "DELETE FROM security_event WHERE sequence = 3")
        .await
        .unwrap();
    assert_eq!(disagreeing(&mut owner).await, (vec![], vec![4]));
}
