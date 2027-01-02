//! The organization's default language: `POST /api/default-language` sets it, for a person with
//! `manage_security`. Until someone has, `DUSK_DEFAULT_LANGUAGE` counts. See docs/languages.md.

use std::{sync::Arc, time::Duration};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::post,
    Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde::Deserialize;
use serde_json::json;
use sqlx::Connection;
use tokio::{
    sync::Mutex,
    time::{sleep, timeout},
};
use uuid::Uuid;

use super::{Area, Server};
use crate::{
    refusal::Guard,
    security_events::{self, Event},
    sign_in::{self, SignIn, Unavailable},
    sign_out, web,
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

/// How long to wait before asking a database again that could not say what was chosen.
const PAUSE: Duration = Duration::from_millis(500);

/// One at a time saves or reads the choice and tells the pages, so that they end up with what the
/// database holds.
static CHOICE: Mutex<()> = Mutex::const_new(());

fn routes(server: &Server) -> Router {
    // Beside the requests: no page waits for the database.
    tokio::spawn(load(Arc::clone(&server.sign_in)));
    Router::new()
        .route("/api/default-language", post(change))
        .with_state(Guard::shipped(Arc::clone(&server.sign_in)))
}

#[derive(Deserialize)]
struct Change {
    language: String,
}

/// 204 once the choice is saved, 400 for a language that Dusk does not have, and 403 when
/// another website asks or for a person without the capability.
async fn change(
    State(guard): State<Guard>,
    headers: HeaderMap,
    jar: CookieJar,
    body: String,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    if !sign_out::from_own_page(&headers, guard.sign_in.public_url().ok()) {
        tracing::warn!("default language: refused, the request is not from a page of Dusk");
        return Err(sign_in::private(StatusCode::FORBIDDEN));
    }
    guard.require(person.id, "manage_security").await?;
    let language = serde_json::from_str::<Change>(&body)
        .ok()
        .and_then(|change| web::language(&change.language))
        .ok_or_else(|| sign_in::private((StatusCode::BAD_REQUEST, "language is en or nl.\n")))?;
    let sign_in = Arc::clone(&guard.sign_in);
    // A task of its own: what is saved is also served when the client no longer waits.
    let saving = tokio::spawn(async move {
        let _turn = CHOICE.lock().await;
        let saved = timeout(sign_in::LIMIT, save(&sign_in, person.id, language)).await;
        saved.unwrap_or(Err(Unavailable("it took too long")))?;
        web::choose(Some(language));
        Ok(())
    });
    let saved = saving.await.unwrap_or(Err(Unavailable("it stopped")));
    saved.map_err(|why: Unavailable| {
        tracing::warn!("the default language was not saved: {why}");
        sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
    })?;
    Ok(sign_in::private(StatusCode::NO_CONTENT))
}

/// Keeps the choice and adds the event: both or neither. Choosing what is already chosen changes
/// nothing and adds none.
async fn save(sign_in: &SignIn, person: Uuid, language: &str) -> Result<(), Unavailable> {
    let (_turn, mut connection) = sign_in.connect().await?;
    let mut transaction = connection.begin().await?;
    let saved = sqlx::query(
        "INSERT INTO default_language (language) VALUES ($1) \
         ON CONFLICT (only_row) DO UPDATE SET language = excluded.language \
         WHERE default_language.language <> excluded.language",
    )
    .bind(language)
    .execute(&mut *transaction)
    .await?;
    if saved.rows_affected() > 0 {
        let changed = Event {
            action: security_events::DEFAULT_LANGUAGE_CHANGED,
            actor: Some(person),
            initiator: None,
            payload: json!({ "language": language }),
        };
        security_events::write(&mut transaction, changed).await?;
    }
    transaction.commit().await?;
    let _ = connection.close().await;
    Ok(())
}

/// Tells the pages what was chosen before the server started, once the database can say.
async fn load(sign_in: Arc<SignIn>) {
    loop {
        // Without this version's migrations there may be nothing to read.
        if timeout(sign_in::LIMIT, sign_in.database_answers()).await == Ok(true) {
            let _turn = CHOICE.lock().await;
            if let Ok(Ok(chosen)) = timeout(sign_in::LIMIT, read(&sign_in)).await {
                web::choose(chosen);
                return;
            }
        }
        sleep(PAUSE).await;
    }
}

async fn read(sign_in: &SignIn) -> Result<Option<&'static str>, Unavailable> {
    let (_turn, mut connection) = sign_in.connect().await?;
    let chosen: Option<String> = sqlx::query_scalar("SELECT language FROM default_language")
        .fetch_optional(&mut connection)
        .await?;
    let _ = connection.close().await;
    Ok(chosen.as_deref().and_then(web::language))
}
