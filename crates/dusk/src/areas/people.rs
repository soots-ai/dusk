//! The people of the organization, in the settings: `GET /api/people` lists them for a person
//! with `invite_person`, and `POST /api/people/{id}/role` changes the role of one for a person
//! with `manage_people`. At least one administrator always remains. See docs/sign-in.md.

use std::sync::Arc;

use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{Connection, PgConnection, Postgres, Transaction};
use tokio::time::timeout;
use uuid::Uuid;

use super::{Area, Server};
use crate::{
    authorization::roles,
    recent_sign_in::Window,
    refusal::{self, Guard},
    security_events::{self, Event},
    session::Person,
    sign_in::{self, Unavailable},
    sign_out,
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

/// What it takes to see the list: the same as to open its section of the settings.
const SEE: &str = "invite_person";
/// What it takes to change a role.
const MANAGE: &str = "manage_people";

const DEFAULT_ROLE: &str = "member";

/// The database lock that lets one change of a role at a time judge who is left.
const LOCK: i64 = 0x6475_736b_726f_6c65;

#[derive(Clone)]
struct People {
    guard: Guard,
    window: Window,
}

fn routes(server: &Server) -> Router {
    let state = People {
        guard: Guard::shipped(Arc::clone(&server.sign_in)),
        window: Window::configured(Arc::clone(&server.sign_in)),
    };
    Router::new()
        .route("/api/people", get(list))
        .route("/api/people/{id}/role", post(change_role))
        .with_state(state)
}

/// What the page shows.
#[derive(Serialize)]
struct Listed {
    /// The roles that a person can be given.
    roles: Vec<&'static str>,
    /// The role that the dialog starts with for a person who has none.
    default_role: &'static str,
    people: Vec<Member>,
}

#[derive(Serialize)]
struct Member {
    id: Uuid,
    email: String,
    /// The name the person was invited with, if any.
    name: Option<String>,
    /// `None` without an active role.
    role: Option<String>,
    status: String,
    /// Whether the person who asks may change this role.
    may_change: bool,
}

#[derive(sqlx::FromRow)]
struct Stored {
    id: Uuid,
    email: String,
    name: Option<String>,
    role: Option<String>,
    status: String,
}

/// `GET /api/people`.
async fn list(State(state): State<People>, jar: CookieJar) -> Result<Response, Response> {
    let person = state.guard.sign_in.signed_in(&jar).await?;
    state.guard.require(person.id, SEE).await?;
    let manages = state
        .guard
        .capabilities(person.id)
        .await?
        .contains(&MANAGE);
    let stored = timeout(sign_in::LIMIT, read(&state))
        .await
        .unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| unavailable(why.0))?;
    let people = stored
        .into_iter()
        .map(|stored| Member {
            may_change: manages && stored.id != person.id && stored.status == "active",
            id: stored.id,
            email: stored.email,
            name: stored.name,
            role: stored.role,
            status: stored.status,
        })
        .collect();
    let listed = Listed {
        roles: roles::names(),
        default_role: DEFAULT_ROLE,
        people,
    };
    Ok(sign_in::private(Json(listed)))
}

async fn read(state: &People) -> Result<Vec<Stored>, Unavailable> {
    let (_turn, mut connection) = state.guard.sign_in.connect().await?;
    let stored = sqlx::query_as(
        "SELECT p.id, p.email, p.status, r.role, \
             (SELECT i.name FROM invitation i \
              WHERE lower(i.email) = lower(p.email) AND i.status = 'joined' \
                  AND i.name IS NOT NULL \
              ORDER BY i.invited_at DESC LIMIT 1) AS name \
         FROM person p \
         LEFT JOIN role_assignment r ON r.person_id = p.id AND r.ended_at IS NULL \
         ORDER BY lower(p.email), p.id",
    )
    .fetch_all(&mut connection)
    .await?;
    let _ = connection.close().await;
    Ok(stored)
}

/// What is sent to change a role.
#[derive(Deserialize)]
struct Typed {
    role: String,
}

/// Why a role was not changed.
enum Refused {
    NoSuchPerson,
    /// No active administrator would be left.
    LastAdministrator,
    /// The person who asks lost the capability meanwhile.
    NotAllowed,
    OwnRole,
    NotActive,
    /// The change takes a recent sign in, which this is the answer to.
    NotRecent(Response),
}

