//! Procedure packs: `dusk vet`, and the installation of a bundled pack under `/api/packs`. See
//! docs/procedure-packs.md.

use std::{collections::BTreeMap, future::Future, io::Write, path::PathBuf, sync::Arc};

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use clap::Subcommand;
use serde::Serialize;
use serde_json::json;
use sqlx::{types, Connection, PgConnection};
use tokio::time::timeout;
use uuid::Uuid;

use super::{Area, Commands, Deployment, Run, Server};
use crate::{
    pack::{self, Bundled, Checked, Summary, BUNDLED},
    recent_sign_in::Window,
    refusal::Guard,
    registry::{self, RecordRef, RecordType, Registration, WORKSPACE},
    security_events::{self, Event},
    sign_in::{self, Unavailable},
    sign_out,
};

pub const AREA: Area = Area {
    routes,
    commands: Some(Commands::of::<Command>()),
};

pub(super) const PACK: RecordType = RecordType {
    name: "procedure_pack",
    table: "installed_pack",
};

/// What it takes to see which packs are bundled, and to install one.
const MANAGE: &str = "manage_packs";

#[derive(Subcommand)]
enum Command {
    /// Say whether a procedure pack is acceptable, and what it adds. Exits 0 only when it is.
    /// It installs nothing, and needs no running deployment and no settings.
    Vet {
        /// The zip of the pack.
        #[arg(required_unless_present = "bundled", conflicts_with = "bundled")]
        zip: Option<PathBuf>,
        /// Check the packs that are bundled with this server instead.
        #[arg(long)]
        bundled: bool,
    },
}

impl Run for Command {
    async fn run(self, _deployment: Deployment) -> i32 {
        let Self::Vet { zip, bundled: _ } = self;
        match zip {
            Some(zip) => answer(pack::check_file(&zip)),
            // Every one is checked, also after one that is refused.
            None => BUNDLED
                .iter()
                .fold(0, |code, bundled| code.max(answer(bundled.check()))),
        }
    }
}

/// Prints what the check of a pack found, and returns the exit code.
fn answer(checked: Result<Checked, pack::Refusal>) -> i32 {
    match checked {
        Ok(checked) => {
            // A report that cannot be written is no answer.
            let mut out = std::io::stdout().lock();
            let written = out
                .write_all(report(&checked).as_bytes())
                .and_then(|()| out.flush());
            i32::from(written.is_err())
        }
        Err(refusal) => {
            let line = pack::printable(&refusal.to_string());
            // The exit code still tells when nothing reads the line.
            let _ = writeln!(std::io::stderr(), "dusk: the pack is refused: {line}");
            1
        }
    }
}

fn report(checked: &Checked) -> String {
    let summary = &checked.summary;
    let mut languages = vec![format!("{} (default)", summary.default_language)];
    languages.extend(summary.languages.iter().cloned());
    let mut lines = vec![
        "The pack is acceptable.".to_string(),
        format!("Name:      {}", summary.name),
        format!("Version:   {}", summary.version),
        format!("Author:    {}", summary.author),
        format!("Languages: {}", languages.join(", ")),
        "It adds:".to_string(),
    ];
    for (what, ids) in &summary.adds {
        if !ids.is_empty() {
            lines.push(format!("  {what} ({}): {}", ids.len(), ids.join(", ")));
        }
    }
    lines.extend(
        checked
            .warnings
            .iter()
            .map(|warning| format!("warning: {warning}")),
    );
    lines
        .iter()
        .map(|line| pack::printable(line) + "\n")
        .collect()
}

#[derive(Clone)]
struct Packs {
    guard: Guard,
    window: Window,
}

fn routes(server: &Server) -> Router {
    let state = Packs {
        guard: Guard::shipped(Arc::clone(&server.sign_in)),
        window: Window::configured(Arc::clone(&server.sign_in)),
    };
    Router::new()
        .route("/api/packs", get(installed))
        .route("/api/packs/bundled", get(bundled))
        .route("/api/packs/{id}/install", post(install))
        .with_state(state)
}

/// A pack as it was installed. The person is named by email address.
#[derive(Serialize, sqlx::FromRow)]
struct Installed {
    /// Which of the bundled packs it is.
    pack: String,
    name: String,
    version: String,
    author: String,
    description: types::Json<BTreeMap<String, String>>,
    /// The day in UTC, as `YYYY-MM-DD`.
    installed_on: String,
    installed_by: String,
}

/// A pack that can be installed.
#[derive(Serialize)]
struct Available {
    pack: &'static str,
    name: String,
    version: String,
    author: String,
    description: BTreeMap<String, String>,
    phases: usize,
    work_packages: usize,
}

/// What the settings show.
#[derive(Serialize)]
struct Catalogue {
    installed: Vec<Installed>,
    available: Vec<Available>,
}

/// `GET /api/packs`: the installed packs that the person may view, oldest first.
async fn installed(State(state): State<Packs>, jar: CookieJar) -> Result<Response, Response> {
    let person = state.guard.sign_in.signed_in(&jar).await?;
    state.guard.require(person.id, "view").await?;
    let installed = within(async {
        let (_turn, mut connection) = state.guard.sign_in.connect().await?;
        let installed = visible(&state.guard, &mut connection, person.id).await?;
        let _ = connection.close().await;
        Ok(installed)
    })
    .await?;
    Ok(sign_in::private(Json(installed)))
}

