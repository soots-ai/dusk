//! Settings, Organization security: `GET /api/security-settings` says what they are, for a person
//! with `read_security_events`, and `POST /api/security-settings` changes one of them, for a person
//! with `manage_security`. See docs/sign-in.md.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::get,
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Connection, PgConnection};
use tokio::{
    sync::Mutex,
    time::{sleep, timeout},
};
use uuid::Uuid;

use super::{Area, Server};
use crate::{
    identity_setup,
    recent_sign_in::Window,
    refusal::Guard,
    security_events::{self, Event},
    security_settings::{self, SecuritySettings, SESSION_HOURS},
    session,
    sign_in::{self, SignIn, Unavailable},
    sign_out,
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

const CONFIRMATION_STRENGTHS: [&str; 2] = ["standard", "strict"];
/// The longest maximum session length, which takes a confirmation to choose.
const LONGEST_HOURS: i32 = SESSION_HOURS[3];
/// How long one change may take in all, the wait for its turn and the identity provider included.
/// The web client waits longer than this for its answer.
const CHANGE_LIMIT: Duration = Duration::from_secs(60);
/// How long to wait before looking again whether the identity provider is to be told anew.
const PAUSE: Duration = Duration::from_secs(2);

/// One at a time changes the settings or tells the identity provider about them.
static CHANGE: Mutex<()> = Mutex::const_new(());
/// Whether the identity provider may differ from the database: at the start, and after a change
/// that did not finish.
static UNSURE: AtomicBool = AtomicBool::new(true);

#[derive(Clone)]
struct Endpoint {
    guard: Guard,
    window: Window,
}

fn routes(server: &Server) -> Router {
    // Beside the requests: no page waits for the identity provider.
    tokio::spawn(keep_in_step(Arc::clone(&server.sign_in)));
    let endpoint = Endpoint {
        guard: Guard::shipped(Arc::clone(&server.sign_in)),
        window: Window::configured(Arc::clone(&server.sign_in)),
    };
    Router::new()
        .route("/api/security-settings", get(show).post(change))
        .with_state(endpoint)
}

/// The settings as the web client reads them.
#[derive(Serialize)]
struct Shown {
    mfa_required: bool,
    strength: &'static str,
    session_hours: i32,
}

/// 200 with the settings, and 403 for a person who may not open the section.
async fn show(State(endpoint): State<Endpoint>, jar: CookieJar) -> Result<Response, Response> {
    let guard = endpoint.guard;
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "read_security_events").await?;
    let read = timeout(sign_in::LIMIT, current(&guard.sign_in)).await;
    let settings = read
        .unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| unavailable("read", &why))?;
    Ok(sign_in::private(Json(Shown {
        mfa_required: settings.mfa_required,
        strength: strength(settings.strict_confirmation),
        session_hours: settings.session_hours,
    })))
}

fn strength(strict: bool) -> &'static str {
    CONFIRMATION_STRENGTHS[usize::from(strict)]
}

fn unavailable(what: &str, why: &Unavailable) -> Response {
    tracing::warn!("the security settings could not be {what}: {why}");
    sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
}

async fn current(sign_in: &SignIn) -> Result<SecuritySettings, Unavailable> {
    let (_turn, mut connection) = sign_in.connect().await?;
    let settings = security_settings::read(&mut connection).await?;
    let _ = connection.close().await;
    Ok(settings)
}

/// One setting and its new value, such as `{"mfa_required":false}`.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Change {
    MfaRequired(bool),
    Strength(Strength),
    SessionHours(i32),
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Strength {
    Standard,
    Strict,
}

impl Change {
    /// Whether it lowers the protection, which a person confirms.
    fn is_confirmation(self) -> bool {
        matches!(
            self,
            Self::MfaRequired(false)
                | Self::Strength(Strength::Standard)
                | Self::SessionHours(LONGEST_HOURS)
        )
    }

    /// The settings with this change made.
    fn applied_to(self, mut settings: SecuritySettings) -> SecuritySettings {
        match self {
            Self::MfaRequired(required) => settings.mfa_required = required,
            Self::Strength(strength) => {
                settings.strict_confirmation = strength == Strength::Strict;
            }
            Self::SessionHours(hours) => settings.session_hours = hours,
        }
        settings
    }

