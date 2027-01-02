//! The administrator's own PostgreSQL, when `DUSK_DATABASE` is `external`: how to reach it, and
//! the look at it before a start goes on. See docs/external-database.md.

use std::{future, time::Duration};

use sqlx::{
    postgres::{PgConnectOptions, PgSslMode},
    Connection,
};
use tokio::{
    signal::unix::{signal, SignalKind},
    time::{sleep, timeout, Instant},
};

use crate::{config::ExternalDatabase, migrations::sqlstate, ready::Database};

/// How long a start waits for a server that does not answer.
const START_LIMIT: Duration = Duration::from_secs(30);
/// How long one attempt to sign in may take.
const ATTEMPT_LIMIT: Duration = Duration::from_secs(10);
/// How long to wait before the next attempt.
const PAUSE: Duration = Duration::from_secs(1);

const UNREACHABLE: &str =
    "the database cannot be reached: check DUSK_DATABASE_HOST and DUSK_DATABASE_PORT";

/// The database of these settings. Built from its parts, so that a password may hold any
/// character.
pub fn database(settings: &ExternalDatabase) -> Database {
    let tls = if settings.require_tls {
        PgSslMode::Require
    } else {
        PgSslMode::Prefer
    };
    let options = PgConnectOptions::new_without_pgpass()
        .host(&settings.host)
        .port(settings.port)
        .database(&settings.name)
        .username(&settings.user)
        .password(&settings.password)
        .ssl_mode(tls);
    Database::Given(Box::new(options))
}

/// Signs in once, so that a start with a database that cannot be used stops and says which
/// setting to fix. A server that does not answer yet is waited for. No message holds a value.
pub async fn reach(settings: &ExternalDatabase) -> Result<(), String> {
    let database = database(settings);
    let deadline = Instant::now() + START_LIMIT;
    loop {
        let limit = ATTEMPT_LIMIT.min(deadline.saturating_duration_since(Instant::now()));
        // The SQLSTATE that the server answered this attempt with, when it did.
        let answered = match timeout(limit, database.connect()).await {
            Ok(Ok(connection)) => {
                // The answer is in; how the goodbye goes does not change it.
                let _ = connection.close().await;
                return Ok(());
            }
            Ok(Err(error)) => {
                if let Some(message) = refusal(&error) {
                    return Err(message);
                }
                sqlstate(&error)
            }
            // No answer in time.
            Err(_) => None,
        };
        // The next attempt gets a pause's time at least: one cut shorter says nothing.
        if Instant::now() + PAUSE * 2 >= deadline {
            return Err(answered.map_or_else(
                || UNREACHABLE.into(),
                |code| {
                    format!(
                        "the database server answers but takes no connection now (SQLSTATE \
                         {code}): see its log"
                    )
                },
            ));
        }
        sleep(PAUSE).await;
    }
}

/// Why a failed attempt stops the start at once, or nothing when a later one can succeed. The
/// database's own message is left out: it can quote a value.
fn refusal(error: &sqlx::Error) -> Option<String> {
    let message = match error {
        sqlx::Error::Io(_) => return None,
        sqlx::Error::Tls(_) => {
            "no encrypted connection to the database can be made: check DUSK_DATABASE_TLS and \
             the server's TLS"
        }
        _ => {
            match sqlstate(error).as_deref() {
                Some("28P01") => {
                    "the database refused the sign in: check DUSK_DATABASE_PASSWORD or \
                     DUSK_DATABASE_PASSWORD_FILE, and DUSK_DATABASE_USER"
                }
                Some("28000") => {
                    "the database does not allow this sign in: check DUSK_DATABASE_USER and \
                     DUSK_DATABASE_TLS, and what the server allows in pg_hba.conf"
                }
                Some("3D000") => "DUSK_DATABASE_NAME: the server has no database of that name",
                Some("42501") => {
                    "DUSK_DATABASE_USER may not connect to the database of DUSK_DATABASE_NAME"
                }
                // The connection was lost, or the server is starting, stopping or full.
                Some(code)
                    if ["08", "53", "57"]
                        .iter()
                        .any(|class| code.starts_with(class)) =>
                {
                    return None
                }
                Some(code) => {
                    return Some(format!(
                        "the database refused the connection with SQLSTATE {code}: check the \
                         DUSK_DATABASE_ settings"
                    ))
                }
                None => {
                    "the sign in to the database failed: check that DUSK_DATABASE_HOST and \
                     DUSK_DATABASE_PORT name a PostgreSQL server"
                }
            }
        }
    };
    Some(message.into())
}

/// Ends when the start is told to stop: as process 1 of a container it would not end by itself.
pub async fn stopped() {
    let terminate = signal(SignalKind::terminate());
    let interrupt = signal(SignalKind::interrupt());
    let (Ok(mut terminate), Ok(mut interrupt)) = (terminate, interrupt) else {
        return future::pending().await;
    };
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }
}
