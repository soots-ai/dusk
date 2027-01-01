//! Sign out. The session in Dusk ends at once. Its end at the identity provider is kept in the
//! database until the identity provider has done it. See docs/sign-in.md.

use std::{sync::Arc, time::Duration};

use axum::{
    extract::State,
    http::{header, HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
};
use axum_extra::extract::cookie::{Cookie, CookieJar};
use sqlx::Connection;
use tokio::time::{sleep, timeout};
use url::form_urlencoded;

use crate::{
    migrations,
    session::{self, ProviderEnd},
    sign_in::{self, SignIn, Unavailable},
};

/// How long the sign out request waits for the identity provider. Without an answer by then, the
/// browser is told and the end at the identity provider goes on by itself.
const PROVIDER_WAIT: Duration = Duration::from_secs(4);
/// How long one end at the identity provider may take.
const END_LIMIT: Duration = Duration::from_secs(10);
/// How long to wait before looking again for an end that is still to be done.
const PAUSE: Duration = Duration::from_secs(2);

/// Whether the browser says that a page of Dusk sent the request. A browser sets these headers
/// itself. `SameSite=Lax` alone lets a sibling host through.
fn from_own_page(headers: &HeaderMap, public_url: Option<&str>) -> bool {
    if let Some(site) = headers.get("sec-fetch-site") {
        return site == "same-origin";
    }
    // A browser that does not send that header names the origin of the page.
    let origin = headers.get(header::ORIGIN);
    origin
        .zip(public_url)
        .is_some_and(|(origin, own)| origin == own)
}

/// `POST /api/sign-out`: ends the session of the cookie and removes the cookie. 403 when another
/// website asks, and 503 when the end cannot be recorded, which leaves the cookie.
pub async fn answer(
    State(sign_in): State<Arc<SignIn>>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Response {
    if !from_own_page(&headers, sign_in.public_url().ok()) {
        tracing::warn!("sign out: refused, the request is not from a page of Dusk");
        return sign_in::private(StatusCode::FORBIDDEN);
    }
    if let Some(value) = jar.get(sign_in::SESSION_COOKIE).map(Cookie::value) {
        let session = session::hash(value);
        let recorded = timeout(sign_in::LIMIT, record(&sign_in, &session)).await;
        let end = match recorded.unwrap_or(Err(Unavailable("it took too long"))) {
            Ok(end) => end,
            Err(why) => {
                tracing::warn!("sign out: {why}");
                return sign_in::private(StatusCode::SERVICE_UNAVAILABLE);
            }
        };
        if let Some(end) = end {
            // A task of its own: it goes on when the request no longer waits.
            let sign_in = Arc::clone(&sign_in);
            let ending = tokio::spawn(async move { finish(&sign_in, &end).await });
            // When it fails or takes longer, `run` does it again.
            let _ = timeout(PROVIDER_WAIT, ending).await;
        }
    }
    let jar = jar.add(sign_in::removal(sign_in::SESSION_COOKIE));
    sign_in::private((jar, StatusCode::NO_CONTENT)).into_response()
}

/// Records the end in the database. Returns what is to be ended at the identity provider.
async fn record(sign_in: &SignIn, session: &[u8]) -> Result<Option<ProviderEnd>, Unavailable> {
    let (_turn, mut connection) = sign_in.connect().await?;
    let end = session::sign_out(&mut connection, session).await?;
    let _ = connection.close().await;
    Ok(end)
}

/// Ends one session at the identity provider and records that this is done.
async fn finish(sign_in: &SignIn, end: &ProviderEnd) -> Result<(), Unavailable> {
    let ended = timeout(END_LIMIT, at_provider(sign_in, end)).await;
    ended.unwrap_or(Err(Unavailable("the identity provider does not answer")))?;
    let (_turn, mut connection) = sign_in.connect().await?;
    session::ended_at_provider(&mut connection, end).await?;
    let _ = connection.close().await;
    Ok(())
}

/// Ends the identity provider's own session, which revokes its refresh tokens, and revokes the
/// refresh token that Dusk holds, which can be newer than that session's end.
async fn at_provider(sign_in: &SignIn, end: &ProviderEnd) -> Result<(), Unavailable> {
    const NOT_ENDED: Unavailable = Unavailable("the identity provider did not end a session");
    // It becomes a part of an address.
    let provider_session = end
        .provider_session
        .as_deref()
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()));
    if let Some(id) = provider_session {
        let accounts = sign_in.accounts()?;
        let path = format!("/auth/v1/sessions/id/{id}");
        let answer = accounts
            .provider
            .send(Method::DELETE, &path, Some(&accounts.key), "")
            .await;
        // Not found: it has ended already.
        if !matches!(answer, Some((StatusCode::OK | StatusCode::NOT_FOUND, _))) {
            return Err(NOT_ENDED);
        }
    }
    let Some(token) = end.refresh_token.as_deref() else {
        return Ok(());
    };
    let form = form_urlencoded::Serializer::new(String::new())
        .append_pair("token", token)
        .append_pair("token_type_hint", "refresh_token")
        .append_pair("client_id", sign_in::CLIENT_ID)
        .append_pair("client_secret", &sign_in.client_secret()?)
        .finish();
    let address = format!("{}/auth/v1/oidc/token/revoke", sign_in.public_url()?);
    let request = axum::http::Request::post(address)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(form.into_bytes())
        .map_err(|_| NOT_ENDED)?;
    let answer = sign_in.direct()?.send(request).await?;
    match answer.status() {
        // 400 and 404: it does not take the token, so nobody can use it.
        StatusCode::OK | StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND => Ok(()),
        _ => Err(NOT_ENDED),
    }
}