    /// The security event of the change from `old`.
    fn event(self, person: Uuid, old: SecuritySettings) -> Event {
        let new = self.applied_to(old);
        let on = |required: bool| Value::from(if required { "on" } else { "off" });
        let (action, old, new) = match self {
            Self::MfaRequired(_) => (
                security_events::MFA_REQUIREMENT_CHANGED,
                on(old.mfa_required),
                on(new.mfa_required),
            ),
            Self::Strength(_) => (
                security_events::CONFIRMATION_STRENGTH_CHANGED,
                strength(old.strict_confirmation).into(),
                strength(new.strict_confirmation).into(),
            ),
            Self::SessionHours(_) => (
                security_events::SESSION_LENGTH_CHANGED,
                old.session_hours.into(),
                new.session_hours.into(),
            ),
        };
        Event {
            action,
            actor: Some(person),
            initiator: None,
            payload: json!({ "old": old, "new": new }),
        }
    }
}

/// 204 once the change is made. 400 for a body that names no setting and value, 403 when another
/// website asks or for a person without the capability, or without the recent sign in that a
/// strict confirmation takes, and 503 when it cannot be made, which leaves the setting as it was.
async fn change(
    State(endpoint): State<Endpoint>,
    headers: HeaderMap,
    jar: CookieJar,
    body: String,
) -> Result<Response, Response> {
    let Endpoint { guard, window } = endpoint;
    let person = guard.sign_in.signed_in(&jar).await?;
    if !sign_out::from_own_page(&headers, guard.sign_in.public_url().ok()) {
        tracing::warn!("security settings: refused, the request is not from a page of Dusk");
        return Err(sign_in::private(StatusCode::FORBIDDEN));
    }
    guard.require(person.id, "manage_security").await?;
    let change = serde_json::from_str::<Change>(&body).ok().filter(|change| {
        !matches!(change, Change::SessionHours(hours) if !SESSION_HOURS.contains(hours))
    });
    let change = change.ok_or_else(|| {
        let help = "give one of mfa_required, strength or session_hours with its value.\n";
        sign_in::private((StatusCode::BAD_REQUEST, help))
    })?;
    // Asked here and judged with the setting as it is when the change is made.
    let recent = match change.is_confirmation() {
        true => window.require(&jar).await,
        false => Ok(()),
    };
    let sign_in = Arc::clone(&guard.sign_in);
    // A task of its own: a change that has begun is finished when the client no longer waits.
    let saving = tokio::spawn(async move {
        let saved = timeout(CHANGE_LIMIT, async {
            let _turn = CHANGE.lock().await;
            save(&sign_in, person.id, change, recent).await
        })
        .await;
        saved.unwrap_or_else(|_| {
            UNSURE.store(true, Ordering::Relaxed);
            Err(Unavailable("it took too long"))
        })
    });
    let saved = saving.await.unwrap_or(Err(Unavailable("it stopped")));
    match saved.map_err(|why| unavailable("changed", &why))? {
        Ok(()) => Ok(sign_in::private(StatusCode::NO_CONTENT)),
        Err(refused) => Err(refused),
    }
}

/// Makes the change, which the caller holds [`CHANGE`] for. `Err` inside: `recent`, the refusal
/// of a person who is to sign in again. A value that is set already changes nothing and adds no
/// event.
///
/// The identity provider is told about MFA before the database: passwords are blocked again before
/// MFA shows as on, and when a step fails the setting stays as it was.
async fn save(
    sign_in: &SignIn,
    person: Uuid,
    change: Change,
    recent: Result<(), Response>,
) -> Result<Result<(), Response>, Unavailable> {
    let (_turn, mut connection) = sign_in.connect().await?;
    let old = security_settings::read(&mut connection).await?;
    let new = change.applied_to(old);
    if new == old {
        return Ok(Ok(()));
    }
    if old.strict_confirmation && change.is_confirmation() {
        if let Err(refused) = recent {
            return Ok(Err(refused));
        }
    }
    let mfa_changes = new.mfa_required != old.mfa_required;
    if mfa_changes {
        // Until the database holds it, what the identity provider does may differ from it.
        UNSURE.store(true, Ordering::Relaxed);
        if let Err(why) = tell_provider(sign_in, new.mfa_required).await {
            tracing::warn!("security settings: could not {why}");
            restore(sign_in, old.mfa_required).await;
            return Err(Unavailable("the identity provider did not take the change"));
        }
    }
    if let Err(error) = store(&mut connection, person, change, old).await {
        // A commit that fails may have happened all the same: UNSURE stays, so that the database
        // is read again and the identity provider told what it holds. Passwords are blocked
        // meanwhile.
        if mfa_changes && !new.mfa_required {
            if let Err(why) = tell_provider(sign_in, true).await {
                tracing::warn!("security settings: could not {why}");
            }
        }
        return Err(error.into());
    }
    if mfa_changes {
        UNSURE.store(false, Ordering::Relaxed);
    }
    let _ = connection.close().await;
    Ok(Ok(()))
}

