//! The database migrations: built into the program, forward only, and applied at every start.
//! See docs/migrations.md.

use std::time::Duration;

use sqlx::{
    migrate::{Migrate, MigrateError, Migration, Migrator},
    Connection, PgConnection,
};
use tokio::time::{sleep, timeout};

use crate::ready::Database;

/// The files in crates/dusk/migrations.
static MIGRATOR: Migrator = sqlx::migrate!();

/// How long one attempt to sign in may take.
const CONNECT_LIMIT: Duration = Duration::from_secs(10);
/// How long to wait before the next attempt.
const PAUSE: Duration = Duration::from_secs(1);

/// Brings the database up to date, waiting for as long as it does not answer. All migrations of
/// one start are applied, or none. Returns why the start must stop, when the database refuses.
pub async fn run(database: Database) -> Option<String> {
    let mut refusal_reported = false;
    let mut interruption_reported = false;
    loop {
        match timeout(CONNECT_LIMIT, database.connect()).await {
            Ok(Ok(mut connection)) => match apply(&mut connection).await {
                Ok(applied) => {
                    if applied {
                        tracing::info!("the database is up to date");
                    } else {
                        tracing::info!("the database is up to date, there is nothing to do");
                    }
                    // The migrations are in; how the goodbye goes does not change that.
                    let _ = connection.close().await;
                    return None;
                }
                Err((_, error)) if passes(&error) => {
                    if !interruption_reported {
                        tracing::warn!("a database migration was interrupted, trying again");
                        interruption_reported = true;
                    }
                }
                Err((migration, error)) => return Some(failure(migration, &error)),
            },
            // SQLSTATE class 28: the sign in was refused.
            Ok(Err(error))
                if !refusal_reported
                    && sqlstate(&error).is_some_and(|code| code.starts_with("28")) =>
            {
                tracing::warn!("the database refused the sign in, so it is not up to date");
                refusal_reported = true;
            }
            // It does not answer yet, or the refusal is already reported.
            _ => {}
        }
        sleep(PAUSE).await;
    }
}

/// Applies each migration that the database does not have, oldest first, also one that is older
/// than the newest applied one, all in one transaction. Returns whether there was any, or why
/// they were not applied, with the migration that it happened at.
async fn apply(
    connection: &mut PgConnection,
) -> Result<bool, (Option<&'static Migration>, MigrateError)> {
    let outside = |error: sqlx::Error| (None, MigrateError::Execute(error));
    // One start at a time. It is held until the connection closes.
    Migrate::lock(connection)
        .await
        .map_err(|error| (None, error))?;
    if all_applied(connection).await {
        return Ok(false);
    }
    // Dropped without the commit, it takes back all that the migrations did.
    let mut transaction = connection.begin().await.map_err(outside)?;
    for migration in MIGRATOR.iter() {
        // `run_to`, without its generic connection: that does not compile in a spawned task.
        MIGRATOR
            .run_direct(Some(migration.version), &mut *transaction, false)
            .await
            .map_err(|error| (Some(migration), error))?;
    }
    transaction.commit().await.map_err(outside)?;
    Ok(true)
}

/// Whether the database has exactly the migrations of this program.
pub async fn all_applied(connection: &mut PgConnection) -> bool {
    // Asked first: PostgreSQL logs an error for a query of a table that is not there.
    let recorded: Result<bool, _> =
        sqlx::query_scalar("SELECT to_regclass('_sqlx_migrations') IS NOT NULL")
            .fetch_one(&mut *connection)
            .await;
    if !recorded.is_ok_and(|recorded| recorded) {
        return false;
    }
    let applied: Result<Vec<(i64, Vec<u8>)>, _> = sqlx::query_as(
        "SELECT version, checksum FROM _sqlx_migrations WHERE success ORDER BY version",
    )
    .fetch_all(connection)
    .await;
    applied.is_ok_and(|applied| {
        let applied = applied
            .iter()
            .map(|(version, checksum)| (*version, checksum.as_slice()));
        applied.eq(MIGRATOR
            .iter()
            .map(|migration| (migration.version, &*migration.checksum)))
    })
}

pub fn sqlstate(error: &sqlx::Error) -> Option<String> {
    Some(error.as_database_error()?.code()?.into_owned())
}

/// Whether another attempt can succeed: the connection was lost, the database was stopping,
/// another transaction was in the way, or it gave no answer that can be used.
fn passes(error: &MigrateError) -> bool {
    let error = match error {
        MigrateError::ExecuteMigration(error, _) => error,
        // Not a migration's own statement, and not an error that the database answered with.
        MigrateError::Execute(error) if error.as_database_error().is_none() => return true,
        MigrateError::Execute(error) => error,
        _ => return false,
    };
    matches!(error, sqlx::Error::Io(_))
        || sqlstate(error).is_some_and(|code| {
            code.starts_with("08")
                || ["40001", "40P01", "57P01", "57P02", "57P03"].contains(&code.as_str())
        })
}

/// One line about why the migrations were not applied. The database's own message is left out: it
/// can quote the statement or a value.
fn failure(migration: Option<&Migration>, error: &MigrateError) -> String {
    let code = match error {
        MigrateError::Execute(error) | MigrateError::ExecuteMigration(error, _) => sqlstate(error),
        _ => None,
    };
    let code = code.map(|code| format!(" with SQLSTATE {code}"));
    let code = code.unwrap_or_default();
    let what = match (error, migration) {
        (MigrateError::VersionMissing(version), _) => format!(
            "the database is from a newer version of Dusk: it has migration {version}, which \
             this version does not have"
        ),
        (MigrateError::VersionMismatch(version), _) => {
            format!("database migration {version} failed: it was changed after it was applied")
        }
        (_, Some(migration)) => format!(
            "database migration {} ({}) failed{code}",
            migration.version, migration.description
        ),
        (_, None) => format!("the database migrations failed{code}"),
    };
    format!("{what}. Nothing in the database was changed, and Dusk does not start")
}

#[cfg(test)]
mod tests {
    use sqlx::Executor;

    use super::*;
    use crate::registry::tests::Postgres17;

    #[test]
    fn every_migration_can_run_in_one_transaction() {
        assert!(MIGRATOR.iter().all(|migration| !migration.no_tx));
    }

    #[tokio::test]
    async fn a_migration_that_fails_takes_back_those_before_it() {
        let postgres = Postgres17::start().await;
        let mut connection = postgres.connect().await;
        // As an earlier version left it: two migrations are missing, and the second one cannot
        // be applied.
        connection
            .execute(
                "ALTER TABLE organization DROP COLUMN limit_invitations; \
                 DELETE FROM _sqlx_migrations WHERE version IN (20270102110000, 20270102121107)",
            )
            .await
            .expect("an earlier state");

        let (migration, _) = apply(&mut connection).await.expect_err("a failure");
        assert_eq!(
            migration.map(|migration| migration.version),
            Some(20270102121107)
        );
        let added: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_name = 'organization' AND column_name = 'limit_invitations'",
        )
        .fetch_one(&mut connection)
        .await
        .expect("a count");
        assert_eq!(added, 0, "the first of the two stayed");
    }
}
