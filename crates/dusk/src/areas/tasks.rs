//! Tasks: who does what by when, with notes, under `/api/tasks`. See docs/tasks.md.

use std::{collections::HashSet, future::Future, sync::Arc};

use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::StatusCode,
    response::Response,
    routing::{get, post, put},
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{AssertSqlSafe, Connection, PgConnection, Postgres, Transaction};
use time::{macros::format_description, Date};
use tokio::time::timeout;
use uuid::Uuid;

use super::{
    findings::{self, About},
    Area, Server,
};
use crate::{
    authorization::roles,
    refusal::{self, Guard},
    registry::{self, RecordRef, RecordType, Registration, WORKSPACE},
    session::Person,
    sign_in::{self, Unavailable},
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

pub(super) const TASK: RecordType = RecordType {
    name: "task",
    table: "task",
};
/// The owner in the registry of a task that nobody has taken: no person has this id, so no
/// person gets the rights of its owner.
const NOBODY: Uuid = Uuid::nil();
/// The most characters a title, a blocker and a note can have.
const TITLE_LIMIT: usize = 200;
const BLOCKER_LIMIT: usize = 500;
const NOTE_LIMIT: usize = 10_000;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Investigate,
    Fix,
    Review,
    Exercise,
    EvidenceRequest,
    Procedure,
    Improvement,
}

impl Kind {
    fn stored(self) -> &'static str {
        match self {
            Self::Investigate => "investigate",
            Self::Fix => "fix",
            Self::Review => "review",
            Self::Exercise => "exercise",
            Self::EvidenceRequest => "evidence_request",
            Self::Procedure => "procedure",
            Self::Improvement => "improvement",
        }
    }
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Status {
    Open,
    Blocked,
    Done,
    Cancelled,
}

impl Status {
    fn stored(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Blocked => "blocked",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
        }
    }
}

/// A new task.
#[derive(Deserialize)]
pub(super) struct New {
    title: String,
    kind: Kind,
    /// Without one the task is unassigned.
    #[serde(default)]
    owner: Option<Uuid>,
    /// As `YYYY-MM-DD`.
    #[serde(default)]
    due: Option<String>,
}

#[derive(Deserialize)]
struct Change {
    status: Status,
    /// What is in the way, for a blocked task.
    #[serde(default)]
    blocker: String,
}

/// Taking says nothing. The body is there so that only a request of the application's own kind
/// is accepted: a form of another site cannot send JSON.
#[derive(Deserialize)]
struct Taking {}

#[derive(Deserialize)]
struct NewNote {
    text: String,
}

/// A task as the list shows it. A person is named by email address.
#[derive(Serialize, sqlx::FromRow)]
struct Task {
    id: Uuid,
    title: String,
    kind: String,
    status: String,
    blocker: String,
    owner: Option<String>,
    /// Whether the person who asks owns it.
    mine: bool,
    /// As `YYYY-MM-DD`.
    due: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
struct Note {
    author: String,
    text: String,
    /// Milliseconds since 1970 in UTC.
    added_at: i64,
}

/// A task as it is shown on its own.
#[derive(Serialize)]
struct Detail {
    #[serde(flatten)]
    task: Task,
    /// Oldest first.
    notes: Vec<Note>,
    may_change_status: bool,
    /// What the task follows up, when something does.
    about: Option<About>,
}

#[derive(Serialize, sqlx::FromRow)]
struct Owner {
    id: Uuid,
    email: String,
}

/// `$1` is the person who asks.
const TASKS: &str = "SELECT task.id, task.title, task.kind, task.status, task.blocker, \
            owner.email AS owner, coalesce(task.owner_id = $1, false) AS mine, \
            to_char(task.due, 'YYYY-MM-DD') AS due \
     FROM task LEFT JOIN person owner ON owner.id = task.owner_id";

fn routes(server: &Server) -> Router {
    Router::new()
        .route("/api/tasks", get(list).post(add))
        .route("/api/tasks/owners", get(owners))
        .route("/api/tasks/{id}", get(open))
        .route("/api/tasks/{id}/take", post(take))
        .route("/api/tasks/{id}/status", put(change_status))
        .route("/api/tasks/{id}/notes", post(add_note))
        .with_state(Guard::shipped(Arc::clone(&server.sign_in)))
}

/// `GET /api/tasks`: the tasks that the person may view, oldest first.
async fn list(State(guard): State<Guard>, jar: CookieJar) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "view").await?;
    let tasks = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let links = registry::list(
            &mut connection,
            &guard.authorization,
            person.id,
            &TASK,
            WORKSPACE,
        )
        .await
        .map_err(|_| Unavailable("the tasks could not be read"))?;
        let visible: HashSet<Uuid> = links.into_iter().map(|link| link.id).collect();
        let statement = format!("{TASKS} ORDER BY task.created_at, task.id");
        let mut tasks: Vec<Task> = sqlx::query_as(AssertSqlSafe(statement))
            .bind(person.id)
            .fetch_all(&mut connection)
            .await?;
        tasks.retain(|task| visible.contains(&task.id));
        let _ = connection.close().await;
        Ok(tasks)
    })
    .await?;
    Ok(sign_in::private(Json(tasks)))
}

