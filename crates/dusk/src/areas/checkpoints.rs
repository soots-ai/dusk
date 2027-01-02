//! Checkpoints of the security events: `POST /api/security-events/checkpoint` exports one, for a
//! person with `read_security_events`, and `dusk verify` checks an exported file against the
//! database. See docs/security-events.md.

use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::post,
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use clap::Subcommand;
use sqlx::Connection;
use tokio::time::timeout;
use uuid::Uuid;

use super::{Area, Commands, Deployment, Run, Server};
use crate::{
    checkpoint::{self, Checkpoint, Claim},
    ready::Database,
    refusal::Guard,
    sign_in::{self, SignIn, Unavailable},
    sign_out,
};

pub const AREA: Area = Area {
    routes,
    commands: Some(Commands::of::<Command>()),
};

/// A checkpoint file is far smaller. No more of a file is read.
const FILE_LIMIT: u64 = 64 * 1024;

fn routes(server: &Server) -> Router {
    Router::new()
        .route("/api/security-events/checkpoint", post(export))
        .with_state(Guard::shipped(Arc::clone(&server.sign_in)))
}

/// 200 with the checkpoint, which is recorded as an event, and 403 when another website asks or
/// for a person without the capability.
async fn export(
    State(guard): State<Guard>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    if !sign_out::from_own_page(&headers, guard.sign_in.public_url().ok()) {
        tracing::warn!("checkpoint: refused, the request is not from a page of Dusk");
        return Err(sign_in::private(StatusCode::FORBIDDEN));
    }
    guard.require(person.id, "read_security_events").await?;
    let exported = timeout(sign_in::LIMIT, record(&guard.sign_in, person.id)).await;
    let exported = exported.unwrap_or(Err(Unavailable("it took too long")));
    let checkpoint = exported.map_err(|why| {
        tracing::warn!("no checkpoint was exported: {why}");
        sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
    })?;
    Ok(sign_in::private(Json(checkpoint)))
}

async fn record(sign_in: &SignIn, person: Uuid) -> Result<Checkpoint, Unavailable> {
    let (_turn, mut connection) = sign_in.connect().await?;
    let checkpoint = checkpoint::export(&mut connection, person).await?;
    let _ = connection.close().await;
    Ok(checkpoint)
}

#[derive(Subcommand)]
enum Command {
    /// Check the chain of security events against an exported checkpoint. Exits 0 when the chain
    /// reaches it, 1 when it does not match, and 2 when that cannot be checked. Give it the
    /// settings of the server.
    Verify {
        /// The checkpoint file.
        file: PathBuf,
    },
}

impl Run for Command {
    async fn run(self, deployment: Deployment) -> i32 {
        let Self::Verify { file } = self;
        let checked = match deployment.database {
            Ok(database) => verify(&file, &database).await,
            Err(why) => Err(why),
        };
        let (line, code) = match checked {
            Ok((number, None)) => (
                format!(
                    "The chain reaches the checkpoint: event {number} and every event before it \
                     are unchanged.\n"
                ),
                0,
            ),
            Ok((number, Some(why))) => (
                format!("The chain does not match the checkpoint at event {number}: {why}.\n"),
                1,
            ),
            Err(why) => {
                eprintln!("dusk: {why}");
                return 2;
            }
        };
        // The exit code still tells when nothing reads the line.
        let _ = io::stdout().write_all(line.as_bytes());
        code
    }
}

/// The number of the file's checkpoint, and why the chain does not match it, if it does not. An
/// error says why that cannot be checked.
async fn verify(file: &Path, database: &Database) -> Result<(i64, Option<String>), String> {
    let text = read(file).map_err(|error| format!("cannot read {}: {error}", file.display()))?;
    let claim = Claim::parse(&text)
        .ok_or_else(|| format!("{} is not a checkpoint file", file.display()))?;
    // The database's own messages are left out: they can quote a value.
    let connected = timeout(sign_in::LIMIT, database.connect_as_application()).await;
    let Ok(Ok(mut connection)) = connected else {
        return Err("the database could not be used".to_string());
    };
    let mismatch = claim.mismatch(&mut connection).await;
    let mismatch = mismatch.map_err(|_| "the security events could not be read".to_string())?;
    let _ = connection.close().await;
    Ok((claim.sequence, mismatch))
}

fn read(file: &Path) -> io::Result<String> {
    let mut text = String::new();
    File::open(file)?
        .take(FILE_LIMIT)
        .read_to_string(&mut text)?;
    Ok(text)
}