/// `GET /api/packs/bundled`: the packs that the server ships, and those that are installed.
async fn bundled(State(state): State<Packs>, jar: CookieJar) -> Result<Response, Response> {
    let person = state.guard.sign_in.signed_in(&jar).await?;
    state.guard.require(person.id, MANAGE).await?;
    let available = BUNDLED
        .iter()
        .map(available)
        .collect::<Result<Vec<_>, _>>()?;
    let installed = within(async {
        let (_turn, mut connection) = state.guard.sign_in.connect().await?;
        let installed = visible(&state.guard, &mut connection, person.id).await?;
        let _ = connection.close().await;
        Ok(installed)
    })
    .await?;
    Ok(sign_in::private(Json(Catalogue {
        installed,
        available,
    })))
}

/// `POST /api/packs/{id}/install`: checks the bundled pack as a whole, then stores it, registers
/// it and records the security event, all or nothing. Answers 201 with the installed pack, or 409
/// when it is installed already.
async fn install(
    State(state): State<Packs>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
) -> Result<Response, Response> {
    let person = state.guard.sign_in.signed_in(&jar).await?;
    // Asked first, so that every refusal of it is recorded.
    state.guard.require(person.id, MANAGE).await?;
    if !sign_out::from_own_page(&headers, state.guard.sign_in.public_url().ok()) {
        tracing::warn!("procedure packs: refused, the request is not from a page of Dusk");
        return Err(sign_in::private(StatusCode::FORBIDDEN));
    }
    state.window.require(&jar).await?;
    let bundled = BUNDLED
        .iter()
        .find(|bundled| bundled.id == id)
        .ok_or_else(crate::refusal::not_found)?;
    let summary = checked(bundled)?;
    let record = Uuid::now_v7();
    let stored = within(async {
        let (_turn, mut connection) = state.guard.sign_in.connect().await?;
        let mut transaction = connection.begin().await?;
        // Of installations at the same moment, the others wait here and then add nothing.
        let added: Option<String> = sqlx::query_scalar(
            "INSERT INTO installed_pack (id, pack, title, version, author, description, \
             installed_by) VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (pack) DO NOTHING \
             RETURNING to_char(installed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD')",
        )
        .bind(record)
        .bind(bundled.id)
        .bind(&summary.name)
        .bind(&summary.version)
        .bind(&summary.author)
        .bind(types::Json(&summary.description))
        .bind(person.id)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(installed_on) = added else {
            return Ok(None);
        };
        let registration = Registration {
            record: RecordRef::new(PACK.name, record),
            workspace: WORKSPACE,
            parent: None,
            owner: person.id,
            attributes: Default::default(),
        };
        registry::register(&mut transaction, &registration)
            .await
            .map_err(|_| Unavailable("the pack could not be registered"))?;
        let event = Event {
            action: security_events::PACK_INSTALLED,
            actor: Some(person.id),
            initiator: None,
            payload: json!({ "name": summary.name, "version": summary.version }),
        };
        security_events::write(&mut transaction, event).await?;
        transaction.commit().await?;
        let _ = connection.close().await;
        Ok(Some(Installed {
            pack: bundled.id.to_string(),
            name: summary.name,
            version: summary.version,
            author: summary.author,
            description: types::Json(summary.description),
            installed_on,
            installed_by: person.email,
        }))
    })
    .await?;
    let Some(installed) = stored else {
        let reason = Json(json!({ "reason": "already_installed" }));
        return Err(sign_in::private((StatusCode::CONFLICT, reason)));
    };
    Ok(sign_in::private((StatusCode::CREATED, Json(installed))))
}

/// What the bundled pack says about itself, once it is found acceptable as a whole. A pack that
/// is not is a fault of the build: 500.
fn checked(bundled: &Bundled) -> Result<Summary, Response> {
    let checked = bundled.check().map_err(|refusal| {
        let line = pack::printable(&refusal.to_string());
        tracing::error!("the bundled pack {} is refused: {line}", bundled.id);
        sign_in::private(StatusCode::INTERNAL_SERVER_ERROR)
    })?;
    Ok(checked.summary)
}

fn available(bundled: &Bundled) -> Result<Available, Response> {
    let summary = checked(bundled)?;
    let count = |what| {
        let found = summary.adds.iter().find(|(name, _)| *name == what);
        found.map_or(0, |(_, ids)| ids.len())
    };
    let (phases, work_packages) = (count("phases"), count("work areas"));
    Ok(Available {
        pack: bundled.id,
        name: summary.name,
        version: summary.version,
        author: summary.author,
        description: summary.description,
        phases,
        work_packages,
    })
}

/// The installed packs that `person` may view, oldest first.
async fn visible(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
) -> Result<Vec<Installed>, Unavailable> {
    let seen = registry::list(connection, &guard.authorization, person, &PACK, WORKSPACE)
        .await
        .map_err(|_| Unavailable("the records could not be read"))?;
    let seen: Vec<Uuid> = seen.into_iter().map(|link| link.id).collect();
    let installed = sqlx::query_as(
        "SELECT i.pack, i.title AS name, i.version, i.author, i.description, \
         to_char(i.installed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS installed_on, \
         p.email AS installed_by \
         FROM installed_pack i JOIN person p ON p.id = i.installed_by \
         WHERE i.id = ANY($1) ORDER BY i.installed_at, i.id",
    )
    .bind(seen)
    .fetch_all(connection)
    .await?;
    Ok(installed)
}

/// What `work` gives, or 503 when the database does not give it in time.
async fn within<T>(work: impl Future<Output = Result<T, Unavailable>>) -> Result<T, Response> {
    let done = timeout(sign_in::LIMIT, work).await;
    done.unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| {
            tracing::warn!("the procedure packs could not be used: {why}");
            sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
        })
}
