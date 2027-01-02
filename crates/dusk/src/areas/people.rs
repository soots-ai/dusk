//! The people of the organization, in the settings: `GET /api/people` lists them for a person
//! with `invite_person`. A person with `manage_people` changes the role of one with
//! `POST /api/people/{id}/role`, suspends them with `POST /api/people/{id}/suspend` and restores
//! them with `POST /api/people/{id}/restore`, and resets their lost passkeys with
//! `POST /api/people/{id}/passkey-reset`. At least one administrator who is not suspended always
//! remains. See docs/sign-in.md.

mod passkey_reset;

use std::sync::Arc;

use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{Connection, PgConnection, Postgres, Transaction};
use tokio::time::timeout;
use uuid::Uuid;

use super::{Area, Server};
use crate::{
    authorization::roles,
    config,
    recent_sign_in::Window,
    refusal::{self, Guard},
    security_events::{self, Event},
    session::{self, End, Person},
    sign_in::{self, Unavailable},
    sign_out,
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

/// What it takes to see the list: the same as to open its section of the settings.
const SEE: &str = "invite_person";
/// What it takes to change a role, and to suspend or restore.
const MANAGE: &str = "manage_people";

const DEFAULT_ROLE: &str = "member";

/// The database lock that lets one change of a role or suspension at a time judge who is left.
const LOCK: i64 = 0x6475_736b_726f_6c65;

#[derive(Clone)]
struct People {
    guard: Guard,
    window: Window,
    /// Whether a mail server is set, so that the identity provider's mail reaches people.
    mail: bool,
}

fn routes(server: &Server) -> Router {
    let public_host = config::public_url_from_environment().map(|url| url.host);
    // The start has refused values that are not allowed.
    let mail = config::smtp_from_environment(public_host.as_deref().unwrap_or("localhost"))
        .unwrap_or_else(|message| crate::refuse(&message))
        .is_some();
    router(People {
        guard: Guard::shipped(Arc::clone(&server.sign_in)),
        window: Window::configured(Arc::clone(&server.sign_in)),
        mail,
    })
}

fn router(state: People) -> Router {
    Router::new()
        .route("/api/people", get(list))
        .route("/api/people/{id}/role", post(change_role))
        .route("/api/people/{id}/suspend", post(suspend))
        .route("/api/people/{id}/restore", post(restore))
        .route("/api/people/{id}/passkey-reset", post(passkey_reset::reset))
        .with_state(state)
}

/// What the page shows.
#[derive(Serialize)]
struct Listed {
    /// Whether the identity provider mails the link of a passkey reset.
    mail: bool,
    /// The roles that a person can be given.
    roles: Vec<&'static str>,
    /// The role that the dialog starts with for a person who has none.
    default_role: &'static str,
    people: Vec<Member>,
}

#[derive(Serialize)]
struct Member {
    id: Uuid,
    email: String,
    /// The name the person was invited with, if any.
    name: Option<String>,
    /// `None` without an active role.
    role: Option<String>,
    status: String,
    /// Whether the person who asks may change this role.
    may_change: bool,
    /// Whether the person who asks may suspend this person, or restore them.
    may_suspend: bool,
    /// Whether the person who asks may reset this person's passkeys, or send the link again.
    may_reset: bool,
    /// A reset of the passkeys after which the person has not enrolled yet.
    reset: Option<Reset>,
}

#[derive(Serialize)]
struct Reset {
    /// Until when the link is valid, in milliseconds since 1970. `None`: there is none.
    until: Option<i64>,
    expired: bool,
    /// What whoever runs the server does for the link. Only for who may reset, while there is
    /// no mail server.
    command: Option<String>,
}

#[derive(sqlx::FromRow)]
struct Stored {
    id: Uuid,
    email: String,
    name: Option<String>,
    role: Option<String>,
    status: String,
    /// Whether a reset of the passkeys is open.
    reset: bool,
    /// The account that the link of the reset sets up.
    reset_account: Option<String>,
    reset_until: Option<i64>,
    reset_expired: bool,
}

/// `GET /api/people`.
async fn list(State(state): State<People>, jar: CookieJar) -> Result<Response, Response> {
    let person = state.guard.sign_in.signed_in(&jar).await?;
    state.guard.require(person.id, SEE).await?;
    let manages = state.guard.capabilities(person.id).await?.contains(&MANAGE);
    let stored = timeout(sign_in::LIMIT, read(&state))
        .await
        .unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| unavailable(why.0))?;
    let mut people = Vec::new();
    for stored in stored {
        let may_reset = manages && stored.id != person.id && stored.status == "active";
        let open = stored.status == "active" && stored.reset && !enrolled(&state, &stored).await;
        let reset = open.then(|| Reset {
            until: stored.reset_until,
            expired: stored.reset_expired,
            command: (may_reset && !state.mail).then(|| passkey_reset::command(&stored.email)),
        });
        people.push(Member {
            may_change: manages && stored.id != person.id && stored.status == "active",
            may_suspend: manages && stored.id != person.id && stored.status != "removed",
            may_reset,
            reset,
            id: stored.id,
            email: stored.email,
            name: stored.name,
            role: stored.role,
            status: stored.status,
        });
    }
    let listed = Listed {
        mail: state.mail,
        roles: roles::names(),
        default_role: DEFAULT_ROLE,
        people,
    };
    Ok(sign_in::private(Json(listed)))
}

