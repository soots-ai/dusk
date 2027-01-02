//! The safeguards: what the organization does, or wants to do, to manage a risk, under
//! `/api/safeguards`, and which risks each one addresses. See docs/safeguards.md.

use std::{
    collections::{HashMap, HashSet},
    future::Future,
    sync::Arc,
};

use axum::{
    extract::{
        rejection::{JsonRejection, QueryRejection},
        Path, Query, State,
    },
    http::StatusCode,
    response::Response,
    routing::{get, put},
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{Connection, PgConnection};
use tokio::time::timeout;
use uuid::Uuid;

use super::{
    checks::{self, Outcome},
    risks::RISK,
    Area, Server,
};
use crate::{
    refusal::{self, Guard},
    registry::{self, Link, RecordRef, RecordType, Registration, WORKSPACE},
    security_events::{self, Event},
    sign_in::{self, Unavailable},
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

pub(super) const SAFEGUARD: RecordType = RecordType {
    name: "safeguard",
    table: "safeguard",
};

/// The most characters a title and what would show that it works can have.
const TITLE_LIMIT: usize = 200;
const CRITERIA_LIMIT: usize = 10_000;
/// How many safeguards one answer of the list holds at most.
const PAGE: usize = 50;

#[derive(Clone, Copy, Deserialize, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
enum Field {
    Preventive,
    Operational,
    Organisational,
}

/// What a person fills in for a new safeguard.
#[derive(Deserialize)]
struct New {
    title: String,
    area: Field,
    #[serde(default)]
    criteria: String,
}

/// What a person can change. The area stays.
#[derive(Deserialize)]
struct Changes {
    title: String,
    #[serde(default)]
    criteria: String,
}

#[derive(Deserialize)]
struct Wanted {
    /// The number of safeguards before the part that is asked for.
    #[serde(default)]
    from: usize,
}

/// A safeguard as the list shows it.
#[derive(Serialize, sqlx::FromRow)]
struct Row {
    id: Uuid,
    title: String,
    area: Field,
    /// How many risks that the person may view it addresses.
    #[sqlx(skip)]
    risks: usize,
}

/// A part of the list, and how many safeguards there are that the person may view.
#[derive(Serialize)]
struct Listed {
    items: Vec<Row>,
    total: usize,
}

/// One safeguard as it is opened. A person is named by email address.
#[derive(Serialize, sqlx::FromRow)]
struct Safeguard {
    id: Uuid,
    title: String,
    area: Field,
    criteria: String,
    created_by: String,
    /// The day in UTC, as `YYYY-MM-DD`.
    created_on: String,
    changed_by: String,
    changed_on: String,
}

/// A record on the other side of a link.
#[derive(Serialize)]
pub(super) struct Named {
    pub(super) id: Uuid,
    pub(super) title: String,
}

impl From<Link> for Named {
    fn from(link: Link) -> Self {
        Self {
            id: link.id,
            title: link.title,
        }
    }
}

/// A safeguard of a risk, with what its checks say. None when it has not been checked.
#[derive(Serialize)]
struct Linked {
    #[serde(flatten)]
    safeguard: Named,
    checks: Vec<Outcome>,
}

/// The safeguards of one risk, and those that could be linked to it.
#[derive(Serialize)]
struct OfRisk {
    linked: Vec<Linked>,
    other: Vec<Named>,
}

/// The risks that one safeguard addresses.
#[derive(Serialize)]
struct OfSafeguard {
    risks: Vec<Named>,
}

const ONE: &str = "SELECT safeguard.id, safeguard.title, safeguard.area, safeguard.criteria, \
            creator.email AS created_by, \
            to_char(safeguard.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS created_on, \
            changer.email AS changed_by, \
            to_char(safeguard.changed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS changed_on \
     FROM safeguard \
     JOIN person creator ON creator.id = safeguard.created_by \
     JOIN person changer ON changer.id = safeguard.changed_by \
     WHERE safeguard.id = $1";

fn routes(server: &Server) -> Router {
    Router::new()
        .route("/api/safeguards", get(list).post(add))
        .route("/api/safeguards/{id}", get(open).put(edit))
        .route("/api/safeguards/{id}/risks", get(risks_of))
        .route("/api/risks/{id}/safeguards", get(safeguards_of))
        .route(
            "/api/risks/{id}/safeguards/{safeguard}",
            put(link).delete(unlink),
        )
        .with_state(Guard::shipped(Arc::clone(&server.sign_in)))
}

/// `GET /api/safeguards`: the safeguards that the person may view, oldest first, at most [`PAGE`]
/// of them from `from` on.
async fn list(
    State(guard): State<Guard>,
    jar: CookieJar,
    wanted: Result<Query<Wanted>, QueryRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "view").await?;
    let Ok(Query(wanted)) = wanted else {
        let why = "Not a part of the list.\n";
        return Err(sign_in::private((StatusCode::BAD_REQUEST, why)));
    };
    let listed = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let seen = visible(&guard, &mut connection, person.id, &SAFEGUARD).await?;
        let seen: HashSet<Uuid> = seen.into_iter().map(|link| link.id).collect();
        let mut rows: Vec<Row> =
            sqlx::query_as("SELECT id, title, area FROM safeguard ORDER BY created_at, id")
                .fetch_all(&mut connection)
                .await?;
        rows.retain(|row| seen.contains(&row.id));
        let total = rows.len();
        let mut items: Vec<Row> = rows.into_iter().skip(wanted.from).take(PAGE).collect();

        let risks = visible(&guard, &mut connection, person.id, &RISK).await?;
        let risks: Vec<Uuid> = risks.into_iter().map(|link| link.id).collect();
        let counts: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT safeguard_id, count(*) FROM risk_safeguard WHERE risk_id = ANY($1) \
             GROUP BY safeguard_id",
        )
        .bind(risks)
        .fetch_all(&mut connection)
        .await?;
        let counts: HashMap<Uuid, i64> = counts.into_iter().collect();
        for item in &mut items {
            let count = counts.get(&item.id).copied().unwrap_or_default();
            item.risks = usize::try_from(count).unwrap_or_default();
        }
        let _ = connection.close().await;
        Ok(Listed { items, total })
    })
    .await?;
    Ok(sign_in::private(Json(listed)))
}

