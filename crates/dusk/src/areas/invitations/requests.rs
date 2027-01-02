//! The invitations of the settings, for a person with `invite_person`: `GET /api/invitations`
//! lists those that are open or accepted, `POST /api/invitations` makes one,
//! `POST /api/invitations/{id}/resend` sends an expired one again and
//! `DELETE /api/invitations/{id}` removes one. See docs/invitations.md.

use std::{
    future::Future,
    pin::pin,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{delete, get, post},
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{Connection, PgConnection, Postgres, Transaction};
use time::OffsetDateTime;
use tokio::{sync::oneshot, time::timeout};
use uuid::Uuid;

use crate::{
    areas::{people, Server},
    config,
    invitation_domains,
    invite::{self, Accounts},
    recent_sign_in::Window,
    refusal::{self, Guard},
    security_events::{self, Event},
    session::Person,
    sign_in::{self, Unavailable},
    sign_out,
};

/// What it takes to see, make, send again or remove an invitation.
const INVITE: &str = "invite_person";
/// What it takes on top to invite an administrator, which also asks for a recent sign in.
const INVITE_ADMINISTRATOR: &str = "invite_administrator";
/// The roles a person can be invited with. The policies give the first only to who may.
const ADMINISTRATOR: &str = "administrator";
const ROLES: [&str; 4] = [ADMINISTRATOR, "owner", "member", "viewer"];
const DEFAULT_ROLE: &str = "member";
/// The most characters a name can have.
const NAME_LIMIT: usize = 200;

#[derive(Clone)]
struct Invitations {
    guard: Guard,
    window: Window,
    /// Whether a mail server is set, so that the identity provider's mail reaches people.
    mail: bool,
    /// The language of a new account, and so of its mail.
    language: &'static str,
}

pub fn routes(server: &Server) -> Router {
    let public_host = config::public_url_from_environment().map(|url| url.host);
    let public_host = public_host.as_deref().unwrap_or("localhost");
    // The start has refused values that are not allowed.
    let mail = config::smtp_from_environment(public_host)
        .unwrap_or_else(|message| crate::refuse(&message))
        .is_some();
    let language = config::default_language_from_environment()
        .unwrap_or_else(|message| crate::refuse(&message));
    let state = Invitations {
        guard: Guard::shipped(Arc::clone(&server.sign_in)),
        window: Window::configured(Arc::clone(&server.sign_in)),
        mail,
        language: language.unwrap_or("en"),
    };
    Router::new()
        .route("/api/invitations", get(list).merge(post(invite_person)))
        .route("/api/invitations/{id}", delete(remove))
        .route("/api/invitations/{id}/resend", post(resend))
        .with_state(state)
}

/// What the page shows.
#[derive(Serialize)]
struct Listed {
    /// Whether the identity provider mails the link.
    mail: bool,
    /// The roles that the person who asks may invite with.
    roles: Vec<&'static str>,
    /// The role that the dialog starts with.
    default_role: &'static str,
    invitations: Vec<Open>,
}

/// An invitation that is open, or that the person has accepted.
#[derive(Serialize)]
struct Open {
    id: Uuid,
    email: String,
    name: Option<String>,
    role: String,
    /// Both in milliseconds since 1970.
    invited_at: i64,
    expires_at: i64,
    invited_by: Option<String>,
    /// Whether the person has joined with it.
    joined: bool,
    expired: bool,
    /// Whether the person who asks may send it again now.
    resend: bool,
    /// What whoever runs the server does for the link, while there is no mail server.
    command: Option<String>,
}

#[derive(sqlx::FromRow)]
struct Stored {
    id: Uuid,
    email: String,
    name: Option<String>,
    role: String,
    invited_at: OffsetDateTime,
    expires_at: OffsetDateTime,
    invited_by: Option<String>,
    joined: bool,
    expired: bool,
}

/// `GET /api/invitations`.
async fn list(State(state): State<Invitations>, jar: CookieJar) -> Result<Response, Response> {
    let person = state.guard.sign_in.signed_in(&jar).await?;
    state.guard.require(person.id, INVITE).await?;
    let held = state.guard.capabilities(person.id).await?;
    let administrators = held.contains(&INVITE_ADMINISTRATOR);
    let may = |role: &str| role != ADMINISTRATOR || administrators;
    let stored: Vec<Stored> = within(async {
        let (_turn, mut connection) = state.guard.sign_in.connect().await?;
        let stored = sqlx::query_as(
            "SELECT i.id, i.email, i.name, i.role, i.invited_at, i.expires_at, \
                 p.email AS invited_by, i.status = 'joined' AS joined, \
                 i.status <> 'joined' AND i.expires_at <= clock_timestamp() AS expired \
             FROM invitation i LEFT JOIN person p ON p.id = i.invited_by \
             WHERE NOT i.becomes_first_administrator AND i.role IS NOT NULL \
                 AND i.status IN ('pending', 'expired', 'joined') \
             ORDER BY i.invited_at, i.email",
        )
        .fetch_all(&mut connection)
        .await?;
        let _ = connection.close().await;
        Ok(stored)
    })
    .await?;
    let invitations = stored
        .into_iter()
        .map(|stored| {
            let may = may(&stored.role);
            let open = !stored.joined && !stored.expired;
            let command = (!state.mail && open && may).then(|| command(&stored.email));
            Open {
                id: stored.id,
                invited_at: milliseconds(stored.invited_at),
                expires_at: milliseconds(stored.expires_at),
                invited_by: stored.invited_by,
                joined: stored.joined,
                expired: stored.expired,
                resend: stored.expired && may,
                command,
                email: stored.email,
                name: stored.name,
                role: stored.role,
            }
        })
        .collect();
    let listed = Listed {
        mail: state.mail,
        roles: ROLES.into_iter().filter(|role| may(role)).collect(),
        default_role: DEFAULT_ROLE,
        invitations,
    };
    Ok(sign_in::private(Json(listed)))
}

/// What is sent to invite a person.
#[derive(Deserialize)]
struct Typed {
    email: String,
    #[serde(default)]
    name: String,
    role: String,
}

/// The answer to an invitation that was made or sent again.
#[derive(Serialize)]
struct Sent {
    /// What whoever runs the server does for the link. None when it was mailed.
    command: Option<String>,
}

/// Who asks for a change: a signed in person who may invite, from a page of Dusk. The
/// capability is asked first, so that every refusal of it is recorded.
async fn changing(
    state: &Invitations,
    headers: &HeaderMap,
    jar: &CookieJar,
) -> Result<Person, Response> {
    let person = state.guard.sign_in.signed_in(jar).await?;
    state.guard.require(person.id, INVITE).await?;
    if !sign_out::from_own_page(headers, state.guard.sign_in.public_url().ok()) {
        tracing::warn!("invitations: refused, the request is not from a page of Dusk");
        return Err(sign_in::private(StatusCode::FORBIDDEN));
    }
    Ok(person)
}

/// What inviting with `role` takes on top.
async fn allowed_role(
    state: &Invitations,
    person: &Person,
    jar: &CookieJar,
    role: &str,
) -> Result<(), Response> {
    if role == ADMINISTRATOR {
        state.guard.require(person.id, INVITE_ADMINISTRATOR).await?;
        state.window.require(jar).await?;
    }
    Ok(())
}

/// `POST /api/invitations`.
async fn invite_person(
    State(state): State<Invitations>,
    headers: HeaderMap,
    jar: CookieJar,
    body: Result<Json<Typed>, JsonRejection>,
) -> Result<Response, Response> {
    let person = changing(&state, &headers, &jar).await?;
    let Json(typed) = body.map_err(|rejection| {
        sign_in::private((rejection.status(), "The request cannot be read.\n"))
    })?;
    let role = ROLES
        .into_iter()
        .find(|role| *role == typed.role)
        .ok_or_else(|| refused(StatusCode::UNPROCESSABLE_ENTITY, "role_unknown"))?;
    allowed_role(&state, &person, &jar, role).await?;
    let email = invite::address(typed.email.trim())
        .ok_or_else(|| refused(StatusCode::UNPROCESSABLE_ENTITY, "email_invalid"))?;
    let name = typed.name.replace(char::is_control, " ");
    let name = name.trim();
    if name.chars().count() > NAME_LIMIT {
        return Err(refused(StatusCode::UNPROCESSABLE_ENTITY, "name_too_long"));
    }
    let new = New {
        email,
        name: (!name.is_empty()).then(|| name.to_string()),
        role,
        by: person.id,
    };
    apart(|committing| async move { make(&state, new, &committing).await }).await
}

struct New {
    email: String,
    name: Option<String>,
    role: &'static str,
    by: Uuid,
}

/// Why a change was not made.
enum Trouble {
    /// The answer says it.
    Refused(Response),
    /// It could not be done now.
    Unavailable(String),
}

impl From<sqlx::Error> for Trouble {
    fn from(error: sqlx::Error) -> Self {
        Self::Unavailable(Unavailable::from(error).to_string())
    }
}

impl From<Unavailable> for Trouble {
    fn from(unavailable: Unavailable) -> Self {
        Self::Unavailable(unavailable.to_string())
    }
}

impl From<String> for Trouble {
    fn from(why: String) -> Self {
        Self::Unavailable(why)
    }
}

/// Makes the invitation, its account when the link is mailed and its security event, or none of
/// them.
async fn make(state: &Invitations, new: New, committing: &AtomicBool) -> Result<Response, Trouble> {
    let sign_in = &state.guard.sign_in;
    let accounts = Arc::new(sign_in.accounts()?);
    let (_turn, mut connection) = sign_in.connect().await?;
    let mut transaction = one_at_a_time(&mut connection).await?;
    in_the_domains(&mut transaction, &new.email).await?;
    let taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM person WHERE lower(email) = $1 AND status <> 'removed') \
             OR EXISTS (SELECT FROM invitation WHERE lower(email) = $1 \
                 AND NOT becomes_first_administrator AND status IN ('pending', 'expired'))",
    )
    .bind(&new.email)
    .fetch_one(&mut *transaction)
    .await?;
    if taken {
        return Err(address_taken());
    }
    // The account of a person who was removed does not keep the address taken.
    people::delete_left_account(&accounts, &mut transaction, &new.email).await?;
    if has_set_up(&accounts, &new.email).await? {
        return Err(address_taken());
    }
    // An invitation of the first administrator that nobody used must not count any more.
    sqlx::query(
        "UPDATE invitation SET status = 'expired' \
         WHERE email = $1 AND becomes_first_administrator AND status = 'pending'",
    )
    .bind(&new.email)
    .execute(&mut *transaction)
    .await?;
    let id: Uuid = sqlx::query_scalar(
        "WITH new AS (\
             INSERT INTO invitation \
                 (email, name, role, invited_by, invited_at, status, expires_at) \
             VALUES ($1, $2, $3, $4, clock_timestamp(), 'pending', \
                 clock_timestamp() + interval '3 days') \
             RETURNING id\
         ), person AS (\
             INSERT INTO pending_person (invitation_id) SELECT id FROM new\
         ) \
         SELECT id FROM new",
    )
    .bind(&new.email)
    .bind(&new.name)
    .bind(new.role)
    .bind(new.by)
    .fetch_one(&mut *transaction)
    .await?;
    let payload = json!({ "invitation": id, "role": new.role });
    let event = Event {
        action: security_events::INVITATION_SENT,
        actor: Some(new.by),
        initiator: None,
        payload,
    };
    send(
        state,
        accounts,
        transaction,
        id,
        &new.email,
        event,
        committing,
    )
    .await
}

