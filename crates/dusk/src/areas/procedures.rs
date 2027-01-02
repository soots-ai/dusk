//! Procedures, under `/api/procedures`: the start of one from an installed pack, by answering the
//! questions of the pack, and what was started. See docs/procedures.md.

use std::{collections::BTreeMap, future::Future, sync::Arc};

use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::StatusCode,
    response::Response,
    routing::{get, put},
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{types, Connection, PgConnection};
use tokio::time::timeout;
use uuid::Uuid;

use super::{
    packs::PACK,
    tasks::{assignable, Owner},
    Area, Server,
};
use crate::{
    pack::{self, Outline, Plan, Question, Words, BUNDLED},
    refusal::{self, Guard},
    registry::{self, RecordRef, RecordType, Registration, WORKSPACE},
    security_events::{self, Event},
    sign_in::{self, Unavailable},
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

const PROCEDURE: RecordType = RecordType {
    name: "procedure",
    table: "procedure",
};

/// What it takes to start a procedure.
const START: &str = "edit_records";
/// The most characters a name can have.
const NAME_LIMIT: usize = 200;

/// What a person has chosen or typed on the way to a procedure.
#[derive(Deserialize, Serialize)]
struct Filled {
    /// The answers, by the id of the question.
    #[serde(default)]
    answers: BTreeMap<String, String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    sponsor: Option<Uuid>,
}

#[derive(Deserialize, Serialize)]
struct Draft {
    /// 1: the questions. 2: the review.
    step: i16,
    #[serde(flatten)]
    filled: Filled,
}

#[derive(Deserialize)]
struct New {
    /// Which installed pack it starts from.
    pack: String,
    #[serde(flatten)]
    filled: Filled,
}

/// A procedure as a list shows it. The owner is named by email address.
#[derive(Serialize, sqlx::FromRow)]
struct Row {
    id: Uuid,
    name: String,
    pack_name: String,
    version: String,
    owner: String,
}

/// An installed pack, and what the person can do with it.
#[derive(Serialize)]
struct Offer {
    pack: String,
    name: String,
    description: types::Json<Words>,
    /// Whether this server can start a procedure from it.
    startable: bool,
    /// No other procedure from it can be active.
    full: bool,
    /// The step at which the person saved, when they did.
    step: Option<i16>,
}

#[derive(Serialize)]
struct Listed {
    procedures: Vec<Row>,
    packs: Vec<Offer>,
}

/// A saved draft as the database has it: step, answers, name and sponsor.
type Stored = (
    i16,
    types::Json<BTreeMap<String, String>>,
    String,
    Option<Uuid>,
);

/// An installed pack as `list` reads it: pack, name, description, active procedures and the step
/// at which the person saved.
type Found = (String, String, types::Json<Words>, i64, Option<i16>);

/// What the start of a procedure shows.
#[derive(Serialize)]
struct Start {
    questions: Vec<Question>,
    /// How many phases and work packages the procedure gets.
    phases: usize,
    work_packages: usize,
    organization: Option<String>,
    me: String,
    /// Who can be the sponsor.
    people: Vec<Owner>,
    draft: Option<Draft>,
}

/// An answer as it is kept with the procedure, in the words that were answered.
#[derive(Serialize)]
struct Answer<'a> {
    question: &'a str,
    text: &'a Words,
    answer: &'a str,
    words: Option<&'a Words>,
}

/// One procedure as it is opened.
#[derive(Serialize, sqlx::FromRow)]
struct Procedure {
    id: Uuid,
    name: String,
    version: String,
    owner: String,
    sponsor: Option<String>,
    /// The day in UTC, as `YYYY-MM-DD`.
    started_on: String,
    plan: types::Json<Plan>,
}

fn routes(server: &Server) -> Router {
    Router::new()
        .route("/api/procedures", get(list).post(create))
        .route("/api/procedures/{id}", get(open))
        .route("/api/procedures/start/{pack}", put(save).get(start))
        .with_state(Guard::shipped(Arc::clone(&server.sign_in)))
}