/// Whether the person has a passkey again but has not signed in yet. When the identity provider
/// cannot say, they have not.
async fn enrolled(state: &People, stored: &Stored) -> bool {
    let Some(account) = &stored.reset_account else {
        return false;
    };
    let account = state.guard.sign_in.account(account).await;
    account.is_ok_and(|account| account.is_some_and(|user| user["account_type"] != "new"))
}

async fn read(state: &People) -> Result<Vec<Stored>, Unavailable> {
    let (_turn, mut connection) = state.guard.sign_in.connect().await?;
    let stored = sqlx::query_as(
        "SELECT p.id, p.email, p.status, r.role, \
             (SELECT i.name FROM invitation i \
              WHERE lower(i.email) = lower(p.email) AND i.status = 'joined' \
                  AND i.name IS NOT NULL \
              ORDER BY i.invited_at DESC LIMIT 1) AS name, \
             x.person_id IS NOT NULL AS reset, x.account AS reset_account, \
             (EXTRACT(EPOCH FROM x.expires_at) * 1000)::int8 AS reset_until, \
             COALESCE(x.expires_at <= clock_timestamp(), false) AS reset_expired \
         FROM person p \
         LEFT JOIN role_assignment r ON r.person_id = p.id AND r.ended_at IS NULL \
         LEFT JOIN passkey_reset x ON x.person_id = p.id \
         ORDER BY lower(p.email), p.id",
    )
    .fetch_all(&mut connection)
    .await?;
    let _ = connection.close().await;
    Ok(stored)
}

/// What is sent to change a role.
#[derive(Deserialize)]
struct Typed {
    role: String,
}

