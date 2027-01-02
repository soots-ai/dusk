//! Management decisions on risks: asking somebody to decide how to treat a risk, under
//! `/api/risks/{id}/decision`, and recording the decision, under `/api/decisions`. See
//! docs/risks.md.

use std::{future::Future, sync::Arc};

use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::StatusCode,
    response::Response,
    routing::{get, post},
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use tokio::time::timeout;
use uuid::Uuid;

use super::{risks::RISK, Area, Server};
use crate::{
    authorization::roles,
    refusal::{self, Guard},
    registry::{self, RecordRef, RecordType, Registration, WORKSPACE},
    security_events::{self, Event},
    sign_in::{self, Unavailable},
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

const DECISION: RecordType = RecordType {
    name: "risk_decision",
    table: "risk_decision",
};
/// What asking takes, and recording a decision.
const ASK: &str = "ask_management";
const DECIDE: &str = "accept_risk";
/// The most characters a question and a reason can have.
const QUESTION_LIMIT: usize = 1_000;
const WHY_LIMIT: usize = 10_000;

/// How management treats a risk.
#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
enum Treatment {
    Reduce,
    Accept,
    Share,
    Avoid,
}

/// A new question.
#[derive(Deserialize)]
struct Question {
    question: String,
    /// The id of the person who is asked.
    to: Uuid,
}

/// A decision. A reason that is left out is an empty one.
#[derive(Deserialize)]
struct Decision {
    outcome: Treatment,
    #[serde(default)]
    why: String,
}

/// What was asked about a risk, and what was decided. A person is named by email address, and a
/// day is in UTC, as `YYYY-MM-DD`.
#[derive(Serialize, sqlx::FromRow)]
struct Request {
    id: Uuid,
    question: String,
    asked_of: String,
    asked_by: String,
    asked_on: String,
    /// This and what follows are left empty until the decision is recorded.
    outcome: Option<Treatment>,
    why: Option<String>,
    decided_by: Option<String>,
    decided_on: Option<String>,
}

/// Where the treatment of a risk stands. Without a request nobody has been asked.
#[derive(Serialize)]
struct Standing {
    request: Option<Request>,
}

#[derive(Serialize, sqlx::FromRow)]
struct Person {
    id: Uuid,
    email: String,
}

const OF_RISK: &str = "SELECT d.id, d.title AS question, asked_of.email AS asked_of, \
            asked_by.email AS asked_by, \
            to_char(d.asked_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS asked_on, \
            d.outcome, d.why, decided_by.email AS decided_by, \
            to_char(d.decided_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS decided_on \
     FROM risk_decision d \
     JOIN person asked_of ON asked_of.id = d.asked_of \
     JOIN person asked_by ON asked_by.id = d.asked_by \
     LEFT JOIN person decided_by ON decided_by.id = d.decided_by \
     WHERE d.risk_id = $1";

fn routes(server: &Server) -> Router {
    Router::new()
        .route("/api/risks/{id}/decision", get(standing).post(ask))
        .route("/api/decisions/people", get(people))
        .route("/api/decisions/{id}", post(decide))
        .with_state(Guard::shipped(Arc::clone(&server.sign_in)))
}

/// `GET /api/risks/{id}/decision`: where the treatment of the risk stands.
async fn standing(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id: Uuid = id.parse().map_err(|_| refusal::not_found())?;
    guard
        .require_on_record(person.id, &RISK, id, "view")
        .await?;
    let standing = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let standing = of_risk(&mut connection, id).await?;
        let _ = connection.close().await;
        Ok(standing)
    })
    .await?;
    Ok(sign_in::private(Json(standing)))
}

/// `GET /api/decisions/people`: who can be asked now.
async fn people(State(guard): State<Guard>, jar: CookieJar) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, ASK).await?;
    let people = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let people = deciders(&mut connection).await?;
        let _ = connection.close().await;
        Ok(people)
    })
    .await?;
    Ok(sign_in::private(Json(people)))
}