/// `GET /api/procedures`: the procedures and the installed packs that the person may view.
async fn list(State(guard): State<Guard>, jar: CookieJar) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "view").await?;
    let listed = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let seen = visible(&guard, &mut connection, person.id, &PROCEDURE).await?;
        let procedures = sqlx::query_as(
            "SELECT k.id, k.title AS name, i.title AS pack_name, k.pack_version AS version, \
             p.email AS owner \
             FROM procedure k \
             JOIN installed_pack i ON i.pack = k.pack \
             JOIN resource_registry r ON r.record_type = $2 AND r.record_id = k.id \
             JOIN person p ON p.id = r.owner_id \
             WHERE k.id = ANY($1) ORDER BY k.created_at, k.id",
        )
        .bind(seen)
        .bind(PROCEDURE.name)
        .fetch_all(&mut connection)
        .await?;

        let seen = visible(&guard, &mut connection, person.id, &PACK).await?;
        let installed: Vec<Found> = sqlx::query_as(
            "SELECT i.pack, i.title, i.description, \
                 (SELECT count(*) FROM procedure k WHERE k.pack = i.pack), d.step \
                 FROM installed_pack i \
                 LEFT JOIN procedure_draft d ON d.pack = i.pack AND d.person_id = $2 \
                 WHERE i.id = ANY($1) ORDER BY i.installed_at, i.id",
        )
        .bind(seen)
        .bind(person.id)
        .fetch_all(&mut connection)
        .await?;
        let _ = connection.close().await;
        let packs = installed
            .into_iter()
            .map(|(pack, name, description, active, step)| {
                let outline = outline(&pack);
                Offer {
                    startable: outline.is_some(),
                    full: outline.is_some_and(|outline| full(&outline, active)),
                    pack,
                    name,
                    description,
                    step,
                }
            })
            .collect();
        Ok(Listed { procedures, packs })
    })
    .await?;
    Ok(sign_in::private(Json(listed)))
}

/// `GET /api/procedures/start/{pack}`: the questions of the installed pack, and what the person
/// saved. 409 when no other procedure from it can be active.
async fn start(
    State(guard): State<Guard>,
    jar: CookieJar,
    Path(pack): Path<String>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, START).await?;
    let outline = outline(&pack).ok_or_else(refusal::not_found)?;
    let found = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let Some(active) = active(&mut connection, &pack).await? else {
            return Ok(Err(refusal::not_found()));
        };
        if full(&outline, active) {
            return Ok(Err(already_active()));
        }
        let organization = sqlx::query_scalar("SELECT name FROM organization")
            .fetch_optional(&mut connection)
            .await?;
        let people = assignable(&mut connection).await?;
        let draft: Option<Stored> = sqlx::query_as(
            "SELECT step, answers, name, sponsor_id FROM procedure_draft \
                 WHERE person_id = $1 AND pack = $2",
        )
        .bind(person.id)
        .bind(&pack)
        .fetch_optional(&mut connection)
        .await?;
        let _ = connection.close().await;
        Ok(Ok((organization, people, draft)))
    })
    .await?;
    let (organization, people, draft) = found?;
    let draft = draft.map(|(step, answers, name, sponsor)| {
        let mut answers = answers.0;
        answers.retain(|id, answer| accepts(&outline, id, answer));
        let filled = Filled {
            answers,
            name,
            sponsor,
        };
        Draft { step, filled }
    });
    Ok(sign_in::private(Json(Start {
        phases: outline.plan.phases.len(),
        work_packages: outline.plan.work_packages.len(),
        questions: outline.questions,
        organization,
        me: person.email,
        people,
        draft,
    })))
}

/// `PUT /api/procedures/start/{pack}`: saves what the person filled in so far. It makes no
/// procedure. Answers 204.
async fn save(
    State(guard): State<Guard>,
    jar: CookieJar,
    Path(pack): Path<String>,
    body: Result<Json<Draft>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, START).await?;
    let Draft { step, filled } = read(body)?;
    let outline = outline(&pack).ok_or_else(refusal::not_found)?;
    if !(1..=2).contains(&step) {
        return Err(unprocessable("unknown_step"));
    }
    check(&outline, &filled, step == 2)?;
    let saved = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let Some(active) = active(&mut connection, &pack).await? else {
            return Ok(Err(refusal::not_found()));
        };
        if full(&outline, active) {
            return Ok(Err(already_active()));
        }
        if !may_sponsor(&mut connection, filled.sponsor).await? {
            return Ok(Err(unprocessable("sponsor_unknown")));
        }
        sqlx::query(
            "INSERT INTO procedure_draft (person_id, pack, answers, step, name, sponsor_id) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (person_id, pack) DO UPDATE SET answers = EXCLUDED.answers, \
             step = EXCLUDED.step, name = EXCLUDED.name, sponsor_id = EXCLUDED.sponsor_id, \
             saved_at = now()",
        )
        .bind(person.id)
        .bind(&pack)
        .bind(types::Json(&filled.answers))
        .bind(step)
        .bind(&filled.name)
        .bind(filled.sponsor)
        .execute(&mut connection)
        .await?;
        let _ = connection.close().await;
        Ok(Ok(()))
    })
    .await?;
    saved?;
    Ok(sign_in::private(StatusCode::NO_CONTENT))
}