/// What is asked to change about a person.
enum Change {
    /// The role, and whether the sign in is recent enough to make someone an administrator.
    Role(&'static str, Result<(), Response>),
    Suspend,
    Restore,
}

/// Why nothing was changed.
enum Refused {
    NoSuchPerson,
    /// No active administrator would be left.
    LastAdministrator,
    /// The person who asks lost the capability meanwhile.
    NotAllowed,
    /// The person who asks was suspended meanwhile.
    Suspended,
    OwnRole,
    /// Nobody suspends themselves.
    OwnAccount,
    NotActive,
    /// The change takes a recent sign in, which this is the answer to.
    NotRecent(Response),
}

/// The person who asks, when they have `manage_people` and the request is from a page of Dusk.
/// The capability is asked first, so that every refusal of it is recorded.
async fn manager(state: &People, headers: &HeaderMap, jar: &CookieJar) -> Result<Person, Response> {
    let person = state.guard.sign_in.signed_in(jar).await?;
    state.guard.require(person.id, MANAGE).await?;
    if !sign_out::from_own_page(headers, state.guard.sign_in.public_url().ok()) {
        tracing::warn!("people: refused, the request is not from a page of Dusk");
        return Err(sign_in::private(StatusCode::FORBIDDEN));
    }
    Ok(person)
}

/// `POST /api/people/{id}/role`: 204 once the person has the role, also when that was so.
async fn change_role(
    State(state): State<People>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
    body: Result<Json<Typed>, JsonRejection>,
) -> Result<Response, Response> {
    let person = manager(&state, &headers, &jar).await?;
    let Json(typed) = body.map_err(|rejection| {
        sign_in::private((rejection.status(), "The request cannot be read.\n"))
    })?;
    let role = roles::named(&typed.role)
        .ok_or_else(|| refused(StatusCode::UNPROCESSABLE_ENTITY, "role_unknown"))?;
    let id = Uuid::parse_str(&id).map_err(|_| refusal::not_found())?;
    // Only needed when the person becomes an administrator, which is known under the lock.
    let recent = match roles::administers(role) {
        true => state.window.require(&jar).await,
        false => Ok(()),
    };
    carry_out(state, person, id, Change::Role(role, recent)).await
}

/// `POST /api/people/{id}/suspend`: 204 once the person is suspended, also when that was so.
async fn suspend(
    State(state): State<People>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
) -> Result<Response, Response> {
    let person = manager(&state, &headers, &jar).await?;
    let id = Uuid::parse_str(&id).map_err(|_| refusal::not_found())?;
    carry_out(state, person, id, Change::Suspend).await
}

/// `POST /api/people/{id}/restore`: 204 once the person is active, also when that was so.
async fn restore(
    State(state): State<People>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
) -> Result<Response, Response> {
    let person = manager(&state, &headers, &jar).await?;
    let id = Uuid::parse_str(&id).map_err(|_| refusal::not_found())?;
    carry_out(state, person, id, Change::Restore).await
}

/// Makes the change that `by` asks for and answers with how it went.
async fn carry_out(
    state: People,
    by: Person,
    id: Uuid,
    what: Change,
) -> Result<Response, Response> {
    // A task of its own: the change also ends when the client no longer waits.
    let changing = tokio::spawn(async move {
        let changed = change(&state, &by, id, what).await;
        (state, by, changed)
    });
    let (state, by, changed) = changing
        .await
        .map_err(|_| unavailable("it did not finish"))?;
    match changed.map_err(|why| unavailable(why.0))? {
        Ok(()) => Ok(sign_in::private(StatusCode::NO_CONTENT)),
        Err(Refused::NoSuchPerson) => Err(refusal::not_found()),
        Err(Refused::LastAdministrator) => Err(refused(StatusCode::CONFLICT, "last_administrator")),
        Err(Refused::OwnRole) => Err(refused(StatusCode::CONFLICT, "own_role")),
        Err(Refused::OwnAccount) => Err(refused(StatusCode::CONFLICT, "own_account")),
        Err(Refused::NotActive) => Err(refused(StatusCode::CONFLICT, "person_not_active")),
        Err(Refused::Suspended) => Err(refused(
            StatusCode::FORBIDDEN,
            session::Refusal::Suspended.reason(),
        )),
        Err(Refused::NotRecent(answer)) => Err(answer),
        // Asked again, so that it is recorded and answered as every refusal is.
        Err(Refused::NotAllowed) => {
            state.guard.require(by.id, MANAGE).await?;
            Err(unavailable("the capability changed during the request"))
        }
    }
}

/// Makes the change to the person `id` and records it, both or neither. All but the commit
/// has a time limit: only the answer to that says whether the change was made.
async fn change(
    state: &People,
    by: &Person,
    id: Uuid,
    what: Change,
) -> Result<Result<(), Refused>, Unavailable> {
    let late = || Unavailable("it took too long");
    let connected = timeout(sign_in::LIMIT, state.guard.sign_in.connect()).await;
    let (_turn, mut connection) = connected.map_err(|_| late())??;
    // Dropped without a commit, it is rolled back.
    let mut transaction = connection.begin().await?;
    let writing = write(state, &mut transaction, by, id, what);
    let written = timeout(sign_in::LIMIT, writing).await;
    let written = written.map_err(|_| late())??;
    if written.is_ok() {
        transaction.commit().await?;
    }
    Ok(written)
}

/// A person as a change finds them.
struct Found {
    status: String,
    role: Option<String>,
}

impl Found {
    fn is_administrator(&self) -> bool {
        self.role.as_deref().is_some_and(roles::administers)
    }
}

/// Judges the change and writes it in `transaction`, which the caller commits.
async fn write(
    state: &People,
    transaction: &mut Transaction<'_, Postgres>,
    by: &Person,
    id: Uuid,
    what: Change,
) -> Result<Result<(), Refused>, Unavailable> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK)
        .execute(&mut **transaction)
        .await?;
    // Everything from here is read after the lock, so it sees what the change before did.
    let found: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT p.status, r.role FROM person p \
         LEFT JOIN role_assignment r ON r.person_id = p.id AND r.ended_at IS NULL \
         WHERE p.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut **transaction)
    .await?;
    let Some((status, role)) = found else {
        return Ok(Err(Refused::NoSuchPerson));
    };
    let found = Found { status, role };
    match what {
        Change::Role(role, recent) => {
            write_role(state, transaction, by, id, found, role, recent).await
        }
        Change::Suspend => write_status(state, transaction, by, id, found, true).await,
        Change::Restore => write_status(state, transaction, by, id, found, false).await,
    }
}

