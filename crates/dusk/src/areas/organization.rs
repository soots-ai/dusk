//! The organization's name and email domains, set up by a person with `manage_security`:
//! `GET /api/organization` says how far that is, `PUT /api/organization/setup` keeps a paused
//! setup and `POST /api/organization` finishes it. After that, `GET /api/organization/domains`
//! says which domains invitations are limited to, `PUT` on it changes them and
//! `PUT /api/organization/domain-limit` switches the limit. See docs/organization.md.

use std::{future::Future, sync::Arc};

use axum::{
    extract::{rejection::JsonRejection, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, post, put},
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{Connection, PgConnection};
use tokio::time::timeout;
use uuid::Uuid;

use super::{Area, Server};
use crate::{
    refusal::Guard,
    security_events::{self, Event},
    session::Person,
    sign_in::{self, Unavailable},
    sign_out,
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

/// What it takes to read or change any of this, but for reading the domains.
const CAPABILITY: &str = "manage_security";
/// What it takes to read the domains and the limit, which who invites people has to know.
const READ_DOMAINS: &str = "invite_person";
/// The most characters a name can have, and the most domains there can be.
const NAME_LIMIT: usize = 200;
const DOMAIN_LIMIT: usize = 20;

/// A name and the email domains as a person typed them.
#[derive(Deserialize)]
struct Typed {
    name: String,
    /// Separated by commas, semicolons or spaces.
    domains: String,
}

/// A paused setup: what was typed, and the step to go on with.
#[derive(Deserialize)]
struct Paused {
    #[serde(flatten)]
    typed: Typed,
    step: i16,
}

/// A name and domains that can be stored.
struct Details {
    name: String,
    domains: Vec<String>,
}

/// What the setup page and the overview show.
#[derive(Serialize)]
struct Setup {
    /// Whether Finish setup was ever pressed.
    complete: bool,
    /// What is paused, else what is stored, else what is suggested.
    name: String,
    domains: Vec<String>,
    step: i16,
    /// The email address of who asks.
    email: String,
}

fn routes(server: &Server) -> Router {
    Router::new()
        .route("/api/organization", get(show).merge(post(finish)))
        .route("/api/organization/setup", put(pause))
        .route(
            "/api/organization/domains",
            get(show_domains).put(change_domains),
        )
        .route("/api/organization/domain-limit", put(switch_limit))
        .with_state(Guard::shipped(Arc::clone(&server.sign_in)))
}

/// `GET /api/organization`.
async fn show(State(guard): State<Guard>, jar: CookieJar) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, CAPABILITY).await?;
    let setup = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let setup = read(&mut connection, &person.email).await?;
        let _ = connection.close().await;
        Ok(setup)
    })
    .await?;
    Ok(sign_in::private(Json(setup)))
}

/// `PUT /api/organization/setup`: keeps what was typed, without it counting.
async fn pause(
    State(guard): State<Guard>,
    headers: HeaderMap,
    jar: CookieJar,
    body: Result<Json<Paused>, JsonRejection>,
) -> Result<Response, Response> {
    let person = changing(&guard, &headers, &jar).await?;
    let Json(paused) = body.map_err(unread)?;
    let details = Details::of(&paused.typed)?;
    if !matches!(paused.step, 1 | 2) {
        return Err(unprocessable("step_unknown"));
    }
    let setup = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        sqlx::query(
            "INSERT INTO organization_setup (name, domains, step, saved_by) \
             VALUES ($1, $2, $3, $4) \
             ON CONFLICT (singleton) DO UPDATE \
             SET name = $1, domains = $2, step = $3, saved_by = $4, saved_at = now()",
        )
        .bind(&details.name)
        .bind(&details.domains)
        .bind(paused.step)
        .bind(person.id)
        .execute(&mut connection)
        .await?;
        let setup = read(&mut connection, &person.email).await?;
        let _ = connection.close().await;
        Ok(setup)
    })
    .await?;
    Ok(sign_in::private(Json(setup)))
}