/// `POST /api/procedures`: creates a procedure from the answers, registers it with the person as
/// its owner and records the security event, all or nothing. Answers 201 with its id, or 409 when
/// no other procedure from the pack can be active.
async fn create(
    State(guard): State<Guard>,
    jar: CookieJar,
    body: Result<Json<New>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, START).await?;
    let New { pack, filled } = read(body)?;
    let outline = outline(&pack).ok_or_else(refusal::not_found)?;
    check(&outline, &filled, true)?;
    let name = filled.name.trim();
    if name.is_empty() {
        return Err(unprocessable("name_required"));
    }
    let answers: Vec<Answer> = outline
        .questions
        .iter()
        .filter_map(|question| {
            let answer = filled.answers.get(&question.id)?;
            let chosen = question.options.iter().find(|option| option.id == *answer);
            Some(Answer {
                question: &question.id,
                text: &question.text,
                answer,
                words: chosen.map(|option| &option.text),
            })
        })
        .collect();
    let id = Uuid::now_v7();
    let created = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let mut transaction = connection.begin().await?;
        // Of creations at the same moment, the others wait here and then find this one.
        let installed: Option<(String, String)> =
            sqlx::query_as("SELECT title, version FROM installed_pack WHERE pack = $1 FOR UPDATE")
                .bind(&pack)
                .fetch_optional(&mut *transaction)
                .await?;
        let Some((pack_name, version)) = installed else {
            return Ok(Err(refusal::not_found()));
        };
        let active = active(&mut transaction, &pack).await?.unwrap_or_default();
        if full(&outline, active) {
            return Ok(Err(already_active()));
        }
        if !may_sponsor(&mut transaction, filled.sponsor).await? {
            return Ok(Err(unprocessable("sponsor_unknown")));
        }
        sqlx::query(
            "INSERT INTO procedure (id, title, pack, pack_version, sponsor_id, answers, plan) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(name)
        .bind(&pack)
        .bind(&version)
        .bind(filled.sponsor)
        .bind(types::Json(&answers))
        .bind(types::Json(&outline.plan))
        .execute(&mut *transaction)
        .await?;
        let registration = Registration {
            record: RecordRef::new(PROCEDURE.name, id),
            workspace: WORKSPACE,
            parent: None,
            owner: person.id,
            attributes: Default::default(),
        };
        registry::register(&mut transaction, &registration)
            .await
            .map_err(|_| Unavailable("the procedure could not be registered"))?;
        // The answers belong to the procedure from here on.
        sqlx::query("DELETE FROM procedure_draft WHERE person_id = $1 AND pack = $2")
            .bind(person.id)
            .bind(&pack)
            .execute(&mut *transaction)
            .await?;
        let event = Event {
            action: security_events::PROCEDURE_CREATED,
            actor: Some(person.id),
            initiator: None,
            payload: json!({ "procedure": id, "pack": pack_name, "version": version }),
        };
        security_events::write(&mut transaction, event).await?;
        transaction.commit().await?;
        let _ = connection.close().await;
        Ok(Ok(()))
    })
    .await?;
    created?;
    let body = Json(json!({ "id": id }));
    Ok(sign_in::private((StatusCode::CREATED, body)))
}

/// `GET /api/procedures/{id}`: one procedure. 404 for one that does not exist and for one that
/// the person may not view.
async fn open(
    State(guard): State<Guard>,
    jar: CookieJar,
    Path(id): Path<String>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id = Uuid::parse_str(&id).map_err(|_| refusal::not_found())?;
    guard
        .require_on_record(person.id, &PROCEDURE, id, "view")
        .await?;
    let procedure: Procedure = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let procedure = sqlx::query_as(
            "SELECT k.id, k.title AS name, k.pack_version AS version, owner.email AS owner, \
             sponsor.email AS sponsor, \
             to_char(k.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS started_on, k.plan \
             FROM procedure k \
             JOIN resource_registry r ON r.record_type = $2 AND r.record_id = k.id \
             JOIN person owner ON owner.id = r.owner_id \
             LEFT JOIN person sponsor ON sponsor.id = k.sponsor_id \
             WHERE k.id = $1",
        )
        .bind(id)
        .bind(PROCEDURE.name)
        .fetch_one(&mut connection)
        .await?;
        let _ = connection.close().await;
        Ok(procedure)
    })
    .await?;
    Ok(sign_in::private(Json(procedure)))
}