/// Why `by` may not change anybody now: they can have been suspended, or have lost the
/// capability, since the request began.
async fn barred(
    state: &People,
    connection: &mut PgConnection,
    by: &Person,
) -> Result<Option<Refused>, Unavailable> {
    let status: Option<String> = sqlx::query_scalar("SELECT status FROM person WHERE id = $1")
        .bind(by.id)
        .fetch_optional(&mut *connection)
        .await?;
    if status.as_deref() != Some("active") {
        return Ok(Some(Refused::Suspended));
    }
    let question = roles::question(connection, by.id, MANAGE).await?;
    let decision = state.guard.authorization.decide(question).await;
    Ok((!decision.is_allowed()).then_some(Refused::NotAllowed))
}

async fn write_role(
    state: &People,
    transaction: &mut Transaction<'_, Postgres>,
    by: &Person,
    id: Uuid,
    found: Found,
    role: &'static str,
    recent: Result<(), Response>,
) -> Result<Result<(), Refused>, Unavailable> {
    let administrator = found.is_administrator();
    if administrator
        && found.status == "active"
        && !roles::administers(role)
        && !another_administrator(transaction, id).await?
    {
        return Ok(Err(Refused::LastAdministrator));
    }
    if let Some(refused) = barred(state, transaction, by).await? {
        return Ok(Err(refused));
    }
    if id == by.id {
        return Ok(Err(Refused::OwnRole));
    }
    if found.status != "active" {
        return Ok(Err(Refused::NotActive));
    }
    let old = found.role;
    if old.as_deref() == Some(role) {
        return Ok(Ok(()));
    }
    if !administrator {
        if let Err(answer) = recent {
            return Ok(Err(Refused::NotRecent(answer)));
        }
    }
    sqlx::query(
        "UPDATE role_assignment SET ended_at = now() WHERE person_id = $1 AND ended_at IS NULL",
    )
    .bind(id)
    .execute(&mut **transaction)
    .await?;
    sqlx::query("INSERT INTO role_assignment (person_id, role) VALUES ($1, $2)")
        .bind(id)
        .bind(role)
        .execute(&mut **transaction)
        .await?;
    let event = Event {
        action: security_events::ROLE_CHANGED,
        actor: Some(by.id),
        initiator: None,
        payload: json!({ "person": id, "old": old, "new": role }),
    };
    security_events::write(transaction, event).await?;
    Ok(Ok(()))
}