/// `POST /api/safeguards`: adds a safeguard, registers it and records the security event.
async fn add(
    State(guard): State<Guard>,
    jar: CookieJar,
    body: Result<Json<New>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "edit_records").await?;
    let New {
        title,
        area,
        criteria,
    } = read(body)?;
    let Changes { title, criteria } = checked(Changes { title, criteria })?;
    let id = Uuid::now_v7();
    let safeguard = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let mut transaction = connection.begin().await?;
        sqlx::query(
            "INSERT INTO safeguard (id, title, area, criteria, created_by, changed_by) \
             VALUES ($1, $2, $3, $4, $5, $5)",
        )
        .bind(id)
        .bind(&title)
        .bind(area)
        .bind(&criteria)
        .bind(person.id)
        .execute(&mut *transaction)
        .await?;
        let registration = Registration {
            record: RecordRef::new(SAFEGUARD.name, id),
            workspace: WORKSPACE,
            parent: None,
            owner: person.id,
            attributes: Default::default(),
        };
        registry::register(&mut transaction, &registration)
            .await
            .map_err(|_| Unavailable("the safeguard could not be registered"))?;
        let added = event(
            security_events::SAFEGUARD_ADDED,
            person.id,
            json!({ "safeguard": id }),
        );
        security_events::write(&mut transaction, added).await?;
        transaction.commit().await?;
        let safeguard = stored(&mut connection, id).await?;
        let _ = connection.close().await;
        Ok(safeguard)
    })
    .await?;
    Ok(sign_in::private((StatusCode::CREATED, Json(safeguard))))
}

/// `GET /api/safeguards/{id}`: one safeguard.
async fn open(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id = parsed(&id)?;
    guard
        .require_on_record(person.id, &SAFEGUARD, id, "view")
        .await?;
    let safeguard = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let safeguard = stored(&mut connection, id).await?;
        let _ = connection.close().await;
        Ok(safeguard)
    })
    .await?;
    Ok(sign_in::private(Json(safeguard)))
}