/// `GET /api/tasks/owners`: who a new task can be for, and who asks.
async fn owners(State(guard): State<Guard>, jar: CookieJar) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "edit_records").await?;
    let people = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let people = assignable(&mut connection).await?;
        let _ = connection.close().await;
        Ok(people)
    })
    .await?;
    let body = json!({ "me": person.email, "people": people });
    Ok(sign_in::private(Json(body)))
}

/// The active people who can work a task: those whose role lets them change records.
async fn assignable(connection: &mut PgConnection) -> Result<Vec<Owner>, Unavailable> {
    Ok(sqlx::query_as(
        "SELECT person.id, person.email FROM person \
         JOIN role_assignment ON role_assignment.person_id = person.id AND ended_at IS NULL \
         WHERE person.status = 'active' AND role_assignment.role = ANY($1) \
         ORDER BY person.email, person.id",
    )
    .bind(roles::holders("edit_records"))
    .fetch_all(connection)
    .await?)
}

/// `POST /api/tasks`: adds a task and registers it.
async fn add(
    State(guard): State<Guard>,
    jar: CookieJar,
    body: Result<Json<New>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "edit_records").await?;
    let task = accept(read(body)?)?;
    let id = Uuid::now_v7();
    let added = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        if !owner_can_work(&mut connection, &task).await? {
            let _ = connection.close().await;
            return Ok(false);
        }
        let mut transaction = connection.begin().await?;
        insert(&mut transaction, id, &task, person.id).await?;
        transaction.commit().await?;
        let _ = connection.close().await;
        Ok(true)
    })
    .await?;
    if !added {
        return Err(owner_unknown());
    }
    let detail = detail(&guard, &person, id).await?;
    Ok(sign_in::private((StatusCode::CREATED, Json(detail))))
}

/// A new task whose title and day can be stored.
pub(super) struct Accepted {
    title: String,
    kind: Kind,
    owner: Option<Uuid>,
    due: Option<Date>,
}

/// The new task as it is stored, or 422 with the reason it cannot be.
pub(super) fn accept(new: New) -> Result<Accepted, Response> {
    Ok(Accepted {
        title: checked(&new.title, TITLE_LIMIT, "title_required", "title_too_long")?,
        kind: new.kind,
        owner: new.owner,
        due: new.due.as_deref().map(day).transpose()?,
    })
}

/// Whether the task is for nobody yet, or for somebody who can be given it. When not, the answer
/// is [`owner_unknown`].
pub(super) async fn owner_can_work(
    connection: &mut PgConnection,
    task: &Accepted,
) -> Result<bool, Unavailable> {
    let Some(owner) = task.owner else {
        return Ok(true);
    };
    let people = assignable(connection).await?;
    Ok(people.iter().any(|person| person.id == owner))
}