/// Asks for the account of `email`, for which the identity provider mails a link. The account is
/// removed again unless the sender that comes with it is used, also when whoever asked gave up
/// before the identity provider answered: so the request goes on by itself.
async fn create_account(
    accounts: Arc<Accounts>,
    email: &str,
    language: &'static str,
) -> Result<(String, oneshot::Sender<()>), Trouble> {
    let (answer, answered) = oneshot::channel();
    let (keep, kept) = oneshot::channel();
    let email = email.to_string();
    tokio::spawn(async move {
        let made = accounts.create(&email, language).await;
        let account = made.as_ref().ok().cloned();
        // Nobody may wait for the answer any more.
        let _ = answer.send(made);
        if let (Err(_), Some(account)) = (kept.await, account) {
            if let Err(why) = accounts.delete(&account).await {
                tracing::warn!("invitations: an account without an invitation stayed: {why}");
            }
        }
    });
    let account = answered
        .await
        .map_err(|_| Trouble::Unavailable("it did not finish".into()))??;
    Ok((account, keep))
}

/// Mails the link when there is a mail server, adds the event and commits. Leaves no account
/// behind when it fails or is given up.
async fn send(
    state: &Invitations,
    accounts: Arc<Accounts>,
    mut transaction: Transaction<'_, Postgres>,
    id: Uuid,
    email: &str,
    event: Event,
    committing: &AtomicBool,
) -> Result<Response, Trouble> {
    let made = match state.mail {
        true => {
            accounts.remove_unused(email).await?;
            Some(create_account(accounts, email, state.language).await?)
        }
        false => None,
    };
    // The link lives 3 days from when the account is made, so the invitation must too.
    sqlx::query(
        "UPDATE invitation SET status = 'pending', account = $2, \
             expires_at = clock_timestamp() + interval '3 days' \
         WHERE id = $1",
    )
    .bind(id)
    .bind(made.as_ref().map(|(account, _)| account))
    .execute(&mut *transaction)
    .await?;
    security_events::write(&mut transaction, event).await?;
    committing.store(true, Ordering::Relaxed);
    transaction.commit().await?;
    if let Some((_, keep)) = made {
        // The invitation is stored: the account stays.
        let _ = keep.send(());
    }
    let command = (!state.mail).then(|| command(email));
    Ok(sign_in::private(Json(Sent { command })))
}