/// `PUT /api/safeguards/{id}`: changes what it says.
async fn edit(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
    body: Result<Json<Changes>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id = parsed(&id)?;
    guard
        .require_on_record(person.id, &SAFEGUARD, id, "edit_records")
        .await?;
    let Changes { title, criteria } = checked(read(body)?)?;
    let safeguard = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let mut transaction = connection.begin().await?;
        let changed = sqlx::query(
            "UPDATE safeguard SET title = $2, criteria = $3, changed_by = $4, changed_at = now() \
             WHERE id = $1 AND (title, criteria) IS DISTINCT FROM ($2, $3)",
        )
        .bind(id)
        .bind(&title)
        .bind(&criteria)
        .bind(person.id)
        .execute(&mut *transaction)
        .await?
        .rows_affected()
            == 1;
        // Saving what is there already changes nothing, and is no event.
        if changed {
            let changed = event(
                security_events::SAFEGUARD_CHANGED,
                person.id,
                json!({ "safeguard": id }),
            );
            security_events::write(&mut transaction, changed).await?;
        }
        transaction.commit().await?;
        let safeguard = stored(&mut connection, id).await?;
        let _ = connection.close().await;
        Ok(safeguard)
    })
    .await?;
    Ok(sign_in::private(Json(safeguard)))
}

/// `GET /api/safeguards/{id}/risks`: the risks it addresses that the person may view.
async fn risks_of(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id = parsed(&id)?;
    guard
        .require_on_record(person.id, &SAFEGUARD, id, "view")
        .await?;
    let risks = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let mut risks = visible(&guard, &mut connection, person.id, &RISK).await?;
        let linked: Vec<Uuid> =
            sqlx::query_scalar("SELECT risk_id FROM risk_safeguard WHERE safeguard_id = $1")
                .bind(id)
                .fetch_all(&mut connection)
                .await?;
        risks.retain(|risk| linked.contains(&risk.id));
        let _ = connection.close().await;
        Ok(OfSafeguard {
            risks: risks.into_iter().map(Named::from).collect(),
        })
    })
    .await?;
    Ok(sign_in::private(Json(risks)))
}

/// `GET /api/risks/{id}/safeguards`: the safeguards of a risk that the person may view.
async fn safeguards_of(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id = parsed(&id)?;
    guard
        .require_on_record(person.id, &RISK, id, "view")
        .await?;
    let safeguards = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let safeguards = of_risk(&guard, &mut connection, person.id, id).await?;
        let _ = connection.close().await;
        Ok(safeguards)
    })
    .await?;
    Ok(sign_in::private(Json(safeguards)))
}

/// `PUT /api/risks/{id}/safeguards/{safeguard}`: links the two. Doing it again changes nothing.
async fn link(
    State(guard): State<Guard>,
    Path((risk, safeguard)): Path<(String, String)>,
    jar: CookieJar,
) -> Result<Response, Response> {
    let statement = "INSERT INTO risk_safeguard (risk_id, safeguard_id) VALUES ($1, $2) \
                     ON CONFLICT DO NOTHING";
    let action = security_events::SAFEGUARD_LINKED;
    change_link(guard, jar, (&risk, &safeguard), statement, action).await
}

/// `DELETE /api/risks/{id}/safeguards/{safeguard}`: removes the link. Both records stay.
async fn unlink(
    State(guard): State<Guard>,
    Path((risk, safeguard)): Path<(String, String)>,
    jar: CookieJar,
) -> Result<Response, Response> {
    let statement = "DELETE FROM risk_safeguard WHERE risk_id = $1 AND safeguard_id = $2";
    let action = security_events::SAFEGUARD_UNLINKED;
    change_link(guard, jar, (&risk, &safeguard), statement, action).await
}

