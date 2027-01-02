//! The risk register: what could happen, how likely it is and how bad it would be, under
//! `/api/risks`. See docs/risks.md.

use std::{cmp::Ordering, collections::HashSet, future::Future, sync::Arc};

use axum::{
    extract::{
        rejection::{JsonRejection, QueryRejection},
        Path, Query, State,
    },
    http::StatusCode,
    response::Response,
    routing::get,
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use tokio::time::timeout;
use uuid::Uuid;

use super::{Area, Server};
use crate::{
    refusal::{self, Guard},
    registry::{self, RecordRef, RecordType, Registration, WORKSPACE},
    security_events::{self, Event},
    sign_in::{self, Unavailable},
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

pub(super) const RISK: RecordType = RecordType {
    name: "risk",
    table: "risk",
};
/// What a risk can be added from: a supplier in the inventory.
const SUPPLIER: RecordType = RecordType {
    name: "third_party",
    table: "inventory_record",
};

/// The most characters a title and a description can have.
const TITLE_LIMIT: usize = 200;
const DESCRIPTION_LIMIT: usize = 10_000;
/// How many risks one answer of the list holds at most.
const PAGE: usize = 50;

/// The order of the variants is the order of the scale.
#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
enum Likelihood {
    Unknown,
    Unlikely,
    Possible,
    Likely,
}

/// The order of the variants is the order of the scale.
#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
enum Impact {
    Unknown,
    Minor,
    Serious,
    Severe,
}

/// What a person fills in.
#[derive(Deserialize)]
struct Fields {
    title: String,
    #[serde(default)]
    description: String,
    likelihood: Likelihood,
    impact: Impact,
}

/// A new risk.
#[derive(Deserialize)]
struct New {
    #[serde(flatten)]
    fields: Fields,
    /// The supplier it is added from.
    #[serde(default)]
    source: Option<Uuid>,
}

/// What the list can be sorted by.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Column {
    Title,
    Likelihood,
    Impact,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Order {
    Asc,
    Desc,
}

/// What a request for the list asks. Without `sort` the oldest risk comes first.
#[derive(Deserialize)]
struct Wanted {
    /// A part of the title, whatever the letter case. No sign in it means anything else.
    #[serde(default)]
    search: String,
    sort: Option<Column>,
    order: Option<Order>,
    /// The number of risks before the part that is asked for.
    #[serde(default)]
    from: usize,
}

impl Wanted {
    /// The risks of `rows`, which come oldest first, that are asked for, in their order.
    fn apply(&self, mut rows: Vec<Row>) -> Vec<Row> {
        let search = self.search.to_lowercase();
        rows.retain(|row| row.title.to_lowercase().contains(&search));
        if let Some(column) = self.sort {
            rows.sort_by(|a, b| {
                let order = match column {
                    Column::Title => Ordering::Equal,
                    Column::Likelihood => a.likelihood.cmp(&b.likelihood),
                    Column::Impact => a.impact.cmp(&b.impact),
                };
                // The title and then the id decide, so that parts do not repeat or miss one.
                order.then_with(|| {
                    (a.title.to_lowercase(), a.id).cmp(&(b.title.to_lowercase(), b.id))
                })
            });
            if matches!(self.order, Some(Order::Desc)) {
                rows.reverse();
            }
        }
        rows
    }
}

/// A risk as the list shows it.
#[derive(Serialize, sqlx::FromRow)]
struct Row {
    id: Uuid,
    title: String,
    likelihood: Likelihood,
    impact: Impact,
}

/// A part of the list, and how many risks there are. Only risks that the person may view are in
/// it and are counted.
#[derive(Serialize)]
struct Listed {
    items: Vec<Row>,
    /// How many risks match the search.
    matched: usize,
    /// How many risks there are, whatever the search.
    total: usize,
}

/// One risk as it is opened. A person is named by email address.
#[derive(Serialize)]
struct Risk {
    #[serde(flatten)]
    stored: Stored,
    /// The supplier it was added from. Left out for a person who may not see that supplier.
    source: Option<Source>,
}

#[derive(Serialize, sqlx::FromRow)]
struct Stored {
    id: Uuid,
    title: String,
    description: String,
    likelihood: Likelihood,
    impact: Impact,
    #[serde(skip)]
    source_id: Option<Uuid>,
    created_by: String,
    /// The day in UTC, as `YYYY-MM-DD`.
    created_on: String,
    changed_by: String,
    changed_on: String,
}

#[derive(Serialize)]
struct Source {
    id: Uuid,
    name: String,
}

const ONE: &str = "SELECT risk.id, risk.title, risk.description, risk.likelihood, risk.impact, \
            risk.source_id, creator.email AS created_by, \
            to_char(risk.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS created_on, \
            changer.email AS changed_by, \
            to_char(risk.changed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS changed_on \
     FROM risk \
     JOIN person creator ON creator.id = risk.created_by \
     JOIN person changer ON changer.id = risk.changed_by \
     WHERE risk.id = $1";

fn routes(server: &Server) -> Router {
    Router::new()
        .route("/api/risks", get(list).post(add))
        .route("/api/risks/{id}", get(open).put(edit))
        .with_state(Guard::shipped(Arc::clone(&server.sign_in)))
}

/// `GET /api/risks`: the risks that the person may view, searched and sorted as the query asks,
/// at most [`PAGE`] of them from `from` on.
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
    let rows = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let links = registry::list(
            &mut connection,
            &guard.authorization,
            person.id,
            &RISK,
            WORKSPACE,
        )
        .await
        .map_err(|_| Unavailable("the risks could not be read"))?;
        let visible: HashSet<Uuid> = links.into_iter().map(|link| link.id).collect();
        let mut rows: Vec<Row> = sqlx::query_as(
            "SELECT id, title, likelihood, impact FROM risk ORDER BY created_at, id",
        )
        .fetch_all(&mut connection)
        .await?;
        rows.retain(|row| visible.contains(&row.id));
        let _ = connection.close().await;
        Ok(rows)
    })
    .await?;
    let total = rows.len();
    let rows = wanted.apply(rows);
    let listed = Listed {
        matched: rows.len(),
        items: rows.into_iter().skip(wanted.from).take(PAGE).collect(),
        total,
    };
    Ok(sign_in::private(Json(listed)))
}