/// An open invitation made in the settings.
#[derive(sqlx::FromRow)]
struct Found {
    email: String,
    role: String,
    account: Option<String>,
    expired: bool,
}

/// The open invitation `id`, which no other request changes until the transaction ends.
async fn find(connection: &mut PgConnection, id: Uuid) -> Result<Found, Trouble> {
    sqlx::query_as(
        "SELECT email, role, account, expires_at <= clock_timestamp() AS expired \
         FROM invitation \
         WHERE id = $1 AND NOT becomes_first_administrator AND role IS NOT NULL \
             AND status IN ('pending', 'expired') \
         FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(connection)
    .await?
    .ok_or_else(|| Trouble::Refused(refusal::not_found()))
}

/// `POST /api/invitations/{id}/resend`.
async fn resend(
    State(state): State<Invitations>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
) -> Result<Response, Response> {
    let person = changing(&state, &headers, &jar).await?;
    let id = Uuid::parse_str(&id).map_err(|_| refusal::not_found())?;
    // The role of an invitation never changes, so what it takes can be asked before.
    let role = within(async {
        let (_turn, mut connection) = state.guard.sign_in.connect().await?;
        let role =
            sqlx::query_scalar::<_, Option<String>>("SELECT role FROM invitation WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut connection)
                .await?;
        let _ = connection.close().await;
        Ok(role.flatten())
    })
    .await?
    .ok_or_else(refusal::not_found)?;
    allowed_role(&state, &person, &jar, &role).await?;
    apart(|committing| async move { send_again(&state, id, person.id, &committing).await }).await
}

async fn send_again(
    state: &Invitations,
    id: Uuid,
    by: Uuid,
    committing: &AtomicBool,
) -> Result<Response, Trouble> {
    let sign_in = &state.guard.sign_in;
    let accounts = Arc::new(sign_in.accounts()?);
    let (_turn, mut connection) = sign_in.connect().await?;
    let mut transaction = one_at_a_time(&mut connection).await?;
    let found = find(&mut transaction, id).await?;
    if !found.expired {
        return Err(Trouble::Refused(refused(
            StatusCode::CONFLICT,
            "not_expired",
        )));
    }
    // A new link is a new invitation, so the limit of today counts.
    in_the_domains(&mut transaction, &found.email).await?;
    // A person with a passkey has an account: they sign in.
    if has_set_up(&accounts, &found.email).await? {
        return Err(address_taken());
    }
    // The old link stops working.
    if let Some(account) = &found.account {
        accounts.delete(account).await?;
    }
    let event = Event {
        action: security_events::INVITATION_RESENT,
        actor: Some(by),
        initiator: None,
        payload: json!({ "invitation": id, "role": found.role }),
    };
    send(
        state,
        accounts,
        transaction,
        id,
        &found.email,
        event,
        committing,
    )
    .await
}

/// `DELETE /api/invitations/{id}`: the invited person is deleted.
async fn remove(
    State(state): State<Invitations>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
) -> Result<Response, Response> {
    let person = changing(&state, &headers, &jar).await?;
    let id = Uuid::parse_str(&id).map_err(|_| refusal::not_found())?;
    apart(|committing| async move { delete_invited(&state, id, person.id, &committing).await })
        .await
}

async fn delete_invited(
    state: &Invitations,
    id: Uuid,
    by: Uuid,
    committing: &AtomicBool,
) -> Result<Response, Trouble> {
    let sign_in = &state.guard.sign_in;
    let accounts = Arc::new(sign_in.accounts()?);
    let (_turn, mut connection) = sign_in.connect().await?;
    let mut transaction = one_at_a_time(&mut connection).await?;
    let found = find(&mut transaction, id).await?;
    // The account that `dusk invite` or a mail was made for, and any other of the address that
    // no person signs in with.
    let mut theirs: Vec<String> = found.account.into_iter().collect();
    if let Some(user) = accounts.find(&found.email).await? {
        theirs.push(invite::user_id(&user)?);
    }
    theirs.dedup();
    for account in theirs {
        let joined: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT FROM person_identity WHERE subject = $1)")
                .bind(&account)
                .fetch_one(&mut *transaction)
                .await?;
        if !joined {
            accounts.delete(&account).await?;
        }
    }
    sqlx::query("DELETE FROM pending_person WHERE invitation_id = $1")
        .bind(id)
        .execute(&mut *transaction)
        .await?;
    // The address stays for the security events to name.
    sqlx::query(
        "UPDATE invitation SET status = 'removed', name = NULL, account = NULL WHERE id = $1",
    )
    .bind(id)
    .execute(&mut *transaction)
    .await?;
    let event = Event {
        action: security_events::INVITATION_REMOVED,
        actor: Some(by),
        initiator: None,
        payload: json!({ "invitation": id }),
    };
    security_events::write(&mut transaction, event).await?;
    committing.store(true, Ordering::Relaxed);
    transaction.commit().await?;
    Ok(sign_in::private(StatusCode::NO_CONTENT))
}

/// Refuses an address that the limit to the organization's domains leaves out.
async fn in_the_domains(connection: &mut PgConnection, email: &str) -> Result<(), Trouble> {
    match invitation_domains::refusing(connection, email).await? {
        None => Ok(()),
        Some(domains) => {
            let body = Json(json!({ "reason": "email_outside_domains", "domains": domains }));
            let answer = sign_in::private((StatusCode::UNPROCESSABLE_ENTITY, body));
            Err(Trouble::Refused(answer))
        }
    }
}

/// A transaction that waits until no other request, and no `dusk invite`, changes invitations.
async fn one_at_a_time(
    connection: &mut PgConnection,
) -> Result<Transaction<'_, Postgres>, sqlx::Error> {
    // Dropped without a commit, it is rolled back.
    let mut transaction = connection.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(invite::LOCK)
        .execute(&mut *transaction)
        .await?;
    Ok(transaction)
}