/// Runs `statement` on the link of a risk and a safeguard, and records `action` when it changed
/// something. Answers with the safeguards of the risk.
async fn change_link(
    guard: Guard,
    jar: CookieJar,
    (risk, safeguard): (&str, &str),
    statement: &'static str,
    action: &'static str,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let risk = parsed(risk)?;
    guard
        .require_on_record(person.id, &RISK, risk, "edit_records")
        .await?;
    let safeguard = parsed(safeguard)?;
    let safeguards = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        // A safeguard that is hidden from the person is answered as one that does not exist.
        let seen = registry::resolve(
            &mut connection,
            &guard.authorization,
            person.id,
            &SAFEGUARD,
            safeguard,
        )
        .await
        .map_err(|_| Unavailable("the safeguard could not be read"))?;
        if seen.is_none() {
            let _ = connection.close().await;
            return Ok(None);
        }
        let mut transaction = connection.begin().await?;
        let changed = sqlx::query(statement)
            .bind(risk)
            .bind(safeguard)
            .execute(&mut *transaction)
            .await?
            .rows_affected()
            == 1;
        if changed {
            let ids = json!({ "risk": risk, "safeguard": safeguard });
            security_events::write(&mut transaction, event(action, person.id, ids)).await?;
        }
        transaction.commit().await?;
        let safeguards = of_risk(&guard, &mut connection, person.id, risk).await?;
        let _ = connection.close().await;
        Ok(Some(safeguards))
    })
    .await?;
    match safeguards {
        Some(safeguards) => Ok(sign_in::private(Json(safeguards))),
        None => Err(refusal::not_found()),
    }
}

/// The safeguards that `person` may view, split by whether they are linked to the risk.
async fn of_risk(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
    risk: Uuid,
) -> Result<OfRisk, Unavailable> {
    let safeguards = visible(guard, connection, person, &SAFEGUARD).await?;
    let ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT safeguard_id FROM risk_safeguard WHERE risk_id = $1")
            .bind(risk)
            .fetch_all(&mut *connection)
            .await?;
    let (linked, other): (Vec<Named>, Vec<Named>) = safeguards
        .into_iter()
        .map(Named::from)
        .partition(|safeguard| ids.contains(&safeguard.id));
    let mut outcomes = checks::outcomes(guard, connection, person).await?;
    let linked = linked
        .into_iter()
        .map(|safeguard| Linked {
            checks: outcomes.remove(&safeguard.id).unwrap_or_default(),
            safeguard,
        })
        .collect();
    Ok(OfRisk { linked, other })
}

/// The records of a type that `person` may view, oldest first.
pub(super) async fn visible(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
    record_type: &RecordType,
) -> Result<Vec<Link>, Unavailable> {
    registry::list(
        connection,
        &guard.authorization,
        person,
        record_type,
        WORKSPACE,
    )
    .await
    .map_err(|_| Unavailable("the records could not be read"))
}

async fn stored(connection: &mut PgConnection, id: Uuid) -> Result<Safeguard, Unavailable> {
    let safeguard = sqlx::query_as(ONE).bind(id).fetch_one(connection).await?;
    Ok(safeguard)
}

/// The event holds ids and none of the texts: rows of the chain cannot be erased.
fn event(action: &'static str, person: Uuid, payload: serde_json::Value) -> Event {
    Event {
        action,
        actor: Some(person),
        initiator: None,
        payload,
    }
}

/// The id in an address. What is none names no record.
fn parsed(id: &str) -> Result<Uuid, Response> {
    id.parse().map_err(|_| refusal::not_found())
}

/// What `work` gives, or 503 when the database does not give it in time.
async fn within<T>(work: impl Future<Output = Result<T, Unavailable>>) -> Result<T, Response> {
    let done = timeout(sign_in::LIMIT, work).await;
    done.unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| {
            tracing::warn!("the safeguards could not be used: {why}");
            sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
        })
}

/// The body of a request. Read only once the person is allowed to send it.
fn read<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, Response> {
    body.map(|Json(body)| body)
        .map_err(|rejection| sign_in::private((rejection.status(), "Not a safeguard.\n")))
}

/// The texts as they are stored, or 422 with the reason they cannot be.
fn checked(mut texts: Changes) -> Result<Changes, Response> {
    texts.title = texts.title.trim().to_string();
    let reason = if texts.title.is_empty() {
        "title_required"
    } else if texts.title.chars().count() > TITLE_LIMIT {
        "title_too_long"
    } else if texts.criteria.chars().count() > CRITERIA_LIMIT {
        "description_too_long"
    } else if texts.title.contains('\0') || texts.criteria.contains('\0') {
        // PostgreSQL stores no such character.
        "unreadable_text"
    } else {
        return Ok(texts);
    };
    let body = Json(json!({ "reason": reason }));
    Err(sign_in::private((StatusCode::UNPROCESSABLE_ENTITY, body)))
}