/// `POST /api/risks`: adds a risk, registers it and records the security event.
async fn add(
    State(guard): State<Guard>,
    jar: CookieJar,
    body: Result<Json<New>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "edit_records").await?;
    let New { fields, source } = read(body)?;
    let fields = checked(fields)?;
    let id = Uuid::now_v7();
    let risk = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        // A supplier that is hidden from the person is answered as one that does not exist.
        if let Some(source) = source {
            if supplier(&guard, &mut connection, person.id, source)
                .await?
                .is_none()
            {
                let _ = connection.close().await;
                return Ok(None);
            }
        }
        let mut transaction = connection.begin().await?;
        sqlx::query(
            "INSERT INTO risk \
                 (id, title, description, likelihood, impact, source_id, created_by, changed_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $7)",
        )
        .bind(id)
        .bind(&fields.title)
        .bind(&fields.description)
        .bind(fields.likelihood)
        .bind(fields.impact)
        .bind(source)
        .bind(person.id)
        .execute(&mut *transaction)
        .await?;
        let registration = Registration {
            record: RecordRef::new(RISK.name, id),
            workspace: WORKSPACE,
            parent: None,
            owner: person.id,
            attributes: Default::default(),
        };
        registry::register(&mut transaction, &registration)
            .await
            .map_err(|_| Unavailable("the risk could not be registered"))?;
        security_events::write(
            &mut transaction,
            event(security_events::RISK_ADDED, person.id, id),
        )
        .await?;
        transaction.commit().await?;
        let risk = risk(&guard, &mut connection, person.id, id).await?;
        let _ = connection.close().await;
        Ok(Some(risk))
    })
    .await?;
    match risk {
        Some(risk) => Ok(sign_in::private((StatusCode::CREATED, Json(risk)))),
        None => Err(unprocessable("source_unknown")),
    }
}

/// `GET /api/risks/{id}`: one risk.
async fn open(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id: Uuid = id.parse().map_err(|_| refusal::not_found())?;
    guard
        .require_on_record(person.id, &RISK, id, "view")
        .await?;
    let risk = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let risk = risk(&guard, &mut connection, person.id, id).await?;
        let _ = connection.close().await;
        Ok(risk)
    })
    .await?;
    Ok(sign_in::private(Json(risk)))
}