/// `POST /api/people/{id}/role`: 204 once the person has the role, also when that was so.
async fn change_role(
    State(state): State<People>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
    body: Result<Json<Typed>, JsonRejection>,
) -> Result<Response, Response> {
    // The capability is asked first, so that every refusal of it is recorded.
    let person = state.guard.sign_in.signed_in(&jar).await?;
    state.guard.require(person.id, MANAGE).await?;
    if !sign_out::from_own_page(&headers, state.guard.sign_in.public_url().ok()) {
        tracing::warn!("people: refused, the request is not from a page of Dusk");
        return Err(sign_in::private(StatusCode::FORBIDDEN));
    }
    let Json(typed) = body.map_err(|rejection| {
        sign_in::private((rejection.status(), "The request cannot be read.\n"))
    })?;
    let role = roles::named(&typed.role)
        .ok_or_else(|| refused(StatusCode::UNPROCESSABLE_ENTITY, "role_unknown"))?;
    let id = Uuid::parse_str(&id).map_err(|_| refusal::not_found())?;
    // Only needed when the person becomes an administrator, which is known under the lock.
    let recent = match roles::administers(role) {
        true => state.window.require(&jar).await,
        false => Ok(()),
    };
    // A task of its own: the change also ends when the client no longer waits.
    let changing = tokio::spawn(async move {
        let changed = change(&state, &person, id, role, recent).await;
        (state, person, changed)
    });
    let (state, person, changed) = changing.await.map_err(|_| unavailable("it did not finish"))?;
    match changed.map_err(|why| unavailable(why.0))? {
        Ok(()) => Ok(sign_in::private(StatusCode::NO_CONTENT)),
        Err(Refused::NoSuchPerson) => Err(refusal::not_found()),
        Err(Refused::LastAdministrator) => {
            Err(refused(StatusCode::CONFLICT, "last_administrator"))
        }
        Err(Refused::OwnRole) => Err(refused(StatusCode::CONFLICT, "own_role")),
        Err(Refused::NotActive) => Err(refused(StatusCode::CONFLICT, "person_not_active")),
        Err(Refused::NotRecent(answer)) => Err(answer),
        // Asked again, so that it is recorded and answered as every refusal is.
        Err(Refused::NotAllowed) => {
            state.guard.require(person.id, MANAGE).await?;
            Err(unavailable("the capability changed during the request"))
        }
    }
}

/// Gives the person `id` the role `role` and records it, both or neither. All but the commit
/// has a time limit: only the answer to that says whether the change was made.
async fn change(
    state: &People,
    by: &Person,
    id: Uuid,
    role: &'static str,
    recent: Result<(), Response>,
) -> Result<Result<(), Refused>, Unavailable> {
    let late = || Unavailable("it took too long");
    let connected = timeout(sign_in::LIMIT, state.guard.sign_in.connect()).await;
    let (_turn, mut connection) = connected.map_err(|_| late())??;
    // Dropped without a commit, it is rolled back.
    let mut transaction = connection.begin().await?;
    let writing = write(state, &mut transaction, by, id, role, recent);
    let written = timeout(sign_in::LIMIT, writing).await;
    let written = written.map_err(|_| late())??;
    if written.is_ok() {
        transaction.commit().await?;
    }
    Ok(written)
}

/// Judges the change and writes it in `transaction`, which the caller commits.
async fn write(
    state: &People,
    transaction: &mut Transaction<'_, Postgres>,
    by: &Person,
    id: Uuid,
    role: &'static str,
    recent: Result<(), Response>,
) -> Result<Result<(), Refused>, Unavailable> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK)
        .execute(&mut **transaction)
        .await?;
    // Everything from here is read after the lock, so it sees what the change before did.
    let found: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT p.status, r.role FROM person p \
         LEFT JOIN role_assignment r ON r.person_id = p.id AND r.ended_at IS NULL \
         WHERE p.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut **transaction)
    .await?;
    let Some((status, old)) = found else {
        return Ok(Err(Refused::NoSuchPerson));
    };
    let administrator = old.as_deref().is_some_and(roles::administers);
    if administrator
        && status == "active"
        && !roles::administers(role)
        && !another_administrator(transaction, id).await?
    {
        return Ok(Err(Refused::LastAdministrator));
    }
    let question = roles::question(transaction, by.id, MANAGE).await?;
    if !state
        .guard
        .authorization
        .decide(question)
        .await
        .is_allowed()
    {
        return Ok(Err(Refused::NotAllowed));
    }
    if id == by.id {
        return Ok(Err(Refused::OwnRole));
    }
    if status != "active" {
        return Ok(Err(Refused::NotActive));
    }
    if old.as_deref() == Some(role) {
        return Ok(Ok(()));
    }
    if !administrator {
        if let Err(answer) = recent {
            return Ok(Err(Refused::NotRecent(answer)));
        }
    }
    sqlx::query(
        "UPDATE role_assignment SET ended_at = now() WHERE person_id = $1 AND ended_at IS NULL",
    )
    .bind(id)
    .execute(&mut **transaction)
    .await?;
    sqlx::query("INSERT INTO role_assignment (person_id, role) VALUES ($1, $2)")
        .bind(id)
        .bind(role)
        .execute(&mut **transaction)
        .await?;
    let event = Event {
        action: security_events::ROLE_CHANGED,
        actor: Some(by.id),
        initiator: None,
        payload: json!({ "person": id, "old": old, "new": role }),
    };
    security_events::write(transaction, event).await?;
    Ok(Ok(()))
}

/// Whether someone other than `person` is an active administrator who has a way to sign in.
async fn another_administrator(
    connection: &mut PgConnection,
    person: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM person p \
         JOIN role_assignment r ON r.person_id = p.id AND r.ended_at IS NULL \
         WHERE p.id <> $1 AND p.status = 'active' AND r.role = ANY($2) \
             AND EXISTS (SELECT FROM person_identity i WHERE i.person_id = p.id))",
    )
    .bind(person)
    .bind(roles::holders(MANAGE))
    .fetch_one(connection)
    .await
}

fn refused(status: StatusCode, reason: &str) -> Response {
    sign_in::private((status, Json(json!({ "reason": reason }))))
}

fn unavailable(why: &str) -> Response {
    tracing::warn!("people: {why}");
    sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
}