/// Does every end that is still to be done at the identity provider. When the database cannot
/// say which, there is nothing to do yet: the next look asks again.
pub async fn finish_pending(sign_in: &SignIn) -> Result<(), Unavailable> {
    let Ok(pending) = pending(sign_in).await else {
        return Ok(());
    };
    let mut outcome = Ok(());
    for end in pending {
        // One that fails does not hold up the others.
        outcome = finish(sign_in, &end).await.and(outcome);
    }
    outcome
}

async fn pending(sign_in: &SignIn) -> Result<Vec<ProviderEnd>, Unavailable> {
    let (_turn, mut connection) = sign_in.connect().await?;
    let pending = session::pending_ends(&mut connection).await?;
    let _ = connection.close().await;
    Ok(pending)
}

/// Looks for as long as the server runs for ends that are still to be done: after the identity
/// provider did not answer, and after a stop of the server.
pub async fn run(sign_in: Arc<SignIn>) {
    // Without its tables there is nothing to look in.
    while !up_to_date(&sign_in).await {
        sleep(PAUSE).await;
    }
    let mut reported = false;
    loop {
        match finish_pending(&sign_in).await {
            Ok(()) => reported = false,
            Err(why) if !reported => {
                tracing::warn!("sign out is not complete yet, trying again: {why}");
                reported = true;
            }
            Err(_) => {}
        }
        sleep(PAUSE).await;
    }
}

/// Whether the database has this version's migrations.
async fn up_to_date(sign_in: &SignIn) -> bool {
    let check = async {
        let (_turn, mut connection) = sign_in.connect().await.ok()?;
        let applied = migrations::all_applied(&mut connection).await;
        let _ = connection.close().await;
        Some(applied)
    };
    timeout(sign_in::LIMIT, check).await.ok().flatten() == Some(true)
}

#[cfg(test)]
mod tests {
    use axum::http::{header, HeaderMap, HeaderValue};

    use super::from_own_page;

    fn headers(site: Option<&'static str>, origin: Option<&'static str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(site) = site {
            headers.insert("sec-fetch-site", HeaderValue::from_static(site));
        }
        if let Some(origin) = origin {
            headers.insert(header::ORIGIN, HeaderValue::from_static(origin));
        }
        headers
    }

    #[test]
    fn only_a_page_of_dusk_may_sign_a_person_out() {
        const OWN: &str = "https://dusk.example.org";
        for (site, origin) in [(Some("same-origin"), Some(OWN)), (None, Some(OWN))] {
            assert!(from_own_page(&headers(site, origin), Some(OWN)));
        }
        for (site, origin) in [
            (Some("cross-site"), Some("https://evil.example")),
            (Some("same-site"), Some("https://other.example.org")),
            (Some("none"), None),
            (None, Some("https://evil.example")),
            (None, Some("null")),
            (None, None),
        ] {
            let headers = headers(site, origin);
            assert!(!from_own_page(&headers, Some(OWN)), "{site:?} {origin:?}");
        }
        assert!(!from_own_page(&headers(None, Some(OWN)), None));
    }
}
