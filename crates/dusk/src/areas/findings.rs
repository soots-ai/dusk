//! The findings: what a check found short, under `/api/findings`. A finding is followed up with at
//! most one task, and is closed once that task is done. See docs/findings.md.

use std::{collections::HashMap, future::Future, sync::Arc};

use axum::{
    extract::{
        rejection::{JsonRejection, QueryRejection},
        Path, Query, State,
    },
    http::StatusCode,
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

use super::{
    checks::{self, Effect, Place, Presence, Verdict, CHECK},
    safeguards::{visible, Named, SAFEGUARD},
    tasks::{self, TASK},
    Area, Server,
};
use crate::{
    refusal::{self, Guard},
    registry::{self, RecordRef, RecordType, Registration, WORKSPACE},
    sign_in::{self, Unavailable},
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

const FINDING: RecordType = RecordType {
    name: "finding",
    table: "finding",
};

/// How many findings one answer of the list holds at most.
const PAGE: usize = 50;

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
enum Severity {
    High,
    Medium,
    Low,
}

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Open,
    Closed,
}

/// The task of a finding, as one person may be told.
#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum FollowUp {
    Shown {
        id: Uuid,
        title: String,
        status: String,
        /// The email address. None while nobody has taken it.
        owner: Option<String>,
    },
    /// A task that the person may not view: nothing about it is told.
    Hidden,
}

/// What a task follows up, as one person may be told.
#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum About {
    Finding {
        id: Uuid,
        safeguard: String,
        result: Verdict,
    },
    /// A finding that the person may not view.
    Hidden,
}

/// A stored finding with its check and its task. The days are in UTC.
#[derive(sqlx::FromRow)]
struct Stored {
    id: Uuid,
    check_id: Uuid,
    safeguard_id: Uuid,
    place_id: Option<Uuid>,
    in_place: Presence,
    works: Effect,
    severity: Severity,
    closed: bool,
    task_id: Option<Uuid>,
    task_title: Option<String>,
    task_status: Option<String>,
    task_owner: Option<String>,
    created_by: String,
    created_on: String,
    changed_by: String,
    changed_on: String,
}

impl Stored {
    /// What the check says, which never changes: not in place or weak.
    fn result(&self) -> Verdict {
        Verdict::of(Some((self.in_place, self.works)))
    }

    fn status(&self) -> Status {
        if self.closed {
            Status::Closed
        } else {
            Status::Open
        }
    }

    /// The task, when there is one. `visible` is whether the person may view it.
    fn task(&self, visible: bool) -> Option<FollowUp> {
        let id = self.task_id?;
        Some(if visible {
            FollowUp::Shown {
                id,
                title: self.task_title.clone().unwrap_or_default(),
                status: self.task_status.clone().unwrap_or_default(),
                owner: self.task_owner.clone(),
            }
        } else {
            FollowUp::Hidden
        })
    }
}

/// Every finding, oldest first, or the one with the id `$1`. A person is named by email address.
const STORED: &str = "SELECT f.id, f.check_id, c.safeguard_id, c.place_id, c.in_place, c.works, \
            f.severity, f.closed_at IS NOT NULL AS closed, f.task_id, \
            task.title AS task_title, task.status AS task_status, owner.email AS task_owner, \
            creator.email AS created_by, \
            to_char(f.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS created_on, \
            changer.email AS changed_by, \
            to_char(f.changed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS changed_on \
     FROM finding f \
     JOIN safeguard_check c ON c.id = f.check_id \
     JOIN person creator ON creator.id = f.created_by \
     JOIN person changer ON changer.id = f.changed_by \
     LEFT JOIN task ON task.id = f.task_id \
     LEFT JOIN person owner ON owner.id = task.owner_id \
     WHERE $1::uuid IS NULL OR f.id = $1 \
     ORDER BY f.created_at, f.id";