/// `POST /api/organization`: Finish setup, and every later change.
async fn finish(
    State(guard): State<Guard>,
    headers: HeaderMap,
    jar: CookieJar,
    body: Result<Json<Typed>, JsonRejection>,
) -> Result<Response, Response> {
    let person = changing(&guard, &headers, &jar).await?;
    let Json(typed) = body.map_err(unread)?;
    let details = Details::of(&typed)?;
    within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        store(&mut connection, person.id, &details).await?;
        let _ = connection.close().await;
        Ok(())
    })
    .await?;
    Ok(sign_in::private(StatusCode::NO_CONTENT))
}

/// What Settings shows of the domains and of the limit of invitations to them.
#[derive(Serialize)]
struct Domains {
    /// Whether Finish setup was ever pressed. There are no domains before that.
    set_up: bool,
    domains: Vec<String>,
    /// Whether invitations are limited to the domains.
    limited: bool,
}

/// `GET /api/organization/domains`.
async fn show_domains(State(guard): State<Guard>, jar: CookieJar) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, READ_DOMAINS).await?;
    let domains = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let stored: Option<(Vec<String>, bool)> =
            sqlx::query_as("SELECT domains, limit_invitations FROM organization")
                .fetch_optional(&mut connection)
                .await?;
        let _ = connection.close().await;
        let set_up = stored.is_some();
        // The limit is on until someone turns it off.
        let (domains, limited) = stored.unwrap_or((Vec::new(), true));
        Ok(Domains {
            set_up,
            domains,
            limited,
        })
    })
    .await?;
    Ok(sign_in::private(Json(domains)))
}

#[derive(Deserialize)]
struct TypedDomains {
    /// Separated by commas, semicolons or spaces.
    domains: String,
}

/// `PUT /api/organization/domains`.
async fn change_domains(
    State(guard): State<Guard>,
    headers: HeaderMap,
    jar: CookieJar,
    body: Result<Json<TypedDomains>, JsonRejection>,
) -> Result<Response, Response> {
    let person = limiting(&guard, &headers, &jar).await?;
    let Json(typed) = body.map_err(unread)?;
    let domains = domains(&typed.domains).ok_or_else(|| unprocessable("domains_invalid"))?;
    let set_up = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let set_up = store_domains(&mut connection, person.id, &domains).await?;
        let _ = connection.close().await;
        Ok(set_up)
    })
    .await?;
    changed(set_up)
}

#[derive(Deserialize)]
struct Switched {
    limited: bool,
}

/// `PUT /api/organization/domain-limit`.
async fn switch_limit(
    State(guard): State<Guard>,
    headers: HeaderMap,
    jar: CookieJar,
    body: Result<Json<Switched>, JsonRejection>,
) -> Result<Response, Response> {
    let person = limiting(&guard, &headers, &jar).await?;
    let Json(switched) = body.map_err(unread)?;
    let set_up = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let set_up = store_limit(&mut connection, person.id, switched.limited).await?;
        let _ = connection.close().await;
        Ok(set_up)
    })
    .await?;
    changed(set_up)
}

/// Who asks to change the domains or the limit. Unlike [`changing`], the capability is asked
/// first, so that every refusal of it is recorded.
async fn limiting(guard: &Guard, headers: &HeaderMap, jar: &CookieJar) -> Result<Person, Response> {
    let person = guard.sign_in.signed_in(jar).await?;
    guard.require(person.id, CAPABILITY).await?;
    if !sign_out::from_own_page(headers, guard.sign_in.public_url().ok()) {
        tracing::warn!("organization: refused, the request is not from a page of Dusk");
        return Err(sign_in::private(StatusCode::FORBIDDEN));
    }
    Ok(person)
}

/// The answer to a change of the domains or of the limit.
fn changed(set_up: bool) -> Result<Response, Response> {
    if set_up {
        return Ok(sign_in::private(StatusCode::NO_CONTENT));
    }
    let body = Json(json!({ "reason": "not_set_up" }));
    Err(sign_in::private((StatusCode::CONFLICT, body)))
}

