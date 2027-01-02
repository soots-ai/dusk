//! The signed in person's own account. `GET /api/account` says who they are, and
//! `POST /api/account/language` sets their language. Neither takes an id: a request is only ever
//! about the person of its session. See docs/sign-in.md and docs/languages.md.

use std::sync::Arc;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde_json::{json, Value};
use sqlx::Connection;
use tokio::time::timeout;
use uuid::Uuid;

use super::{Area, Server};
use crate::{
    refusal::Guard,
    sign_in::{self, SignIn, Unavailable},
    sign_out, web,
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

fn routes(server: &Server) -> Router {
    Router::new()
        .route("/api/account", get(account))
        .route("/api/account/language", post(change_language))
        .with_state(Guard::shipped(Arc::clone(&server.sign_in)))
}

/// `name`, `email` and `role` of the person who asks. `role` is `null` without an active role.
async fn account(State(guard): State<Guard>, jar: CookieJar) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "view").await?;
    let found = timeout(sign_in::LIMIT, async {
        let account = guard.sign_in.account(&person.subject).await?;
        let role = role(&guard.sign_in, person.id).await?;
        Ok((account, role))
    })
    .await;
    let (account, role) = found
        .unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| unavailable("an account could not be read", why))?;
    let name = account
        .and_then(|account| name(&account))
        .unwrap_or_else(|| person.email.clone());
    Ok(sign_in::private(Json(json!({
        "name": name,
        "email": person.email,
        "role": role,
    }))))
}

/// The given and family name of the account at the identity provider, when it has one of them.
fn name(account: &Value) -> Option<String> {
    let parts = ["given_name", "family_name"]
        .into_iter()
        .filter_map(|part| account[part].as_str())
        .map(str::trim)
        .filter(|part| !part.is_empty());
    let name = parts.collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

async fn role(sign_in: &SignIn, person: Uuid) -> Result<Option<String>, Unavailable> {
    let (_turn, mut connection) = sign_in.connect().await?;
    let role = sqlx::query_scalar(
        "SELECT role FROM role_assignment WHERE person_id = $1 AND ended_at IS NULL",
    )
    .bind(person)
    .fetch_optional(&mut connection)
    .await?;
    let _ = connection.close().await;
    Ok(role)
}

/// The choice in `{"language": …}`: a language that Dusk has, or `null` for the organization's
/// default. `None`: the body says neither.
fn choice(body: &str) -> Option<Option<&'static str>> {
    match serde_json::from_str::<Value>(body).ok()?.get("language")? {
        Value::Null => Some(None),
        Value::String(code) => web::language(code).map(Some),
        _ => None,
    }
}

/// 204 once the choice is saved, 400 for a language that Dusk does not have, and 403 when
/// another website asks or for a person without the capability.
async fn change_language(
    State(guard): State<Guard>,
    headers: HeaderMap,
    jar: CookieJar,
    body: String,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    if !sign_out::from_own_page(&headers, guard.sign_in.public_url().ok()) {
        tracing::warn!("language: refused, the request is not from a page of Dusk");
        return Err(sign_in::private(StatusCode::FORBIDDEN));
    }
    guard.require(person.id, "view").await?;
    let language = choice(&body).ok_or_else(|| {
        sign_in::private((StatusCode::BAD_REQUEST, "language is en, nl or null.\n"))
    })?;
    let saved = timeout(sign_in::LIMIT, save(&guard.sign_in, person.id, language)).await;
    saved
        .unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| unavailable("a language was not saved", why))?;
    Ok(sign_in::private(StatusCode::NO_CONTENT))
}

async fn save(sign_in: &SignIn, person: Uuid, language: Option<&str>) -> Result<(), Unavailable> {
    let (_turn, mut connection) = sign_in.connect().await?;
    sqlx::query("UPDATE person SET language = $2 WHERE id = $1")
        .bind(person)
        .bind(language)
        .execute(&mut connection)
        .await?;
    let _ = connection.close().await;
    Ok(())
}

fn unavailable(what: &str, why: Unavailable) -> Response {
    tracing::warn!("{what}: {why}");
    sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
}