/// What a request for the list asks.
#[derive(Deserialize)]
struct Wanted {
    /// A part of the safeguard's title, whatever the letter case. No sign in it means anything
    /// else.
    #[serde(default)]
    search: String,
    state: Option<Status>,
    severity: Option<Severity>,
    /// The number of findings before the part that is asked for.
    #[serde(default)]
    from: usize,
}

/// A finding as the list shows it.
#[derive(Serialize)]
struct Row {
    id: Uuid,
    result: Verdict,
    safeguard: Named,
    place: Place,
    severity: Severity,
    task: Option<FollowUp>,
    state: Status,
}

/// A part of the list, and how many findings there are. Only findings that the person may view are
/// in it and are counted.
#[derive(Serialize)]
struct Listed {
    items: Vec<Row>,
    /// How many findings match the search and the filters.
    matched: usize,
    /// How many findings there are.
    total: usize,
}

/// One finding as it is opened.
#[derive(Serialize)]
struct Finding {
    id: Uuid,
    result: Verdict,
    severity: Severity,
    state: Status,
    safeguard: Named,
    place: Place,
    /// The check that found it.
    check: Uuid,
    task: Option<FollowUp>,
    created_by: String,
    created_on: String,
    changed_by: String,
    changed_on: String,
}

/// Closing says nothing. The body is there so that only a request of the application's own kind
/// is accepted: a form of another site cannot send JSON.
#[derive(Deserialize)]
struct Closing {}

/// Why a finding was not changed.
enum Unchanged {
    /// There is no such finding that the person may view.
    Gone,
    OwnerUnknown,
    TaskExists,
    TaskNotDone,
}

impl Unchanged {
    fn answer(self) -> Response {
        let reason = match self {
            Self::Gone => return refusal::not_found(),
            Self::OwnerUnknown => return tasks::owner_unknown(),
            Self::TaskExists => "task_exists",
            Self::TaskNotDone => "task_not_done",
        };
        let body = Json(json!({ "reason": reason }));
        sign_in::private((StatusCode::CONFLICT, body))
    }
}

fn routes(server: &Server) -> Router {
    Router::new()
        .route("/api/findings", get(list))
        .route("/api/findings/{id}", get(open))
        .route("/api/findings/{id}/task", post(create_task))
        .route("/api/findings/{id}/close", post(close))
        .with_state(Guard::shipped(Arc::clone(&server.sign_in)))
}

/// Makes the finding of a check, and registers it, when `result` calls for one: in the
/// transaction that saves the result.
pub(super) async fn raise(
    transaction: &mut Transaction<'_, Postgres>,
    check: Uuid,
    result: Verdict,
    person: Uuid,
) -> Result<(), Unavailable> {
    let severity = match result {
        Verdict::Missing => Severity::High,
        Verdict::Weak => Severity::Medium,
        Verdict::Effective
        | Verdict::Unproven
        | Verdict::Unknown
        | Verdict::Inapplicable
        | Verdict::Unchecked => return Ok(()),
    };
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finding (id, check_id, severity, created_by, changed_by) \
         VALUES ($1, $2, $3, $4, $4)",
    )
    .bind(id)
    .bind(check)
    .bind(severity)
    .bind(person)
    .execute(&mut **transaction)
    .await?;
    let registration = Registration {
        record: RecordRef::new(FINDING.name, id),
        workspace: WORKSPACE,
        parent: None,
        owner: person,
        attributes: Default::default(),
    };
    registry::register(transaction, &registration)
        .await
        .map_err(|_| Unavailable("the finding could not be registered"))
}

/// The finding of a check, when it has one that `person` may view.
pub(super) async fn of_check(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
    check: Uuid,
) -> Result<Option<Uuid>, Unavailable> {
    let id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM finding WHERE check_id = $1")
        .bind(check)
        .fetch_optional(&mut *connection)
        .await?;
    let Some(id) = id else {
        return Ok(None);
    };
    let found = detail(guard, connection, person, id).await?;
    Ok(found.map(|finding| finding.id))
}

