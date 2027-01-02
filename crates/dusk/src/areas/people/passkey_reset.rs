//! The reset of a person's lost passkeys: `POST /api/people/{id}/passkey-reset`. A person with
//! `manage_people` and a recent sign in asks for it, for somebody else. First the person's
//! sessions end and no account can sign them in any more. Then the account at the identity
//! provider goes with its passkeys. With a mail server a new account takes its place, and the
//! identity provider mails a link that lasts 30 minutes. Without one, `dusk recover` on the host
//! makes both. The reset stays open until the person signs in, and asking again gives a new link,
//! also when the last time stopped half way. Nothing here logs or answers with a link. See
//! docs/sign-in.md.

use std::time::Duration;

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    Json,
};
use axum_extra::extract::cookie::CookieJar;
use serde::Serialize;
use serde_json::json;
use sqlx::{Connection, PgConnection, Postgres, Transaction};
use tokio::time::timeout;
use uuid::Uuid;

use super::{barred, manager, refused, unavailable, People, Refused, LOCK};
use crate::{
    invite, recover, refusal,
    security_events::{self, Event},
    session::{self, End, Person},
    sign_in::{self, Unavailable},
};

/// How long another reset, or a `dusk recover`, may hold up this one.
const TURN_LIMIT: Duration = Duration::from_secs(20);
/// How long the identity provider has for its part, the mails included.
const PROVIDER_LIMIT: Duration = Duration::from_secs(45);

/// The answer to a reset that was done.
#[derive(Serialize)]
struct Done {
    /// What whoever runs the server does for the link. None when it was mailed.
    command: Option<String>,
}

/// What came of a reset.
enum Outcome {
    /// Done, for the person with this address.
    Done(String),
    Refused(Refused),
    /// The sessions are ended, but the identity provider did not do all of its part.
    Unfinished(String),
}

/// What the command for the link of `email` is.
pub(super) fn command(email: &str) -> String {
    invite::command_line("recover", &email.to_lowercase())
}

/// `POST /api/people/{id}/passkey-reset`.
pub(super) async fn reset(
    State(state): State<People>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
) -> Result<Response, Response> {
    let person = manager(&state, &headers, &jar).await?;
    let id = Uuid::parse_str(&id).map_err(|_| refusal::not_found())?;
    // Before anything is changed.
    state.window.require(&jar).await?;
    // A task of its own: the reset also ends when the client no longer waits.
    let resetting = tokio::spawn(async move {
        let outcome = run(&state, &person, id).await;
        (state, person, outcome)
    });
    let (state, by, outcome) = resetting
        .await
        .map_err(|_| unavailable("the reset did not finish"))?;
    match outcome.map_err(|why| unavailable(why.0))? {
        Outcome::Done(email) => {
            let command = (!state.mail).then(|| command(&email));
            Ok(sign_in::private(Json(Done { command })))
        }
        Outcome::Refused(Refused::NoSuchPerson) => Err(refusal::not_found()),
        Outcome::Refused(Refused::OwnAccount) => Err(refused(StatusCode::CONFLICT, "own_account")),
        Outcome::Refused(Refused::NotActive) => {
            Err(refused(StatusCode::CONFLICT, "person_not_active"))
        }
        Outcome::Refused(Refused::Suspended) => Err(refused(
            StatusCode::FORBIDDEN,
            session::Refusal::Suspended.reason(),
        )),
        // Asked again, so that it is recorded and answered as every refusal is.
        Outcome::Refused(_) => {
            state.guard.require(by.id, super::MANAGE).await?;
            Err(unavailable("the capability changed during the request"))
        }
        Outcome::Unfinished(why) => {
            tracing::warn!("people: a passkey reset did not finish: {why}");
            Err(refused(StatusCode::SERVICE_UNAVAILABLE, "reset_unfinished"))
        }
    }
}

