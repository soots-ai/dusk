//! A recent sign in, for an endpoint that does a sensitive action: one in which the person used
//! the passkey, no longer ago than a window. Only the test action asks for one so far, so this is
//! built with it. See docs/sign-in.md.

use std::{sync::Arc, time::Duration};

use axum::{
    extract::FromRequestParts,
    http::{request::Parts, StatusCode},
    response::Response,
    Json,
};
use axum_extra::extract::cookie::{Cookie, CookieJar};
use serde_json::json;
use sqlx::Connection;
use tokio::time::timeout;

use crate::{
    session,
    sign_in::{self, SignIn, Unavailable},
};

/// The state of a router whose endpoints take [`RecentlySignedIn`].
#[derive(Clone)]
pub struct Window {
    pub sign_in: Arc<SignIn>,
    /// How old a sign in may be.
    pub length: Duration,
}

/// An argument of an endpoint: the person of the request signed in recently. Without a session the
/// request is answered as `GET /api/session` is. A signed in person whose sign in is older gets
/// 403 with the reason `sign_in_not_recent`, and stays signed in.
pub struct RecentlySignedIn;

impl FromRequestParts<Window> for RecentlySignedIn {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, window: &Window) -> Result<Self, Response> {
        let jar = CookieJar::from_headers(&parts.headers);
        window.sign_in.signed_in(&jar).await?;
        let cookie = jar.get(sign_in::SESSION_COOKIE).map(Cookie::value);
        let age = passkey_age(&window.sign_in, cookie.unwrap_or_default());
        let age = timeout(sign_in::LIMIT, age).await;
        match age.unwrap_or(Err(Unavailable("the check took too long"))) {
            Ok(Some(age)) if age <= window.length => Ok(Self),
            Ok(_) => {
                let reason = Json(json!({ "reason": "sign_in_not_recent" }));
                Err(sign_in::private((StatusCode::FORBIDDEN, reason)))
            }
            Err(why) => {
                tracing::warn!("a sign in could not be checked: {why}");
                Err(sign_in::private(StatusCode::SERVICE_UNAVAILABLE))
            }
        }
    }
}

/// How long ago the person used the passkey to sign in to the session with the cookie value
/// `value`. `None`: that sign in did not use it, or the session is over.
async fn passkey_age(sign_in: &SignIn, value: &str) -> Result<Option<Duration>, Unavailable> {
    let (_turn, mut connection) = sign_in.connect().await?;
    let age = sqlx::query_scalar::<_, Option<f64>>(
        "SELECT EXTRACT(EPOCH FROM clock_timestamp() - passkey_at)::float8 FROM session \
         WHERE token_hash = $1 AND ended_at IS NULL",
    )
    .bind(session::hash(value))
    .fetch_optional(&mut connection)
    .await?;
    let _ = connection.close().await;
    // The database's clock can have been set back since the sign in.
    let age = age.flatten();
    Ok(age.map(|seconds| Duration::from_secs_f64(seconds.max(0.0))))
}