/// What the task with this id follows up, when something does.
pub(super) async fn about(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
    task: Uuid,
) -> Result<Option<About>, Unavailable> {
    let id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM finding WHERE task_id = $1")
        .bind(task)
        .fetch_optional(&mut *connection)
        .await?;
    let Some(id) = id else {
        return Ok(None);
    };
    let found = detail(guard, connection, person, id).await?;
    Ok(Some(found.map_or(About::Hidden, |finding| {
        About::Finding {
            id: finding.id,
            safeguard: finding.safeguard.title,
            result: finding.result,
        }
    })))
}

/// The finding as `person` sees it, or nothing when the person may not view it, its check or its
/// safeguard, or there is no such finding.
async fn detail(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
    id: Uuid,
) -> Result<Option<Finding>, Unavailable> {
    let stored: Option<Stored> = sqlx::query_as(STORED)
        .bind(Some(id))
        .fetch_optional(&mut *connection)
        .await?;
    let Some(stored) = stored else {
        return Ok(None);
    };
    if !checks::known(guard, connection, person, &FINDING, id).await?
        || !checks::known(guard, connection, person, &CHECK, stored.check_id).await?
    {
        return Ok(None);
    }
    let safeguard = registry::resolve(
        connection,
        &guard.authorization,
        person,
        &SAFEGUARD,
        stored.safeguard_id,
    )
    .await
    .map_err(|_| Unavailable("the safeguard could not be read"))?;
    let Some(safeguard) = safeguard else {
        return Ok(None);
    };
    let place = match stored.place_id {
        None => Place::Organisation,
        Some(place) => checks::places(guard, connection, person)
            .await?
            .into_iter()
            .find(|named| named.id == place)
            .map_or(Place::Hidden, |named| Place::Record(named.title)),
    };
    let task = match stored.task_id {
        None => None,
        Some(task) => stored.task(checks::known(guard, connection, person, &TASK, task).await?),
    };
    Ok(Some(Finding {
        id,
        result: stored.result(),
        severity: stored.severity,
        state: stored.status(),
        safeguard: Named::from(safeguard),
        place,
        check: stored.check_id,
        task,
        created_by: stored.created_by,
        created_on: stored.created_on,
        changed_by: stored.changed_by,
        changed_on: stored.changed_on,
    }))
}

/// `GET /api/findings`: the findings that the person may view, oldest first, searched and
/// filtered as the query asks, at most [`PAGE`] of them from `from` on.
async fn list(
    State(guard): State<Guard>,
    jar: CookieJar,
    wanted: Result<Query<Wanted>, QueryRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "view").await?;
    let Ok(Query(wanted)) = wanted else {
        let why = "Not a view of the list.\n";
        return Err(sign_in::private((StatusCode::BAD_REQUEST, why)));
    };
    let listed = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let listed = listed(&guard, &mut connection, person.id, &wanted).await?;
        let _ = connection.close().await;
        Ok(listed)
    })
    .await?;
    Ok(sign_in::private(Json(listed)))
}

