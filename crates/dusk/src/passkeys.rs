//! How many passkeys the signed in person has. The identity provider says so at every request:
//! the number stored when the person joined is not it. Dusk registers no passkey itself.

use axum::{extract::State, response::Response, routing::get, Json, Router};
use axum_extra::extract::cookie::CookieJar;
use serde_json::json;

use crate::{refusal::Guard, sign_in};

/// `GET /api/passkeys`: `count` is the person's own number of passkeys, or `null` when the
/// identity provider does not give it.
pub fn router(guard: Guard) -> Router {
    Router::new()
        .route("/api/passkeys", get(count))
        .with_state(guard)
}

async fn count(State(guard): State<Guard>, jar: CookieJar) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "view").await?;
    let count = match guard.sign_in.accounts() {
        Ok(accounts) => accounts.passkeys(&person.subject).await,
        Err(why) => Err(why.to_string()),
    };
    let count = count
        .inspect_err(|why| tracing::warn!("the passkeys could not be counted: {why}"))
        .ok();
    Ok(sign_in::private(Json(json!({ "count": count }))))
}
