//! The database migrations: built into the program, forward only, and applied at every start.
//! See docs/migrations.md.

use std::time::Duration;

use sqlx::{
    migrate::{MigrateError, Migration, Migrator},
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

/// Brings the database up to date, waiting for as long as it does not answer. A migration that
/// fails is reported once and not tried again before the next start.
pub async fn run(database: Database) {
    let mut refusal_reported = false;
    loop {
        match timeout(CONNECT_LIMIT, database.connect()).await {
            Ok(Ok(mut connection)) => match apply(&mut connection).await {
                Ok(()) => {
                    tracing::info!("the database is up to date");
                    // The migrations are in; how the goodbye goes does not change that.
                    let _ = connection.close().await;
                    return;
                }
                Err((_, error)) if passes(&error) => {
                    tracing::warn!("a database migration was interrupted, trying again");
                }
                Err((migration, error)) => {
                    tracing::error!("{}", failure(migration, &error));
                    return;
                }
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
/// than the newest applied one. Returns the migration that could not be applied.
async fn apply(connection: &mut PgConnection) -> Result<(), (&'static Migration, MigrateError)> {
    for migration in MIGRATOR.iter() {
        // `run_to`, without its generic connection: that does not compile in a spawned task.
        MIGRATOR
            .run_direct(Some(migration.version), &mut *connection, false)
            .await
            .map_err(|error| (migration, error))?;
    }
    Ok(())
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

/// Whether the same migration can succeed at another attempt: the connection was lost, the
/// database was stopping, or another transaction was in the way.
fn passes(error: &MigrateError) -> bool {
    let (MigrateError::Execute(error) | MigrateError::ExecuteMigration(error, _)) = error else {
        return false;
    };
    matches!(error, sqlx::Error::Io(_))
        || sqlstate(error).is_some_and(|code| {
            code.starts_with("08")
                || ["40001", "40P01", "57P01", "57P02", "57P03"].contains(&code.as_str())
        })
}

/// One line about a failed migration. The database's own message is left out: it can quote the
/// statement or a value.
fn failure(migration: &Migration, error: &MigrateError) -> String {
    let what = match error {
        MigrateError::VersionMissing(version) => format!(
            "a database migration failed: the database has migration {version}, which this \
             version of Dusk does not have"
        ),
        MigrateError::VersionMismatch(version) => {
            format!("database migration {version} failed: it was changed after it was applied")
        }
        _ => {
            let code = match error {
                MigrateError::Execute(error) | MigrateError::ExecuteMigration(error, _) => {
                    sqlstate(error)
                }
                _ => None,
            };
            let code = code.map(|code| format!(" with SQLSTATE {code}"));
            format!(
                "database migration {} ({}) failed{}",
                migration.version,
                migration.description,
                code.unwrap_or_default()
            )
        }
    };
    format!("{what}. Dusk is not ready until this is fixed and it is started again")
}