/// `POST /api/risks/{id}/decision`: asks a person to decide about the risk, and registers the
/// request.
async fn ask(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
    body: Result<Json<Question>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let risk: Uuid = id.parse().map_err(|_| refusal::not_found())?;
    guard.require_on_record(person.id, &RISK, risk, ASK).await?;
    let Question { question, to } = read(body)?;
    let question = checked(
        &question,
        QUESTION_LIMIT,
        "question_required",
        "question_too_long",
    )?;
    let id = Uuid::now_v7();
    // The reason it was not asked, or where the risk stands now.
    let asked = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let people = deciders(&mut connection).await?;
        if !people.iter().any(|person| person.id == to) {
            let _ = connection.close().await;
            return Ok(Err((StatusCode::UNPROCESSABLE_ENTITY, "person_unknown")));
        }
        let mut transaction = connection.begin().await?;
        // Of two who ask at once, the second finds the risk asked about.
        let added = sqlx::query(
            "INSERT INTO risk_decision (id, title, risk_id, asked_of, asked_by) \
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (risk_id) DO NOTHING",
        )
        .bind(id)
        .bind(&question)
        .bind(risk)
        .bind(to)
        .bind(person.id)
        .execute(&mut *transaction)
        .await?
        .rows_affected()
            == 1;
        if !added {
            transaction.rollback().await?;
            let _ = connection.close().await;
            return Ok(Err((StatusCode::CONFLICT, "already_asked")));
        }
        let registration = Registration {
            record: RecordRef::new(DECISION.name, id),
            workspace: WORKSPACE,
            parent: None,
            owner: person.id,
            attributes: Default::default(),
        };
        registry::register(&mut transaction, &registration)
            .await
            .map_err(|_| Unavailable("the request could not be registered"))?;
        transaction.commit().await?;
        let standing = of_risk(&mut connection, risk).await?;
        let _ = connection.close().await;
        Ok(Ok(standing))
    })
    .await?;
    match asked {
        Ok(standing) => Ok(sign_in::private((StatusCode::CREATED, Json(standing)))),
        Err((status, reason)) => Err(refused(status, reason)),
    }
}

/// `POST /api/decisions/{id}`: records the decision. An acceptance is a security event, written
/// with it.
async fn decide(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
    body: Result<Json<Decision>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id: Uuid = id.parse().map_err(|_| refusal::not_found())?;
    guard
        .require_on_record(person.id, &DECISION, id, DECIDE)
        .await?;
    let Decision { outcome, why } = read(body)?;
    let why = checked(&why, WHY_LIMIT, "why_required", "why_too_long")?;
    let standing = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let mut transaction = connection.begin().await?;
        // Of two who decide at once, the second finds it decided.
        let risk: Option<Uuid> = sqlx::query_scalar(
            "UPDATE risk_decision SET outcome = $2, why = $3, decided_by = $4, \
                 decided_at = now() \
             WHERE id = $1 AND outcome IS NULL RETURNING risk_id",
        )
        .bind(id)
        .bind(outcome)
        .bind(&why)
        .bind(person.id)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(risk) = risk else {
            transaction.rollback().await?;
            let _ = connection.close().await;
            return Ok(None);
        };
        if outcome == Treatment::Accept {
            // The risk's id and none of the texts: rows of the chain cannot be erased.
            let event = Event {
                action: security_events::RISK_ACCEPTED,
                actor: Some(person.id),
                initiator: None,
                payload: json!({ "risk": risk }),
            };
            security_events::write(&mut transaction, event).await?;
        }
        transaction.commit().await?;
        let standing = of_risk(&mut connection, risk).await?;
        let _ = connection.close().await;
        Ok(Some(standing))
    })
    .await?;
    match standing {
        Some(standing) => Ok(sign_in::private(Json(standing))),
        None => Err(refused(StatusCode::CONFLICT, "already_decided")),
    }
}

/// The active people whose role lets them decide.
async fn deciders(connection: &mut PgConnection) -> Result<Vec<Person>, Unavailable> {
    Ok(sqlx::query_as(
        "SELECT person.id, person.email FROM person \
         JOIN role_assignment ON role_assignment.person_id = person.id AND ended_at IS NULL \
         WHERE person.status = 'active' AND role_assignment.role = ANY($1) \
         ORDER BY person.email, person.id",
    )
    .bind(roles::holders(DECIDE))
    .fetch_all(connection)
    .await?)
}

async fn of_risk(connection: &mut PgConnection, risk: Uuid) -> Result<Standing, Unavailable> {
    let request = sqlx::query_as(AssertSqlSafe(OF_RISK))
        .bind(risk)
        .fetch_optional(connection)
        .await?;
    Ok(Standing { request })
}

/// What `work` gives, or 503 when the database does not give it in time.
async fn within<T>(work: impl Future<Output = Result<T, Unavailable>>) -> Result<T, Response> {
    let done = timeout(sign_in::LIMIT, work).await;
    done.unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| {
            tracing::warn!("the management decisions could not be used: {why}");
            sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
        })
}

/// The body of a request. Read only once the person is allowed to send it.
fn read<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, Response> {
    body.map(|Json(body)| body).map_err(|rejection| {
        sign_in::private((rejection.status(), "Not a request about a decision.\n"))
    })
}

fn refused(status: StatusCode, reason: &str) -> Response {
    sign_in::private((status, Json(json!({ "reason": reason }))))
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
    Err(refused(StatusCode::UNPROCESSABLE_ENTITY, reason))
}