async fn listed(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
    wanted: &Wanted,
) -> Result<Listed, Unavailable> {
    let mut seen = HashMap::new();
    for record_type in [&FINDING, &CHECK, &SAFEGUARD, &TASK] {
        let links = visible(guard, connection, person, record_type).await?;
        let titles: HashMap<Uuid, String> = links
            .into_iter()
            .map(|link| (link.id, link.title))
            .collect();
        seen.insert(record_type.name, titles);
    }
    let may = |record_type: &RecordType, id: Uuid| {
        seen.get(record_type.name)
            .is_some_and(|titles| titles.contains_key(&id))
    };
    let title = |stored: &Stored| {
        seen.get(SAFEGUARD.name)
            .and_then(|titles| titles.get(&stored.safeguard_id))
            .cloned()
            .unwrap_or_default()
    };
    let places: HashMap<Uuid, String> = checks::places(guard, connection, person)
        .await?
        .into_iter()
        .map(|place| (place.id, place.title))
        .collect();
    let mut findings: Vec<Stored> = sqlx::query_as(STORED)
        .bind(None::<Uuid>)
        .fetch_all(connection)
        .await?;
    findings.retain(|stored| {
        may(&FINDING, stored.id)
            && may(&CHECK, stored.check_id)
            && may(&SAFEGUARD, stored.safeguard_id)
    });
    let total = findings.len();
    let search = wanted.search.to_lowercase();
    findings.retain(|stored| {
        title(stored).to_lowercase().contains(&search)
            && wanted.state.is_none_or(|state| stored.status() == state)
            && wanted
                .severity
                .is_none_or(|severity| stored.severity == severity)
    });
    let matched = findings.len();
    let items = findings
        .iter()
        .skip(wanted.from)
        .take(PAGE)
        .map(|stored| Row {
            id: stored.id,
            result: stored.result(),
            safeguard: Named {
                id: stored.safeguard_id,
                title: title(stored),
            },
            place: match stored.place_id {
                None => Place::Organisation,
                Some(id) => places
                    .get(&id)
                    .map_or(Place::Hidden, |name| Place::Record(name.clone())),
            },
            severity: stored.severity,
            task: stored.task(stored.task_id.is_some_and(|task| may(&TASK, task))),
            state: stored.status(),
        })
        .collect();
    Ok(Listed {
        items,
        matched,
        total,
    })
}

/// `GET /api/findings/{id}`: one finding.
async fn open(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id: Uuid = id.parse().map_err(|_| refusal::not_found())?;
    guard
        .require_on_record(person.id, &FINDING, id, "view")
        .await?;
    let finding = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let finding = detail(&guard, &mut connection, person.id, id).await?;
        let _ = connection.close().await;
        Ok(finding)
    })
    .await?;
    match finding {
        Some(finding) => Ok(sign_in::private(Json(finding))),
        None => Err(refusal::not_found()),
    }
}

/// `POST /api/findings/{id}/task`: makes the task that follows the finding up. It takes what a new
/// task takes, and a finding gets one task only.
async fn create_task(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
    body: Result<Json<tasks::New>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id: Uuid = id.parse().map_err(|_| refusal::not_found())?;
    guard
        .require_on_record(person.id, &FINDING, id, "edit_records")
        .await?;
    let task = tasks::accept(tasks::read(body)?)?;
    let made = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        if detail(&guard, &mut connection, person.id, id)
            .await?
            .is_none()
        {
            return Ok(Err(Unchanged::Gone));
        }
        if !tasks::owner_can_work(&mut connection, &task).await? {
            return Ok(Err(Unchanged::OwnerUnknown));
        }
        let mut transaction = connection.begin().await?;
        // Of two at once, the second waits here and then finds the task of the first.
        let before: Option<Uuid> =
            sqlx::query_scalar("SELECT task_id FROM finding WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_one(&mut *transaction)
                .await?;
        if before.is_some() {
            return Ok(Err(Unchanged::TaskExists));
        }
        let task_id = Uuid::now_v7();
        tasks::insert(&mut transaction, task_id, &task, person.id).await?;
        sqlx::query(
            "UPDATE finding SET task_id = $2, changed_by = $3, changed_at = now() WHERE id = $1",
        )
        .bind(id)
        .bind(task_id)
        .bind(person.id)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        let finding = detail(&guard, &mut connection, person.id, id).await?;
        let _ = connection.close().await;
        Ok(finding.ok_or(Unchanged::Gone))
    })
    .await?;
    match made {
        Ok(finding) => Ok(sign_in::private((StatusCode::CREATED, Json(finding)))),
        Err(why) => Err(why.answer()),
    }
}