/// Writes the change, ends the sessions that it no longer allows and adds the event: all or none.
async fn store(
    connection: &mut PgConnection,
    person: Uuid,
    change: Change,
    old: SecuritySettings,
) -> Result<(), sqlx::Error> {
    let new = change.applied_to(old);
    let required_again = new.mfa_required && !old.mfa_required;
    let mut transaction = connection.begin().await?;
    // First: a session that is being made waits, and then follows the new settings.
    sqlx::query(
        "UPDATE security_settings SET mfa_required = $1, strict_confirmation = $2, \
         session_hours = $3, mfa_since = COALESCE($4, mfa_since)",
    )
    .bind(new.mfa_required)
    .bind(new.strict_confirmation)
    .bind(new.session_hours)
    .bind(required_again.then(|| security_events::now().unix_timestamp()))
    .execute(&mut *transaction)
    .await?;
    if required_again {
        session::end_without_mfa(&mut transaction).await?;
    }
    security_events::write(&mut transaction, change.event(person, old)).await?;
    transaction.commit().await
}

/// Has the identity provider ask for MFA and block passwords, or neither.
async fn tell_provider(sign_in: &SignIn, mfa_required: bool) -> Result<(), String> {
    let identity = sign_in.identity().map_err(|why| why.to_string())?;
    identity_setup::require_mfa(identity, sign_in.identity_provider(), mfa_required).await
}

/// Takes the identity provider back to `mfa_required` after it did not take a change whole. What
/// cannot be done now is done by [`keep_in_step`].
async fn restore(sign_in: &SignIn, mfa_required: bool) {
    match tell_provider(sign_in, mfa_required).await {
        Ok(()) => UNSURE.store(false, Ordering::Relaxed),
        Err(why) => tracing::warn!("security settings: could not {why}"),
    }
}

/// Tells the identity provider what the database holds about MFA, once after the start and again
/// after a change that did not finish: a stop in the middle of one leaves the two apart.
async fn keep_in_step(sign_in: Arc<SignIn>) {
    // Without the folder there is no identity provider that Dusk can change.
    let Ok(identity) = sign_in.identity().cloned() else {
        return;
    };
    let mut reported = false;
    loop {
        // Not before the first start of the identity provider, which blocks passwords itself,
        // and not before there is a database with this version's migrations.
        if UNSURE.load(Ordering::Relaxed)
            && !identity.join(identity_setup::PENDING).exists()
            && timeout(sign_in::LIMIT, sign_in.database_answers()).await == Ok(true)
        {
            let _turn = CHANGE.lock().await;
            if let Ok(Ok(settings)) = timeout(sign_in::LIMIT, current(&sign_in)).await {
                // A deployment from an earlier version has no key for this, and MFA stays on.
                let told = match settings.mfa_required && !identity_setup::can_change_mfa(&identity)
                {
                    true => Ok(()),
                    false => tell_provider(&sign_in, settings.mfa_required).await,
                };
                match told {
                    Ok(()) => {
                        UNSURE.store(false, Ordering::Relaxed);
                        reported = false;
                    }
                    Err(why) if !reported => {
                        tracing::warn!("security settings: could not {why}, trying again");
                        reported = true;
                    }
                    Err(_) => {}
                }
            }
        }
        sleep(PAUSE).await;
    }
}