/// What the installed pack asks and holds. None when this server cannot start a procedure from
/// it: it does not have the pack, or a question of the start is not a choice.
fn outline(id: &str) -> Option<Outline> {
    let bundled = BUNDLED.iter().find(|bundled| bundled.id == id)?;
    let outline = match bundled.check() {
        Ok(checked) => checked.summary.outline,
        Err(refusal) => {
            let line = pack::printable(&refusal.to_string());
            tracing::error!("the bundled pack {id} is refused: {line}");
            return None;
        }
    };
    let choices = outline.questions.iter().all(|q| q.answer == "choice");
    choices.then_some(outline)
}

/// Whether no other procedure can be active beside the `active` ones.
fn full(outline: &Outline, active: i64) -> bool {
    outline.max_active.is_some_and(|max| active >= max)
}

/// How many procedures from the installed pack are active. None when it is not installed.
async fn active(connection: &mut PgConnection, pack: &str) -> Result<Option<i64>, Unavailable> {
    Ok(sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM procedure k WHERE k.pack = i.pack) \
         FROM installed_pack i WHERE i.pack = $1",
    )
    .bind(pack)
    .fetch_optional(connection)
    .await?)
}

async fn may_sponsor(
    connection: &mut PgConnection,
    sponsor: Option<Uuid>,
) -> Result<bool, Unavailable> {
    let Some(sponsor) = sponsor else {
        return Ok(true);
    };
    let people = assignable(connection).await?;
    Ok(people.iter().any(|person| person.id == sponsor))
}

/// Whether `answer` answers the question `id` of the pack.
fn accepts(outline: &Outline, id: &str, answer: &str) -> bool {
    let question = outline.questions.iter().find(|question| question.id == id);
    question.is_some_and(|question| question.options.iter().any(|option| option.id == answer))
}

/// 422 with the reason when what was filled in cannot be kept. `all` asks for an answer to every
/// question.
fn check(outline: &Outline, filled: &Filled, all: bool) -> Result<(), Response> {
    let answers = &filled.answers;
    let reason = if answers
        .iter()
        .any(|(id, answer)| !accepts(outline, id, answer))
    {
        "unknown_answer"
    } else if all
        && outline
            .questions
            .iter()
            .any(|q| !answers.contains_key(&q.id))
    {
        "unanswered"
    } else if filled.name.trim().chars().count() > NAME_LIMIT {
        "name_too_long"
    } else if filled.name.contains('\0') {
        // PostgreSQL stores no such character.
        "unreadable_text"
    } else {
        return Ok(());
    };
    Err(unprocessable(reason))
}

fn read<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, Response> {
    body.map(|Json(body)| body)
        .map_err(|rejection| sign_in::private((rejection.status(), "Not a procedure.\n")))
}

fn unprocessable(reason: &str) -> Response {
    let body = Json(json!({ "reason": reason }));
    sign_in::private((StatusCode::UNPROCESSABLE_ENTITY, body))
}

fn already_active() -> Response {
    let body = Json(json!({ "reason": "already_active" }));
    sign_in::private((StatusCode::CONFLICT, body))
}

/// The ids of the records of a type that `person` may view.
async fn visible(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
    record_type: &RecordType,
) -> Result<Vec<Uuid>, Unavailable> {
    let links = registry::list(
        connection,
        &guard.authorization,
        person,
        record_type,
        WORKSPACE,
    )
    .await
    .map_err(|_| Unavailable("the records could not be read"))?;
    Ok(links.into_iter().map(|link| link.id).collect())
}

/// What `work` gives, or 503 when the database does not give it in time.
async fn within<T>(work: impl Future<Output = Result<T, Unavailable>>) -> Result<T, Response> {
    let done = timeout(sign_in::LIMIT, work).await;
    done.unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| {
            tracing::warn!("the procedures could not be used: {why}");
            sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
        })
}