/// Suspends the person, which ends their sessions, or makes them active again.
async fn write_status(
    state: &People,
    transaction: &mut Transaction<'_, Postgres>,
    by: &Person,
    id: Uuid,
    found: Found,
    suspend: bool,
) -> Result<Result<(), Refused>, Unavailable> {
    if let Some(refused) = barred(state, transaction, by).await? {
        return Ok(Err(refused));
    }
    if suspend && id == by.id {
        return Ok(Err(Refused::OwnAccount));
    }
    let (from, to, action) = match suspend {
        true => ("active", "suspended", security_events::PERSON_SUSPENDED),
        false => ("suspended", "active", security_events::PERSON_RESTORED),
    };
    if found.status == to {
        return Ok(Ok(()));
    }
    if found.status != from {
        return Ok(Err(Refused::NotActive));
    }
    if suspend && found.is_administrator() && !another_administrator(transaction, id).await? {
        return Ok(Err(Refused::LastAdministrator));
    }
    // First the person: a sign in that is making a session holds the row until it is made.
    let changed = sqlx::query("UPDATE person SET status = $2 WHERE id = $1 AND status = $3")
        .bind(id)
        .bind(to)
        .bind(from)
        .execute(&mut **transaction)
        .await?;
    if changed.rows_affected() == 0 {
        return Ok(Err(Refused::NotActive));
    }
    // Also before a restore: no session from before it comes back.
    session::end_all(transaction, id, End::PersonSuspended).await?;
    let event = Event {
        action,
        actor: Some(by.id),
        initiator: None,
        payload: json!({ "person": id }),
    };
    security_events::write(transaction, event).await?;
    Ok(Ok(()))
}

/// Whether someone other than `person` is an active administrator who has a way to sign in.
async fn another_administrator(
    connection: &mut PgConnection,
    person: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM person p \
         JOIN role_assignment r ON r.person_id = p.id AND r.ended_at IS NULL \
         WHERE p.id <> $1 AND p.status = 'active' AND r.role = ANY($2) \
             AND EXISTS (SELECT FROM person_identity i WHERE i.person_id = p.id) \
             AND NOT EXISTS (SELECT FROM passkey_reset x WHERE x.person_id = p.id))",
    )
    .bind(person)
    .bind(roles::holders(MANAGE))
    .fetch_one(connection)
    .await
}

fn refused(status: StatusCode, reason: &str) -> Response {
    sign_in::private((status, Json(json!({ "reason": reason }))))
}