/// `POST /api/findings/{id}/close`: closes the finding, once its task is done. One that is closed
/// stays as it is.
async fn close(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
    body: Result<Json<Closing>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id: Uuid = id.parse().map_err(|_| refusal::not_found())?;
    guard
        .require_on_record(person.id, &FINDING, id, "edit_records")
        .await?;
    let Json(Closing {}) = body.map_err(|rejection| {
        sign_in::private((rejection.status(), "Not a request about a finding.\n"))
    })?;
    let closed = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        if detail(&guard, &mut connection, person.id, id)
            .await?
            .is_none()
        {
            return Ok(Err(Unchanged::Gone));
        }
        let mut transaction = connection.begin().await?;
        let (task, closed): (Option<Uuid>, bool) = sqlx::query_as(
            "SELECT task_id, closed_at IS NOT NULL FROM finding WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *transaction)
        .await?;
        if !closed {
            let Some(task) = task else {
                return Ok(Err(Unchanged::TaskNotDone));
            };
            // The lock holds off a change of the status until the finding is closed.
            let status: String =
                sqlx::query_scalar("SELECT status FROM task WHERE id = $1 FOR SHARE")
                    .bind(task)
                    .fetch_one(&mut *transaction)
                    .await?;
            if status != "done" {
                return Ok(Err(Unchanged::TaskNotDone));
            }
            sqlx::query(
                "UPDATE finding SET closed_by = $2, closed_at = now(), changed_by = $2, \
                     changed_at = now() \
                 WHERE id = $1",
            )
            .bind(id)
            .bind(person.id)
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        let finding = detail(&guard, &mut connection, person.id, id).await?;
        let _ = connection.close().await;
        Ok(finding.ok_or(Unchanged::Gone))
    })
    .await?;
    match closed {
        Ok(finding) => Ok(sign_in::private(Json(finding))),
        Err(why) => Err(why.answer()),
    }
}