/// Stores the domains and their security event, or neither. Nothing changes, and there is no
/// event, when they are already as asked. `false`: there is no organization yet.
async fn store_domains(
    connection: &mut PgConnection,
    person: Uuid,
    domains: &[String],
) -> Result<bool, Unavailable> {
    let mut transaction = connection.begin().await?;
    let name: Option<String> = sqlx::query_scalar(
        "UPDATE organization SET domains = $1 WHERE domains <> $1 RETURNING name",
    )
    .bind(domains)
    .fetch_optional(&mut *transaction)
    .await?;
    let Some(name) = name else {
        return is_set_up(&mut transaction).await;
    };
    // A paused change of the name must not bring the old domains back.
    sqlx::query("UPDATE organization_setup SET domains = $1")
        .bind(domains)
        .execute(&mut *transaction)
        .await?;
    let event = Event {
        action: security_events::ORGANIZATION_CHANGED,
        actor: Some(person),
        initiator: None,
        payload: json!({ "name": name, "domains": domains.join(", ") }),
    };
    security_events::write(&mut transaction, event).await?;
    transaction.commit().await?;
    Ok(true)
}

/// [`store_domains`], for the switch of the limit.
async fn store_limit(
    connection: &mut PgConnection,
    person: Uuid,
    limited: bool,
) -> Result<bool, Unavailable> {
    let mut transaction = connection.begin().await?;
    let switched =
        sqlx::query("UPDATE organization SET limit_invitations = $1 WHERE limit_invitations <> $1")
            .bind(limited)
            .execute(&mut *transaction)
            .await?
            .rows_affected()
            == 1;
    if !switched {
        return is_set_up(&mut transaction).await;
    }
    let action = match limited {
        true => security_events::INVITATION_LIMIT_ON,
        false => security_events::INVITATION_LIMIT_OFF,
    };
    let event = Event {
        action,
        actor: Some(person),
        initiator: None,
        payload: json!({}),
    };
    security_events::write(&mut transaction, event).await?;
    transaction.commit().await?;
    Ok(true)
}

async fn is_set_up(connection: &mut PgConnection) -> Result<bool, Unavailable> {
    let set_up = sqlx::query_scalar("SELECT EXISTS (SELECT FROM organization)")
        .fetch_one(connection)
        .await?;
    Ok(set_up)
}

/// Who asks for a change: a signed in person, from a page of Dusk, who may make it.
async fn changing(guard: &Guard, headers: &HeaderMap, jar: &CookieJar) -> Result<Person, Response> {
    let person = guard.sign_in.signed_in(jar).await?;
    if !sign_out::from_own_page(headers, guard.sign_in.public_url().ok()) {
        tracing::warn!("organization: refused, the request is not from a page of Dusk");
        return Err(sign_in::private(StatusCode::FORBIDDEN));
    }
    guard.require(person.id, CAPABILITY).await?;
    Ok(person)
}

async fn read(connection: &mut PgConnection, email: &str) -> Result<Setup, Unavailable> {
    let stored: Option<(String, Vec<String>)> =
        sqlx::query_as("SELECT name, domains FROM organization")
            .fetch_optional(&mut *connection)
            .await?;
    let paused: Option<(String, Vec<String>, i16)> =
        sqlx::query_as("SELECT name, domains, step FROM organization_setup")
            .fetch_optional(connection)
            .await?;
    let complete = stored.is_some();
    // A change of what is complete starts at the first step again.
    let step = match &paused {
        Some((_, _, step)) if !complete => *step,
        _ => 1,
    };
    let (name, domains) = paused
        .map(|(name, domains, _)| (name, domains))
        .or(stored)
        .unwrap_or_else(|| (String::new(), suggested(email)));
    Ok(Setup {
        complete,
        name,
        domains,
        step,
        email: email.to_string(),
    })
}