/// Whether the identity provider has an account of `email` that the person has set up.
async fn has_set_up(accounts: &Accounts, email: &str) -> Result<bool, String> {
    let account = accounts.find(email).await?;
    Ok(account.is_some_and(|account| account["account_type"] != "new"))
}

/// What whoever runs the server does to get the link of `email`. A shell takes no part of the
/// address for its own.
fn command(email: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "@._+-".contains(c);
    let argument = match email.chars().all(plain) {
        true => email.to_string(),
        false => format!("'{}'", email.replace('\'', r"'\''")),
    };
    // Nor does `dusk` take it for an option.
    let end_of_options = if email.starts_with('-') { "-- " } else { "" };
    format!("dusk invite {end_of_options}{argument}")
}

fn milliseconds(moment: OffsetDateTime) -> i64 {
    // Far from the ends of what an i64 holds.
    (moment.unix_timestamp_nanos() / 1_000_000) as i64
}

fn refused(status: StatusCode, reason: &str) -> Response {
    sign_in::private((status, Json(json!({ "reason": reason }))))
}

fn address_taken() -> Trouble {
    Trouble::Refused(refused(StatusCode::CONFLICT, "address_taken"))
}

/// Does a change in a task of its own, so that it also ends when the client no longer waits. One
/// that takes too long is given up, unless its commit has begun: only the answer to that says
/// whether the change was made. A change sets the flag it gets before it commits.
async fn apart<Doing>(change: impl FnOnce(Arc<AtomicBool>) -> Doing) -> Result<Response, Response>
where
    Doing: Future<Output = Result<Response, Trouble>> + Send + 'static,
{
    let committing = Arc::new(AtomicBool::new(false));
    let change = change(Arc::clone(&committing));
    let changing = tokio::spawn(async move {
        let mut change = pin!(change);
        match timeout(sign_in::LIMIT, &mut change).await {
            Ok(done) => done,
            Err(_) if committing.load(Ordering::Relaxed) => change.await,
            Err(_) => Err(Trouble::Unavailable("it took too long".into())),
        }
    });
    let changed = changing
        .await
        .unwrap_or_else(|_| Err(Trouble::Unavailable("it did not finish".into())));
    changed.map_err(|trouble| match trouble {
        Trouble::Refused(response) => response,
        Trouble::Unavailable(why) => unavailable(&why),
    })
}