/// What `work` gives, or 503 when the database does not give it in time.
async fn within<T>(work: impl Future<Output = Result<T, Unavailable>>) -> Result<T, Response> {
    let done = timeout(sign_in::LIMIT, work).await;
    done.unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| {
            tracing::warn!("the findings could not be used: {why}");
            sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
        })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::{
        body::{to_bytes, Body},
        http::{uri::Authority, Request},
    };
    use serde_json::Value;
    use tower::ServiceExt;

    use super::{
        super::{checks, safeguards, tasks},
        *,
    };
    use crate::{
        ready::Database,
        registry::tests::Postgres17,
        session::{self, SignedIn},
        sign_in::SignIn,
    };

    const ISSUER: &str = "https://issuer.test";

    /// The server's routes on a PostgreSQL of its own, with people who are signed in.
    struct Bench {
        postgres: Postgres17,
        connection: PgConnection,
        app: Router,
        /// The cookies of a member, another member, an administrator and a viewer.
        mia: String,
        max: String,
        adam: String,
        vera: String,
        _identity: tempfile::TempDir,
    }

    impl Bench {
        async fn start() -> Self {
            let postgres = Postgres17::start().await;
            let mut connection = postgres.connect().await;
            let port: String = sqlx::query_scalar("SHOW port")
                .fetch_one(&mut connection)
                .await
                .unwrap();
            let url = format!("postgres://postgres@127.0.0.1:{port}/postgres");

            // The identity provider: it has each signed in account.
            let account = |Path(id): Path<String>| async move {
                let email = format!("{id}@example.test");
                Json(json!({ "id": id, "email": email, "enabled": true }))
            };
            let provider = Router::new().route("/auth/v1/users/{id}", get(account));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address: Authority = listener.local_addr().unwrap().to_string().parse().unwrap();
            tokio::spawn(async move { axum::serve(listener, provider).await });
            let identity = tempfile::tempdir().unwrap();
            std::fs::create_dir(identity.path().join("keys")).unwrap();
            std::fs::write(identity.path().join("keys/dusk"), "dusk$key").unwrap();

            let database = Database::from_url(&url).unwrap();
            let sign_in = Arc::new(SignIn::new(
                database.clone(),
                address.clone(),
                Some("https://dusk.example.test".to_string()),
                Some(identity.path().to_path_buf()),
            ));
            let server = Server {
                database,
                identity_provider: address,
                sign_in,
            };
            let app = routes(&server)
                .merge((checks::AREA.routes)(&server))
                .merge((safeguards::AREA.routes)(&server))
                .merge((tasks::AREA.routes)(&server));

            let mut cookies = Vec::new();
            for (name, role) in [
                ("mia", "member"),
                ("max", "member"),
                ("adam", "administrator"),
                ("vera", "viewer"),
            ] {
                sqlx::query(
                    "WITH new AS (INSERT INTO person (email, status) \
                         VALUES ($1 || '@example.test', 'active') RETURNING id), \
                     given AS (INSERT INTO role_assignment (person_id, role) \
                         SELECT id, $2 FROM new) \
                     INSERT INTO person_identity (issuer, subject, person_id) \
                     SELECT $3, $1, id FROM new",
                )
                .bind(name)
                .bind(role)
                .bind(ISSUER)
                .execute(&mut connection)
                .await
                .unwrap();
                let signed_in = SignedIn {
                    access_token: String::new(),
                    id_token: String::new(),
                    refresh_token: None,
                    renew_after: Duration::from_secs(1800),
                    methods: vec!["mfa".to_string()],
                    provider_session: None,
                    with_passkey: true,
                };
                let session = session::create(&mut connection, ISSUER, name, &signed_in)
                    .await
                    .unwrap()
                    .expect("a session");
                cookies.push(format!("{}={session}", sign_in::SESSION_COOKIE));
            }
            let [mia, max, adam, vera] = <[String; 4]>::try_from(cookies).unwrap();
            Self {
                postgres,
                connection,
                app,
                mia,
                max,
                adam,
                vera,
                _identity: identity,
            }
        }

        /// The status and the body of the answer. An empty `cookie` is a request without one.
        async fn send(
            &self,
            cookie: &str,
            method: &str,
            uri: &str,
            body: Value,
        ) -> (StatusCode, String) {
            let mut request = Request::builder()
                .method(method)
                .uri(uri)
                .header("sec-fetch-site", "same-origin")
                .header("content-type", "application/json");
            if !cookie.is_empty() {
                request = request.header("cookie", cookie);
            }
            let request = request.body(Body::from(body.to_string())).unwrap();
            let answer = self.app.clone().oneshot(request).await.unwrap();
            let status = answer.status();
            let body = to_bytes(answer.into_body(), 1 << 20).await.unwrap();
            (status, String::from_utf8_lossy(&body).into_owned())
        }

        /// The answer to a request that has to work.
        async fn done(&self, cookie: &str, method: &str, uri: &str, body: Value) -> Value {
            let (status, body) = self.send(cookie, method, uri, body).await;
            assert!(status.is_success(), "{method} {uri}: {status} {body}");
            serde_json::from_str(&body).unwrap()
        }

        /// A safeguard that is checked and found not in place: the address of its finding.
        async fn finding(&self) -> String {
            let new = json!({ "title": "Laptops are encrypted", "area": "preventive" });
            let safeguard = self.done(&self.mia, "POST", "/api/safeguards", new).await;
            let applied = json!({ "safeguard": safeguard["id"] });
            let check = self.done(&self.mia, "POST", "/api/checks", applied).await;
            let uri = format!("/api/checks/{}/result", check["id"].as_str().unwrap());
            let found = json!({ "in_place": "missing", "works": "unknown" });
            let check = self.done(&self.mia, "PUT", &uri, found).await;
            format!("/api/findings/{}", check["finding"].as_str().unwrap())
        }

        /// Makes the task of the finding and returns the address of the task.
        async fn follow_up(&self, finding: &str) -> String {
            let uri = format!("{finding}/task");
            let made = self.done(&self.mia, "POST", &uri, task("First")).await;
            format!(
                "/api/tasks/{}",
                made["task"]["shown"]["id"].as_str().unwrap()
            )
        }

        async fn set_status(&self, task: &str, status: &str) {
            let change = json!({ "status": status, "blocker": "Waiting" });
            let uri = format!("{task}/status");
            self.done(&self.adam, "PUT", &uri, change).await;
        }

        async fn count(&mut self, statement: &'static str) -> i64 {
            sqlx::query_scalar(statement)
                .fetch_one(&mut self.connection)
                .await
                .unwrap()
        }

        async fn tasks(&mut self) -> i64 {
            self.count("SELECT count(*) FROM task").await
        }

        async fn state(&self, finding: &str) -> Value {
            self.done(&self.mia, "GET", finding, json!({})).await["state"].clone()
        }
    }

    fn task(title: &str) -> Value {
        json!({ "title": title, "kind": "investigate" })
    }

    #[tokio::test]
    async fn a_finding_gets_one_task() {
        let mut bench = Bench::start().await;
        let finding = bench.finding().await;
        bench.follow_up(&finding).await;

        let uri = format!("{finding}/task");
        let (status, body) = bench.send(&bench.max, "POST", &uri, task("Second")).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body, r#"{"reason":"task_exists"}"#);
        assert_eq!(bench.tasks().await, 1);
        let registered = "SELECT count(*) FROM resource_registry WHERE record_type = 'task'";
        assert_eq!(bench.count(registered).await, 1);
        let shown = bench.done(&bench.adam, "GET", &finding, json!({})).await;
        assert_eq!(shown["task"]["shown"]["title"], "First");
    }

    #[tokio::test]
    async fn of_two_requests_at_once_one_makes_the_task() {
        let mut bench = Bench::start().await;
        for made in 1..=5 {
            let uri = format!("{}/task", bench.finding().await);
            let (first, second) = tokio::join!(
                bench.send(&bench.mia, "POST", &uri, task("First")),
                bench.send(&bench.max, "POST", &uri, task("Second")),
            );
            let mut statuses = [first.0, second.0];
            statuses.sort();
            assert_eq!(statuses, [StatusCode::CREATED, StatusCode::CONFLICT]);
            assert_eq!(bench.tasks().await, made);
        }
    }

    #[tokio::test]
    async fn a_task_for_a_finding_needs_a_title() {
        let mut bench = Bench::start().await;
        let finding = bench.finding().await;
        let uri = format!("{finding}/task");
        let (status, body) = bench.send(&bench.mia, "POST", &uri, task("   ")).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body, r#"{"reason":"title_required"}"#);
        assert_eq!(bench.tasks().await, 0);
        let shown = bench.done(&bench.mia, "GET", &finding, json!({})).await;
        assert_eq!(shown["task"], Value::Null);
    }

    #[tokio::test]
    async fn a_finding_is_closed_only_when_its_task_is_done() {
        let bench = Bench::start().await;
        let finding = bench.finding().await;
        let uri = format!("{finding}/close");
        let refused = (
            StatusCode::CONFLICT,
            r#"{"reason":"task_not_done"}"#.to_string(),
        );
        // Without a task.
        assert_eq!(
            bench.send(&bench.mia, "POST", &uri, json!({})).await,
            refused
        );
        let task = bench.follow_up(&finding).await;
        for status in ["open", "blocked", "cancelled", "done", "open"] {
            bench.set_status(&task, status).await;
            if status != "done" {
                let answer = bench.send(&bench.mia, "POST", &uri, json!({})).await;
                assert_eq!(answer, refused, "{status}");
                assert_eq!(bench.state(&finding).await, "open", "{status}");
            }
        }
        bench.set_status(&task, "done").await;
        let closed = bench.done(&bench.mia, "POST", &uri, json!({})).await;
        assert_eq!(closed["state"], "closed");
        bench.set_status(&task, "open").await;
        assert_eq!(bench.state(&finding).await, "closed");
    }

    #[tokio::test]
    async fn a_viewer_neither_creates_a_task_nor_closes_a_finding() {
        let mut bench = Bench::start().await;
        let without = bench.finding().await;
        let uri = format!("{without}/task");
        let (status, _) = bench.send(&bench.vera, "POST", &uri, task("Mine")).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(bench.tasks().await, 0);

        let with = bench.finding().await;
        let done = bench.follow_up(&with).await;
        bench.set_status(&done, "done").await;
        let uri = format!("{with}/close");
        let (status, _) = bench.send(&bench.vera, "POST", &uri, json!({})).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(bench.state(&with).await, "open");
    }

    #[tokio::test]
    async fn without_a_session_nothing_is_read_created_or_closed() {
        let mut bench = Bench::start().await;
        let finding = bench.finding().await;
        let done = bench.follow_up(&finding).await;
        bench.set_status(&done, "done").await;
        let other = bench.finding().await;
        for (method, uri, body) in [
            ("GET", "/api/findings".to_string(), json!({})),
            ("GET", finding.clone(), json!({})),
            ("POST", format!("{other}/task"), task("Mine")),
            ("POST", format!("{finding}/close"), json!({})),
        ] {
            let (status, body) = bench.send("", method, &uri, body).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
            assert!(!body.contains("Laptops"), "{method} {uri}: {body}");
        }
        assert_eq!(bench.tasks().await, 1);
        assert_eq!(bench.state(&finding).await, "open");
    }

    #[tokio::test]
    async fn a_hidden_finding_is_answered_as_one_that_does_not_exist() {
        let mut bench = Bench::start().await;
        let finding = bench.finding().await;
        let done = bench.follow_up(&finding).await;
        let other = bench.finding().await;
        let mut connection = bench.postgres.connect().await;
        // The safeguard of the first, and the second finding itself.
        let hidden = other.rsplit('/').next().unwrap().parse::<Uuid>().unwrap();
        let first = finding.rsplit('/').next().unwrap().parse::<Uuid>().unwrap();
        sqlx::query(
            "UPDATE resource_registry SET parent_type = 'missing', parent_id = $1 \
             WHERE record_id = $2 OR record_id = \
                 (SELECT c.safeguard_id FROM finding f \
                  JOIN safeguard_check c ON c.id = f.check_id WHERE f.id = $3)",
        )
        .bind(Uuid::now_v7())
        .bind(hidden)
        .bind(first)
        .execute(&mut connection)
        .await
        .unwrap();

        let nowhere = format!("/api/findings/{}", Uuid::now_v7());
        let missing = bench.send(&bench.mia, "GET", &nowhere, json!({})).await;
        assert_eq!(missing.0, StatusCode::NOT_FOUND);
        for hidden in [&finding, &other] {
            for (method, uri, body) in [
                ("GET", hidden.clone(), json!({})),
                ("POST", format!("{hidden}/task"), task("Mine")),
                ("POST", format!("{hidden}/close"), json!({})),
            ] {
                let answer = bench.send(&bench.mia, method, &uri, body).await;
                assert_eq!(answer, missing, "{method} {uri}");
            }
        }
        let list = bench
            .done(&bench.mia, "GET", "/api/findings", json!({}))
            .await;
        assert_eq!(list, json!({ "items": [], "matched": 0, "total": 0 }));
        let task = bench.done(&bench.mia, "GET", &done, json!({})).await;
        assert_eq!(task["about"], "hidden");
        assert_eq!(bench.tasks().await, 1);
    }
}