pub(super) fn owner_unknown() -> Response {
    unprocessable("owner_unknown")
}

/// Writes the task and its row in the registry.
pub(super) async fn insert(
    transaction: &mut Transaction<'_, Postgres>,
    id: Uuid,
    task: &Accepted,
    creator: Uuid,
) -> Result<(), Unavailable> {
    sqlx::query(
        "INSERT INTO task (id, title, kind, owner_id, due, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(&task.title)
    .bind(task.kind.stored())
    .bind(task.owner)
    .bind(task.due)
    .bind(creator)
    .execute(&mut **transaction)
    .await?;
    registry::register(transaction, &registration(id, task.owner))
        .await
        .map_err(|_| Unavailable("the task could not be registered"))
}

/// `GET /api/tasks/{id}`: one task with its notes.
async fn open(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id = require(&guard, &person, &id, "view").await?;
    let detail = detail(&guard, &person, id).await?;
    Ok(sign_in::private(Json(detail)))
}

/// `POST /api/tasks/{id}/take`: gives an unassigned task to the person who asks.
async fn take(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
    body: Result<Json<Taking>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id = require(&guard, &person, &id, "edit_records").await?;
    read(body)?;
    let taken = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let mut transaction = connection.begin().await?;
        // Of two who take it at once, the second finds it owned.
        let done = sqlx::query("UPDATE task SET owner_id = $2 WHERE id = $1 AND owner_id IS NULL")
            .bind(id)
            .bind(person.id)
            .execute(&mut *transaction)
            .await?;
        let taken = done.rows_affected() == 1;
        if taken {
            reregister(&mut transaction, id, person.id).await?;
            transaction.commit().await?;
        } else {
            transaction.rollback().await?;
        }
        let _ = connection.close().await;
        Ok(taken)
    })
    .await?;
    if !taken {
        let body = Json(json!({ "reason": "already_owned" }));
        return Err(sign_in::private((StatusCode::CONFLICT, body)));
    }
    let detail = detail(&guard, &person, id).await?;
    Ok(sign_in::private(Json(detail)))
}

async fn reregister(
    transaction: &mut Transaction<'_, Postgres>,
    id: Uuid,
    owner: Uuid,
) -> Result<(), Unavailable> {
    registry::change(transaction, &registration(id, Some(owner)))
        .await
        .map_err(|_| Unavailable("the task could not be registered"))
}

fn registration(id: Uuid, owner: Option<Uuid>) -> Registration {
    Registration {
        record: RecordRef::new(TASK.name, id),
        workspace: WORKSPACE,
        parent: None,
        owner: owner.unwrap_or(NOBODY),
        attributes: Default::default(),
    }
}

/// `PUT /api/tasks/{id}/status`: for the owner of the task or an administrator.
async fn change_status(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
    body: Result<Json<Change>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    // An owner is never replaced, so who may do this stays so until it is written.
    let id = require(&guard, &person, &id, roles::CHANGE_TASK_STATUS).await?;
    let Change { status, blocker } = read(body)?;
    let blocker = match status {
        Status::Blocked => checked(
            &blocker,
            BLOCKER_LIMIT,
            "blocker_required",
            "blocker_too_long",
        )?,
        Status::Open | Status::Done | Status::Cancelled => String::new(),
    };
    within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        sqlx::query("UPDATE task SET status = $2, blocker = $3 WHERE id = $1")
            .bind(id)
            .bind(status.stored())
            .bind(&blocker)
            .execute(&mut connection)
            .await?;
        let _ = connection.close().await;
        Ok(())
    })
    .await?;
    let detail = detail(&guard, &person, id).await?;
    Ok(sign_in::private(Json(detail)))
}