fn unavailable(why: &str) -> Response {
    tracing::warn!("people: {why}");
    sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::{
        body::{to_bytes, Body},
        http::{uri::Authority, Request},
        routing::delete,
    };
    use serde_json::Value;
    use tower::ServiceExt;

    use super::*;
    use crate::{
        ready::Database,
        registry::tests::Postgres17,
        session::SignedIn,
        sign_in::{SignIn, SESSION_COOKIE},
    };

    const ISSUER: &str = "https://issuer.test";

    struct Deployment {
        postgres: Postgres17,
        app: Router,
        /// Holds the key of the identity provider.
        _identity: tempfile::TempDir,
    }

    /// The routes of the people, with an identity provider that has every account and removes
    /// it when asked, and no mail server.
    async fn deployment() -> (Deployment, PgConnection) {
        let postgres = Postgres17::start().await;
        let mut connection = postgres.connect().await;
        let port: String = sqlx::query_scalar("SHOW port")
            .fetch_one(&mut connection)
            .await
            .unwrap();
        let url = format!("postgres://postgres@127.0.0.1:{port}/postgres");

        let account = |Path(id): Path<String>| async move {
            Json(json!({ "id": id, "email": format!("{id}@example.test"), "enabled": true }))
        };
        let removed = || async { StatusCode::OK };
        let provider = Router::new()
            .route(
                "/auth/v1/.well-known/openid-configuration",
                get(|| async { Json(json!({ "issuer": ISSUER })) }),
            )
            .route("/auth/v1/users/{id}", get(account).delete(removed))
            .route("/auth/v1/sessions/{id}", delete(removed));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address: Authority = listener.local_addr().unwrap().to_string().parse().unwrap();
        tokio::spawn(async move { axum::serve(listener, provider).await });
        let identity = tempfile::tempdir().unwrap();
        std::fs::create_dir(identity.path().join("keys")).unwrap();
        std::fs::write(identity.path().join("keys/dusk"), "dusk$key").unwrap();

        let sign_in = Arc::new(SignIn::new(
            Database::from_url(&url).unwrap(),
            address,
            Some("https://dusk.example.test".to_string()),
            Some(identity.path().to_path_buf()),
        ));
        let app = router(People {
            guard: Guard::shipped(Arc::clone(&sign_in)),
            window: Window {
                sign_in,
                length: Duration::from_secs(15 * 60),
            },
            mail: false,
        });
        let deployment = Deployment {
            postgres,
            app,
            _identity: identity,
        };
        (deployment, connection)
    }

    /// A person called `name` with the role, who signs in with the account of that name.
    async fn person(connection: &mut PgConnection, name: &str, role: &str) -> Uuid {
        sqlx::query_scalar(
            "WITH new AS (INSERT INTO person (email, status) \
                 VALUES ($1 || '@example.test', 'active') RETURNING id), \
             given AS (INSERT INTO role_assignment (person_id, role) SELECT id, $2 FROM new), \
             linked AS (INSERT INTO person_identity (issuer, subject, person_id) \
                 SELECT $3, $1, id FROM new) \
             SELECT id FROM new",
        )
        .bind(name)
        .bind(role)
        .bind(ISSUER)
        .fetch_one(connection)
        .await
        .unwrap()
    }

    /// A sign in with the account `subject`: the value of the cookie, or why there is none.
    async fn sign_in_as(
        connection: &mut PgConnection,
        subject: &str,
    ) -> Result<String, session::Refusal> {
        let signed_in = SignedIn {
            access_token: String::new(),
            id_token: String::new(),
            refresh_token: None,
            renew_after: Duration::from_secs(1800),
            methods: vec!["mfa".to_string()],
            provider_session: None,
            with_passkey: true,
        };
        session::create(connection, ISSUER, subject, &signed_in)
            .await
            .unwrap()
    }

    /// Asks for a reset of `person` with the cookie, and from `site`.
    async fn reset(
        deployment: &Deployment,
        cookie: Option<&str>,
        person: Uuid,
        site: &str,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method("POST")
            .uri(format!("/api/people/{person}/passkey-reset"))
            .header("sec-fetch-site", site);
        if let Some(cookie) = cookie {
            request = request.header("cookie", format!("{SESSION_COOKIE}={cookie}"));
        }
        let request = request.body(Body::empty()).unwrap();
        let answer = deployment.app.clone().oneshot(request).await.unwrap();
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 65536).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }

    /// The open sessions of `person`, the open resets and the events of a reset.
    async fn state_of(connection: &mut PgConnection, person: Uuid) -> (i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM session WHERE person_id = $1 AND ended_at IS NULL), \
             (SELECT count(*) FROM passkey_reset), \
             (SELECT count(*) FROM security_event \
                  WHERE action IN ('passkeys.reset', 'invitation.resent'))",
        )
        .bind(person)
        .fetch_one(connection)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn an_old_sign_in_resets_nobody_and_sends_no_link_again() {
        let (deployment, mut connection) = deployment().await;
        person(&mut connection, "ann", "administrator").await;
        let member = person(&mut connection, "bo", "member").await;
        let waiting = person(&mut connection, "cas", "member").await;
        let ann = sign_in_as(&mut connection, "ann").await.unwrap();
        sign_in_as(&mut connection, "bo").await.unwrap();
        sqlx::query(
            "INSERT INTO passkey_reset (person_id, account, expires_at) \
             VALUES ($1, 'new', now() - interval '1 minute')",
        )
        .bind(waiting)
        .execute(&mut connection)
        .await
        .unwrap();
        sqlx::query("UPDATE session SET passkey_at = now() - interval '16 minutes'")
            .execute(&mut connection)
            .await
            .unwrap();

        for person in [member, waiting] {
            let (status, body) = reset(&deployment, Some(&ann), person, "same-origin").await;
            assert_eq!(status, StatusCode::FORBIDDEN);
            assert_eq!(body, json!({ "reason": "sign_in_not_recent" }));
        }
        assert_eq!(state_of(&mut connection, member).await, (1, 1, 0));
        let expired: bool =
            sqlx::query_scalar("SELECT expires_at < now() AND account = 'new' FROM passkey_reset")
                .fetch_one(&mut connection)
                .await
                .unwrap();
        assert!(expired, "the reset is as it was");
        drop(deployment.postgres);
    }

    #[tokio::test]
    async fn a_reset_is_refused_to_who_may_not_and_for_who_cannot_be_reset() {
        let (deployment, mut connection) = deployment().await;
        let admin = person(&mut connection, "ann", "administrator").await;
        let member = person(&mut connection, "bo", "member").await;
        let suspended = person(&mut connection, "sus", "member").await;
        let removed = person(&mut connection, "rem", "member").await;
        for (id, status) in [(suspended, "suspended"), (removed, "removed")] {
            sqlx::query("UPDATE person SET status = $2 WHERE id = $1")
                .bind(id)
                .bind(status)
                .execute(&mut connection)
                .await
                .unwrap();
        }
        sign_in_as(&mut connection, "bo").await.unwrap();

        for role in ["owner", "member", "viewer"] {
            person(&mut connection, role, role).await;
            let cookie = sign_in_as(&mut connection, role).await.unwrap();
            let (status, body) = reset(&deployment, Some(&cookie), member, "same-origin").await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{role}");
            assert_eq!(body["reason"], "not_allowed", "{role}");
            assert_eq!(body["who"], json!(["administrator"]), "{role}");
        }
        let (status, body) = reset(&deployment, None, member, "same-origin").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body, json!({ "reason": "none" }));

        let ann = sign_in_as(&mut connection, "ann").await.unwrap();
        for (person, expected) in [
            (admin, StatusCode::CONFLICT),
            (suspended, StatusCode::CONFLICT),
            (removed, StatusCode::CONFLICT),
            (Uuid::from_u128(1), StatusCode::NOT_FOUND),
        ] {
            let (status, _) = reset(&deployment, Some(&ann), person, "same-origin").await;
            assert_eq!(status, expected);
        }
        let (status, _) = reset(&deployment, Some(&ann), member, "cross-site").await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(state_of(&mut connection, member).await, (1, 0, 0));
        assert_eq!(state_of(&mut connection, admin).await.0, 1);

        // The same request is taken for a member, by an administrator.
        let (status, body) = reset(&deployment, Some(&ann), member, "same-origin").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body, json!({ "command": "dusk recover bo@example.test" }));
        assert_eq!(state_of(&mut connection, member).await, (0, 1, 1));
        // The old account signs nobody in any more, and the one of the new link does.
        let old = sign_in_as(&mut connection, "bo").await;
        assert_eq!(old, Err(session::Refusal::Revoked));
        sqlx::query("UPDATE person_identity SET subject = 'bonew' WHERE subject = 'bo'")
            .execute(&mut connection)
            .await
            .unwrap();
        sqlx::query("UPDATE passkey_reset SET account = 'bonew'")
            .execute(&mut connection)
            .await
            .unwrap();
        sign_in_as(&mut connection, "bonew").await.unwrap();
        assert_eq!(state_of(&mut connection, member).await, (1, 0, 1));
        drop(deployment.postgres);
    }
}