/// `PUT /api/risks/{id}`: changes what was filled in. The source stays.
async fn edit(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
    body: Result<Json<Fields>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id: Uuid = id.parse().map_err(|_| refusal::not_found())?;
    guard
        .require_on_record(person.id, &RISK, id, "edit_records")
        .await?;
    let fields = checked(read(body)?)?;
    let risk = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let mut transaction = connection.begin().await?;
        let changed = sqlx::query(
            "UPDATE risk SET title = $2, description = $3, likelihood = $4, impact = $5, \
                 changed_by = $6, changed_at = now() \
             WHERE id = $1 AND (title, description, likelihood, impact) \
                 IS DISTINCT FROM ($2, $3, $4, $5)",
        )
        .bind(id)
        .bind(&fields.title)
        .bind(&fields.description)
        .bind(fields.likelihood)
        .bind(fields.impact)
        .bind(person.id)
        .execute(&mut *transaction)
        .await?
        .rows_affected()
            == 1;
        // Saving what is there already changes nothing, and is no event.
        if changed {
            security_events::write(
                &mut transaction,
                event(security_events::RISK_CHANGED, person.id, id),
            )
            .await?;
        }
        transaction.commit().await?;
        let risk = risk(&guard, &mut connection, person.id, id).await?;
        let _ = connection.close().await;
        Ok(risk)
    })
    .await?;
    Ok(sign_in::private(Json(risk)))
}

/// The event holds the risk's id and none of its texts: rows of the chain cannot be erased.
fn event(action: &'static str, person: Uuid, risk: Uuid) -> Event {
    Event {
        action,
        actor: Some(person),
        initiator: None,
        payload: json!({ "risk": risk }),
    }
}

/// The supplier with this id, when there is one and `person` may view it.
async fn supplier(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
    id: Uuid,
) -> Result<Option<Source>, Unavailable> {
    let link = registry::resolve(connection, &guard.authorization, person, &SUPPLIER, id)
        .await
        .map_err(|_| Unavailable("the supplier could not be read"))?;
    Ok(link.map(|link| Source {
        id: link.id,
        name: link.title,
    }))
}

/// The risk as `person` sees it.
async fn risk(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
    id: Uuid,
) -> Result<Risk, Unavailable> {
    let stored: Stored = sqlx::query_as(AssertSqlSafe(ONE))
        .bind(id)
        .fetch_one(&mut *connection)
        .await?;
    let source = match stored.source_id {
        Some(source) => supplier(guard, connection, person, source).await?,
        None => None,
    };
    Ok(Risk { stored, source })
}

/// What `work` gives, or 503 when the database does not give it in time.
async fn within<T>(work: impl Future<Output = Result<T, Unavailable>>) -> Result<T, Response> {
    let done = timeout(sign_in::LIMIT, work).await;
    done.unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| {
            tracing::warn!("the risk register could not be used: {why}");
            sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
        })
}

/// The body of a request. Read only once the person is allowed to send it.
fn read<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, Response> {
    body.map(|Json(body)| body)
        .map_err(|rejection| sign_in::private((rejection.status(), "Not a risk.\n")))
}

fn unprocessable(reason: &str) -> Response {
    let body = Json(json!({ "reason": reason }));
    sign_in::private((StatusCode::UNPROCESSABLE_ENTITY, body))
}

/// The fields as they are stored, or 422 with the reason they cannot be.
fn checked(mut fields: Fields) -> Result<Fields, Response> {
    fields.title = fields.title.trim().to_string();
    let reason = if fields.title.is_empty() {
        "title_required"
    } else if fields.title.chars().count() > TITLE_LIMIT {
        "title_too_long"
    } else if fields.description.chars().count() > DESCRIPTION_LIMIT {
        "description_too_long"
    } else if fields.title.contains('\0') || fields.description.contains('\0') {
        // PostgreSQL stores no such character.
        "unreadable_text"
    } else {
        return Ok(fields);
    };
    Err(unprocessable(reason))
}