/// What `work` reads, or 503 when it cannot in time.
async fn within<T>(work: impl Future<Output = Result<T, Unavailable>>) -> Result<T, Response> {
    let done = timeout(sign_in::LIMIT, work).await;
    done.unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| unavailable(why.0))
}

fn unavailable(why: &str) -> Response {
    tracing::warn!("invitations: {why}");
    sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{to_bytes, Body},
        http::{uri::Authority, Request},
    };
    use tower::ServiceExt;

    use super::*;
    use crate::{
        ready::Database,
        registry::tests::Postgres17,
        session::{self, SignedIn},
        sign_in::SignIn,
    };

    #[test]
    fn a_shell_takes_no_part_of_an_invited_address_for_its_own() {
        for (email, expected) in [
            (
                "kim.de-vries+x@example.test",
                "dusk invite kim.de-vries+x@example.test",
            ),
            (
                "`reboot`@example.test",
                "dusk invite '`reboot`@example.test'",
            ),
            (
                "o'neil@example.test",
                r"dusk invite 'o'\''neil@example.test'",
            ),
            ("-h@example.test", "dusk invite -- -h@example.test"),
        ] {
            assert_eq!(command(email), expected);
        }
    }

    /// Without the capability the server refuses, whatever the page shows.
    #[tokio::test]
    async fn a_viewer_can_neither_invite_nor_list_invitations() {
        let postgres = Postgres17::start().await;
        let mut connection = postgres.connect().await;
        let port: String = sqlx::query_scalar("SHOW port")
            .fetch_one(&mut connection)
            .await
            .unwrap();
        let url = format!("postgres://postgres@127.0.0.1:{port}/postgres");

        // The identity provider: it has each signed in account, and none for an address.
        let account = |Path(id): Path<String>| async move {
            Json(json!({ "id": id, "email": "kim@example.test", "enabled": true }))
        };
        let app = Router::new().route("/auth/v1/users/{id}", get(account));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let provider: Authority = listener.local_addr().unwrap().to_string().parse().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await });
        let identity = tempfile::tempdir().unwrap();
        std::fs::create_dir(identity.path().join("keys")).unwrap();
        std::fs::write(identity.path().join("keys/dusk"), "dusk$key").unwrap();

        let database = Database::from_url(&url).unwrap();
        let sign_in = Arc::new(SignIn::new(
            database.clone(),
            provider.clone(),
            Some("https://dusk.example.test".to_string()),
            Some(identity.path().to_path_buf()),
        ));
        let app = routes(&Server {
            database,
            identity_provider: provider,
            sign_in,
        });

        // The owner shows that the request itself is one that the server takes.
        for (role, listed, invited, count) in [("viewer", 403, 403, 0), ("owner", 200, 200, 1)] {
            sqlx::query(
                "WITH new AS (INSERT INTO person (email, status) VALUES ($1, 'active') \
                     RETURNING id), \
                 given AS (INSERT INTO role_assignment (person_id, role) SELECT id, $1 FROM new) \
                 INSERT INTO person_identity (issuer, subject, person_id) \
                 SELECT 'https://issuer.test', $1, id FROM new",
            )
            .bind(role)
            .execute(&mut connection)
            .await
            .unwrap();
            let signed_in = SignedIn {
                access_token: String::new(),
                id_token: String::new(),
                refresh_token: None,
                renew_after: std::time::Duration::from_secs(1800),
                methods: vec!["mfa".to_string()],
                provider_session: None,
                with_passkey: true,
            };
            let session = session::create(&mut connection, "https://issuer.test", role, &signed_in)
                .await
                .unwrap()
                .expect("a session");
            let typed = json!({ "email": "lee@example.test", "role": "member" });
            for (method, body, expected) in [
                ("GET", String::new(), listed),
                ("POST", typed.to_string(), invited),
            ] {
                let request = Request::builder()
                    .method(method)
                    .uri("/api/invitations")
                    .header("cookie", format!("{}={session}", sign_in::SESSION_COOKIE))
                    .header("sec-fetch-site", "same-origin")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap();
                let answer = app.clone().oneshot(request).await.unwrap();
                assert_eq!(answer.status(), expected, "{role} {method}");
                let body = to_bytes(answer.into_body(), 65536).await.unwrap();
                let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
                if expected == 403 {
                    assert_eq!(body["reason"], "not_allowed", "{role} {method}");
                }
            }
            let made: i64 = sqlx::query_scalar("SELECT count(*) FROM invitation")
                .fetch_one(&mut connection)
                .await
                .unwrap();
            assert_eq!(made, count, "{role}");
        }
    }
}