async fn run(state: &People, by: &Person, id: Uuid) -> Result<Outcome, Unavailable> {
    let late = || Unavailable("it took too long");
    let connected = timeout(sign_in::LIMIT, state.guard.sign_in.connect()).await;
    let (_turn, mut connection) = connected.map_err(|_| late())??;
    // Held until the connection closes, so that no `dusk recover` works on the same accounts.
    let lock = sqlx::query("SELECT pg_advisory_lock($1)").bind(recover::LOCK);
    timeout(TURN_LIMIT, lock.execute(&mut connection))
        .await
        .map_err(|_| late())??;

    // Dropped without a commit, it is rolled back.
    let mut transaction = connection.begin().await?;
    let beginning = begin(state, &mut transaction, by, id);
    let email = match timeout(sign_in::LIMIT, beginning)
        .await
        .map_err(|_| late())??
    {
        Ok(email) => email,
        Err(refused) => return Ok(Outcome::Refused(refused)),
    };
    transaction.commit().await?;

    let finishing = finish(state, &mut connection, id, &email);
    let finished = timeout(PROVIDER_LIMIT, finishing).await;
    let finished = finished.unwrap_or_else(|_| Err("it took too long".to_string()));
    // The outcome is known; how the goodbye goes does not change it.
    let _ = timeout(sign_in::LIMIT, connection.close()).await;
    Ok(match finished {
        Ok(()) => Outcome::Done(email),
        Err(why) => Outcome::Unfinished(why),
    })
}

/// Opens the reset of the person `id`, ends their sessions and records it, all or nothing.
/// Returns the person's address.
async fn begin(
    state: &People,
    transaction: &mut Transaction<'_, Postgres>,
    by: &Person,
    id: Uuid,
) -> Result<Result<String, Refused>, Unavailable> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK)
        .execute(&mut **transaction)
        .await?;
    // The person is held: a sign in that is making a session is waited for, and a later one sees
    // the reset.
    let found: Option<(String, String)> =
        sqlx::query_as("SELECT status, email FROM person WHERE id = $1 FOR NO KEY UPDATE")
            .bind(id)
            .fetch_optional(&mut **transaction)
            .await?;
    let Some((status, email)) = found else {
        return Ok(Err(Refused::NoSuchPerson));
    };
    if let Some(refused) = barred(state, transaction, by).await? {
        return Ok(Err(refused));
    }
    if id == by.id {
        return Ok(Err(Refused::OwnAccount));
    }
    if status != "active" {
        return Ok(Err(Refused::NotActive));
    }
    let had_link: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM passkey_reset \
             WHERE person_id = $1 AND expires_at IS NOT NULL)",
    )
    .bind(id)
    .fetch_one(&mut **transaction)
    .await?;
    sqlx::query(
        "INSERT INTO passkey_reset (person_id) VALUES ($1) \
         ON CONFLICT (person_id) DO UPDATE SET account = NULL, expires_at = NULL",
    )
    .bind(id)
    .execute(&mut **transaction)
    .await?;
    session::end_all(transaction, id, End::PasskeysReset).await?;
    let event = Event {
        action: match had_link {
            true => security_events::INVITATION_RESENT,
            false => security_events::PASSKEYS_RESET,
        },
        actor: Some(by.id),
        initiator: None,
        payload: json!({ "person": id }),
    };
    security_events::write(transaction, event).await?;
    Ok(Ok(email))
}

/// The identity provider's part: the old account goes, and with a mail server a new one gets a
/// link that is mailed to the person.
async fn finish(
    state: &People,
    connection: &mut PgConnection,
    id: Uuid,
    email: &str,
) -> Result<(), String> {
    let sign_in = &state.guard.sign_in;
    let why = |failure: recover::Failure| failure.text(false);
    let accounts = sign_in.accounts().map_err(|why| why.to_string())?;
    let issuer = accounts.issuer().await?;
    let address = email.to_lowercase();
    let replaced = recover::replaced(connection, &accounts, id, &issuer, &address)
        .await
        .map_err(why)?;
    recover::remove_accounts(&accounts, &replaced.accounts)
        .await
        .map_err(why)?;
    if !state.mail {
        return Ok(());
    }
    // The identity provider sends two mails. The mail drop keeps the first, of the account, and
    // passes the second on, with the link.
    let identity = sign_in.identity().map_err(|why| why.to_string())?;
    let mut catcher = recover::mail_connection(identity, &replaced.email)
        .await
        .map_err(why)?;
    let account = recover::new_account(
        connection,
        &accounts,
        &mut catcher,
        id,
        &issuer,
        &replaced.email,
        &replaced.language,
    )
    .await
    .map_err(why)?;
    let sent = recover::send_link(&accounts.provider, &mut catcher, &replaced.email, &account);
    match sent.await {
        // Only the mail has the link.
        Ok((_, expires)) => recover::link_until(connection, id, expires)
            .await
            .map_err(|_| "the database does not answer".to_string()),
        Err(failure) => {
            let _ = accounts.delete(&account).await;
            Err(why(failure))
        }
    }
}