/// `POST /api/tasks/{id}/notes`: adds a note under the name of the person who asks.
async fn add_note(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
    body: Result<Json<NewNote>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id = require(&guard, &person, &id, "edit_records").await?;
    let NewNote { text } = read(body)?;
    let text = checked(&text, NOTE_LIMIT, "note_required", "note_too_long")?;
    within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        sqlx::query("INSERT INTO task_note (id, task_id, author_id, text) VALUES ($1, $2, $3, $4)")
            .bind(Uuid::now_v7())
            .bind(id)
            .bind(person.id)
            .bind(&text)
            .execute(&mut connection)
            .await?;
        let _ = connection.close().await;
        Ok(())
    })
    .await?;
    let detail = detail(&guard, &person, id).await?;
    Ok(sign_in::private((StatusCode::CREATED, Json(detail))))
}

/// The id of the task at the address `id`, once the person may do `action` on it.
async fn require(
    guard: &Guard,
    person: &Person,
    id: &str,
    action: &'static str,
) -> Result<Uuid, Response> {
    let id: Uuid = id.parse().map_err(|_| refusal::not_found())?;
    guard
        .require_on_record(person.id, &TASK, id, action)
        .await?;
    Ok(id)
}

async fn detail(guard: &Guard, person: &Person, id: Uuid) -> Result<Detail, Response> {
    let may_change_status = guard
        .may_on_record(person.id, &TASK, id, roles::CHANGE_TASK_STATUS)
        .await?;
    within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let statement = format!("{TASKS} WHERE task.id = $2");
        let task = sqlx::query_as(AssertSqlSafe(statement))
            .bind(person.id)
            .bind(id)
            .fetch_one(&mut connection)
            .await?;
        let notes = sqlx::query_as(
            "SELECT author.email AS author, note.text, \
                    (extract(epoch FROM note.added_at) * 1000)::bigint AS added_at \
             FROM task_note note JOIN person author ON author.id = note.author_id \
             WHERE note.task_id = $1 ORDER BY note.added_at, note.id",
        )
        .bind(id)
        .fetch_all(&mut connection)
        .await?;
        let about = findings::about(guard, &mut connection, person.id, id).await?;
        let _ = connection.close().await;
        Ok(Detail {
            task,
            notes,
            may_change_status,
            about,
        })
    })
    .await
}

/// What `work` gives, or 503 when the database does not give it in time.
async fn within<T>(work: impl Future<Output = Result<T, Unavailable>>) -> Result<T, Response> {
    let done = timeout(sign_in::LIMIT, work).await;
    done.unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| {
            tracing::warn!("the tasks could not be used: {why}");
            sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
        })
}

/// The body of a request. Read only once the person is allowed to send it.
pub(super) fn read<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, Response> {
    body.map(|Json(body)| body).map_err(|rejection| {
        sign_in::private((rejection.status(), "Not a request about a task.\n"))
    })
}

fn unprocessable(reason: &str) -> Response {
    let body = Json(json!({ "reason": reason }));
    sign_in::private((StatusCode::UNPROCESSABLE_ENTITY, body))
}

/// The text as it is stored, or 422 with the reason it cannot be.
fn checked(text: &str, limit: usize, required: &str, too_long: &str) -> Result<String, Response> {
    let text = text.trim();
    let reason = if text.is_empty() {
        required
    } else if text.chars().count() > limit {
        too_long
    } else if text.contains('\0') {
        // PostgreSQL stores no such character.
        "unreadable_text"
    } else {
        return Ok(text.to_string());
    };
    Err(unprocessable(reason))
}

/// The day written as `YYYY-MM-DD`, from the year 1 on, or 422.
fn day(text: &str) -> Result<Date, Response> {
    Date::parse(text, format_description!("[year]-[month]-[day]"))
        .ok()
        // The database writes an earlier year back as another one.
        .filter(|day| day.year() >= 1)
        .ok_or_else(|| unprocessable("due_unreadable"))
}