/// Stores the organization and its security event, or neither. Nothing changes, and there is no
/// event, when it is already as asked.
async fn store(
    connection: &mut PgConnection,
    person: Uuid,
    details: &Details,
) -> Result<(), Unavailable> {
    let mut transaction = connection.begin().await?;
    // Of several who finish at once, one adds the row and the others then find it.
    let added = sqlx::query(
        "INSERT INTO organization (name, domains, completed_by) VALUES ($1, $2, $3) \
         ON CONFLICT (singleton) DO NOTHING",
    )
    .bind(&details.name)
    .bind(&details.domains)
    .bind(person)
    .execute(&mut *transaction)
    .await?
    .rows_affected()
        == 1;
    let action = if added {
        Some(security_events::ORGANIZATION_SET_UP)
    } else {
        let changed = sqlx::query(
            "UPDATE organization SET name = $1, domains = $2 \
             WHERE name <> $1 OR domains <> $2",
        )
        .bind(&details.name)
        .bind(&details.domains)
        .execute(&mut *transaction)
        .await?
        .rows_affected()
            == 1;
        changed.then_some(security_events::ORGANIZATION_CHANGED)
    };
    sqlx::query("DELETE FROM organization_setup")
        .execute(&mut *transaction)
        .await?;
    if let Some(action) = action {
        let event = Event {
            action,
            actor: Some(person),
            initiator: None,
            payload: json!({ "name": details.name, "domains": details.domains.join(", ") }),
        };
        security_events::write(&mut transaction, event).await?;
    }
    transaction.commit().await?;
    Ok(())
}

impl Details {
    /// What was typed, ready to be stored, or the answer that says what is wrong with it.
    fn of(typed: &Typed) -> Result<Self, Response> {
        let name = typed.name.replace(char::is_control, " ");
        let name = name.trim();
        if name.is_empty() {
            return Err(unprocessable("name_required"));
        }
        if name.chars().count() > NAME_LIMIT {
            return Err(unprocessable("name_too_long"));
        }
        let domains = domains(&typed.domains).ok_or_else(|| unprocessable("domains_invalid"))?;
        Ok(Self {
            name: name.to_string(),
            domains,
        })
    }
}

/// The domains in `typed`, each once and in lower case. `None` without one, with too many, or
/// with one that is not a domain.
fn domains(typed: &str) -> Option<Vec<String>> {
    let mut domains: Vec<String> = Vec::new();
    let parts = typed.split(|c: char| c == ',' || c == ';' || c.is_whitespace());
    for part in parts.filter(|part| !part.is_empty()) {
        let domain = part.strip_prefix('@').unwrap_or(part).to_ascii_lowercase();
        if !is_domain(&domain) {
            return None;
        }
        if !domains.contains(&domain) {
            domains.push(domain);
        }
    }
    (1..=DOMAIN_LIMIT)
        .contains(&domains.len())
        .then_some(domains)
}

/// Whether `text` is a domain name with at least two labels, such as `company.example`. One in
/// another script is written in its `xn--` form.
fn is_domain(text: &str) -> bool {
    let label = |label: &str| {
        (1..=63).contains(&label.len())
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    // A last label of digits only is an IP address, not a domain.
    let numeric = |label: &str| label.chars().all(|c| c.is_ascii_digit());
    text.len() <= 253
        && text.split('.').all(label)
        && text
            .rsplit_once('.')
            .is_some_and(|(_, last)| !numeric(last))
}

/// The domain of `email`, to fill in before a person typed one.
fn suggested(email: &str) -> Vec<String> {
    let domain = email.rsplit_once('@').map(|(_, domain)| domain);
    domain.and_then(domains).unwrap_or_default()
}

/// What `work` gives, or 503 when it cannot do it in time.
async fn within<T>(work: impl Future<Output = Result<T, Unavailable>>) -> Result<T, Response> {
    let done = timeout(sign_in::LIMIT, work).await;
    done.unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| {
            tracing::warn!("organization: {why}");
            sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
        })
}

/// The answer to a body that cannot be read.
fn unread(rejection: JsonRejection) -> Response {
    sign_in::private((rejection.status(), "The request cannot be read.\n"))
}

fn unprocessable(reason: &str) -> Response {
    let body = Json(json!({ "reason": reason }));
    sign_in::private((StatusCode::UNPROCESSABLE_ENTITY, body))
}
