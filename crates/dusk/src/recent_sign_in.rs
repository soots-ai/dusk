//! A recent sign in, for an endpoint that does a sensitive action: one in which the person used
//! the passkey, no longer ago than a window. See docs/sign-in.md.

use std::{sync::Arc, time::Duration};

use axum::{http::StatusCode, response::Response, Json};
use axum_extra::extract::cookie::{Cookie, CookieJar};
use serde_json::json;
use sqlx::Connection;
use tokio::time::timeout;

use crate::{
    config, session,
    sign_in::{self, SignIn, Unavailable},
};

/// Who is signed in, and how old a sign in may be. Also the state of a router whose endpoints
/// take [`RecentlySignedIn`].
#[derive(Clone)]
pub struct Window {
    pub sign_in: Arc<SignIn>,
    /// How old a sign in may be.
    pub length: Duration,
}

impl Window {
    /// The window of the settings.
    pub fn configured(sign_in: Arc<SignIn>) -> Self {
        // The start has refused a value that is not allowed.
        let minutes = config::recent_sign_in_from_environment()
            .unwrap_or_else(|message| crate::refuse(&message));
        Self {
            sign_in,
            length: Duration::from_secs(u64::from(minutes) * 60),
        }
    }

    /// Whether the person of the request signed in recently, or the answer that turns the
    /// request down. Without a session it is answered as `GET /api/session` is. A signed in
    /// person whose sign in is older gets 403 with the reason `sign_in_not_recent`, and stays
    /// signed in.
    pub async fn require(&self, jar: &CookieJar) -> Result<(), Response> {
        self.sign_in.signed_in(jar).await?;
        let cookie = jar.get(sign_in::SESSION_COOKIE).map(Cookie::value);
        let age = passkey_age(&self.sign_in, cookie.unwrap_or_default());
        let age = timeout(sign_in::LIMIT, age).await;
        match age.unwrap_or(Err(Unavailable("the check took too long"))) {
            Ok(Some(age)) if age <= self.length => Ok(()),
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

/// An argument of an endpoint that always asks: the person of the request signed in recently, as
/// [`Window::require`] checks it.
#[cfg(feature = "test-action")]
pub struct RecentlySignedIn;

#[cfg(feature = "test-action")]
impl axum::extract::FromRequestParts<Window> for RecentlySignedIn {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        window: &Window,
    ) -> Result<Self, Response> {
        window
            .require(&CookieJar::from_headers(&parts.headers))
            .await
            .map(|()| Self)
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
