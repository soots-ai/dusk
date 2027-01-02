//! The checks: a safeguard applied to a place, and what a person found when they checked it there,
//! under `/api/checks`. See docs/checks.md.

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
use time::OffsetDateTime;
use tokio::time::timeout;
use uuid::Uuid;

use super::{
    findings,
    inventory::PLACES,
    safeguards::{visible, Named, SAFEGUARD},
    Area, Server,
};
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

pub(super) const CHECK: RecordType = RecordType {
    name: "check",
    table: "safeguard_check",
};

/// The most characters the reason for an answer can have.
const WHY_LIMIT: usize = 10_000;
/// How many checks one answer of the list holds at most.
const PAGE: usize = 50;

/// Whether the safeguard is in place.
#[derive(Clone, Copy, PartialEq, Deserialize, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub(super) enum Presence {
    Unknown,
    Missing,
    Partial,
    Present,
    Inapplicable,
}

/// Whether the safeguard works.
#[derive(Clone, Copy, PartialEq, Deserialize, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub(super) enum Effect {
    Unknown,
    Untested,
    Ineffective,
    Partial,
    Effective,
}

/// What a check says about its safeguard, which follows from the two answers. An unknown never
/// counts as a pass.
#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Verdict {
    Effective,
    Unproven,
    Weak,
    Missing,
    Unknown,
    Inapplicable,
    Unchecked,
}

impl Verdict {
    pub(super) fn of(answers: Option<(Presence, Effect)>) -> Self {
        let Some((presence, effect)) = answers else {
            return Self::Unchecked;
        };
        match (presence, effect) {
            (Presence::Inapplicable, _) => Self::Inapplicable,
            (Presence::Unknown, Effect::Unknown) => Self::Unknown,
            (Presence::Missing, _) => Self::Missing,
            (Presence::Partial, _) | (_, Effect::Ineffective | Effect::Partial) => Self::Weak,
            (Presence::Present, Effect::Effective) => Self::Effective,
            (Presence::Present, _) => Self::Unproven,
            (Presence::Unknown, _) => Self::Unknown,
        }
    }
}

/// Where a safeguard is applied, as one person may be told.
#[derive(Clone, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Place {
    Organisation,
    /// A record of the inventory, by its name.
    Record(String),
    /// A record that the person may not view: nothing about it is told.
    Hidden,
}

/// What the latest check of a safeguard in one place says.
#[derive(Serialize)]
pub(super) struct Outcome {
    result: Verdict,
    place: Place,
}

/// A stored check, with the day it was checked in UTC.
#[derive(sqlx::FromRow)]
struct Stored {
    id: Uuid,
    safeguard_id: Uuid,
    place_id: Option<Uuid>,
    in_place: Option<Presence>,
    works: Option<Effect>,
    why: Option<String>,
    assessed_at: Option<OffsetDateTime>,
    assessed_by: Option<String>,
    assessed_on: Option<String>,
    applied_by: String,
    applied_on: String,
}

impl Stored {
    fn verdict(&self) -> Verdict {
        Verdict::of(self.in_place.zip(self.works))
    }
}

/// Every check, oldest first. A person is named by email address.
const STORED: &str = "SELECT c.id, c.safeguard_id, c.place_id, c.in_place, c.works, c.why, \
            c.assessed_at, assessor.email AS assessed_by, \
            to_char(c.assessed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS assessed_on, \
            applier.email AS applied_by, \
            to_char(c.applied_at AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS applied_on \
     FROM safeguard_check c \
     JOIN person applier ON applier.id = c.applied_by \
     LEFT JOIN person assessor ON assessor.id = c.assessed_by \
     WHERE $1::uuid IS NULL OR c.id = $1 \
     ORDER BY c.applied_at, c.id";

/// What `person` may be told of the checks.
struct Seen {
    /// Those that the person may view, of a safeguard that the person may view, oldest first.
    checks: Vec<Stored>,
    /// The titles of the safeguards that the person may view.
    safeguards: HashMap<Uuid, String>,
    /// The names of the places that the person may view.
    places: HashMap<Uuid, String>,
}

impl Seen {
    fn place(&self, id: Option<Uuid>) -> Place {
        match id {
            None => Place::Organisation,
            Some(id) => self
                .places
                .get(&id)
                .map_or(Place::Hidden, |name| Place::Record(name.clone())),
        }
    }

    fn title(&self, check: &Stored) -> String {
        self.safeguards
            .get(&check.safeguard_id)
            .cloned()
            .unwrap_or_default()
    }
}

async fn seen(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
) -> Result<Seen, Unavailable> {
    let may: HashSet<Uuid> = visible(guard, connection, person, &CHECK)
        .await?
        .into_iter()
        .map(|link| link.id)
        .collect();
    let safeguards: HashMap<Uuid, String> = visible(guard, connection, person, &SAFEGUARD)
        .await?
        .into_iter()
        .map(|link| (link.id, link.title))
        .collect();
    let places = places(guard, connection, person)
        .await?
        .into_iter()
        .map(|place| (place.id, place.title))
        .collect();
    let mut checks: Vec<Stored> = sqlx::query_as(STORED)
        .bind(None::<Uuid>)
        .fetch_all(connection)
        .await?;
    checks.retain(|check| may.contains(&check.id) && safeguards.contains_key(&check.safeguard_id));
    Ok(Seen {
        checks,
        safeguards,
        places,
    })
}

/// The records of the inventory that `person` may view, oldest first.
pub(super) async fn places(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
) -> Result<Vec<Named>, Unavailable> {
    let mut places = Vec::new();
    for record_type in PLACES {
        places.extend(visible(guard, connection, person, record_type).await?);
    }
    // Ids are made in the order of time.
    places.sort_by_key(|link| link.id);
    Ok(places.into_iter().map(Named::from).collect())
}

/// For each safeguard that has been checked: what the latest check that `person` may view says,
/// for each place. A check that waits for its answers says nothing and hides nothing.
pub(super) async fn outcomes(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
) -> Result<HashMap<Uuid, Vec<Outcome>>, Unavailable> {
    let seen = seen(guard, connection, person).await?;
    let mut checked: Vec<&Stored> = seen
        .checks
        .iter()
        .filter(|check| check.assessed_at.is_some())
        .collect();
    // Newest first, so that the first one of a safeguard and a place counts.
    checked.sort_by_key(|check| std::cmp::Reverse((check.assessed_at, check.id)));
    let mut taken = HashSet::new();
    checked.retain(|check| taken.insert((check.safeguard_id, check.place_id)));
    // The whole organisation first, then the places in the order in which they were added.
    checked.sort_by_key(|check| check.place_id);
    let mut outcomes: HashMap<Uuid, Vec<Outcome>> = HashMap::new();
    for check in checked {
        outcomes
            .entry(check.safeguard_id)
            .or_default()
            .push(Outcome {
                result: check.verdict(),
                place: seen.place(check.place_id),
            });
    }
    Ok(outcomes)
}

/// Whether a check has its answers.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Progress {
    Complete,
    Open,
}

/// What a request for the list asks.
#[derive(Deserialize)]
struct Wanted {
    /// A part of the safeguard's title, whatever the letter case. No sign in it means anything
    /// else.
    #[serde(default)]
    search: String,
    result: Option<Verdict>,
    state: Option<Progress>,
    /// The number of checks before the part that is asked for.
    #[serde(default)]
    from: usize,
}

/// A check as the list shows it.
#[derive(Serialize)]
struct Row {
    id: Uuid,
    safeguard: String,
    place: Place,
    in_place: Option<Presence>,
    works: Option<Effect>,
    /// The day in UTC, as `YYYY-MM-DD`.
    checked_on: Option<String>,
    result: Verdict,
}

/// A part of the list, and how many checks there are. Only checks that the person may view are in
/// it and are counted.
#[derive(Serialize)]
struct Listed {
    items: Vec<Row>,
    /// How many checks match the search and the filters.
    matched: usize,
    /// How many checks there are.
    total: usize,
}

/// One check as it is opened.
#[derive(Serialize)]
struct Check {
    id: Uuid,
    safeguard: Named,
    /// What would show that the safeguard is in place and works.
    criteria: String,
    place: Place,
    result: Verdict,
    /// Nothing while the safeguard has not been checked.
    answers: Option<Answers>,
    applied_by: String,
    applied_on: String,
    /// The finding of this check, when it has one that the person may view.
    finding: Option<Uuid>,
}

#[derive(Serialize)]
struct Answers {
    in_place: Presence,
    works: Effect,
    why: String,
    checked_by: String,
    checked_on: String,
}

/// What the form that applies a safeguard offers.
#[derive(Serialize)]
struct Choices {
    safeguards: Vec<Named>,
    places: Vec<Named>,
}

/// A safeguard to apply. Without a place it applies to the whole organisation.
#[derive(Deserialize)]
struct Application {
    safeguard: Uuid,
    #[serde(default)]
    place: Option<Uuid>,
}

/// What a person found.
#[derive(Deserialize)]
struct Finding {
    in_place: Presence,
    works: Effect,
    #[serde(default)]
    why: String,
}

/// Why a safeguard was not applied.
enum Unapplied {
    Safeguard,
    Place,
}

fn routes(server: &Server) -> Router {
    Router::new()
        .route("/api/checks", get(list).post(apply))
        .route("/api/checks/choices", get(choices))
        .route("/api/checks/{id}", get(open))
        .route("/api/checks/{id}/result", put(assess))
        .with_state(Guard::shipped(Arc::clone(&server.sign_in)))
}

/// `GET /api/checks`: the checks that the person may view, oldest first, searched and filtered as
/// the query asks, at most [`PAGE`] of them from `from` on.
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
        let seen = seen(&guard, &mut connection, person.id).await?;
        let _ = connection.close().await;
        let search = wanted.search.to_lowercase();
        let matching: Vec<&Stored> = seen
            .checks
            .iter()
            .filter(|check| seen.title(check).to_lowercase().contains(&search))
            .filter(|check| wanted.result.is_none_or(|result| check.verdict() == result))
            .filter(|check| match wanted.state {
                None => true,
                Some(Progress::Complete) => check.assessed_at.is_some(),
                Some(Progress::Open) => check.assessed_at.is_none(),
            })
            .collect();
        let items = matching
            .iter()
            .skip(wanted.from)
            .take(PAGE)
            .map(|check| Row {
                id: check.id,
                safeguard: seen.title(check),
                place: seen.place(check.place_id),
                in_place: check.in_place,
                works: check.works,
                checked_on: check.assessed_on.clone(),
                result: check.verdict(),
            })
            .collect();
        Ok(Listed {
            items,
            matched: matching.len(),
            total: seen.checks.len(),
        })
    })
    .await?;
    Ok(sign_in::private(Json(listed)))
}

/// `GET /api/checks/choices`: the safeguards and places that a safeguard can be applied to.
async fn choices(State(guard): State<Guard>, jar: CookieJar) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "edit_records").await?;
    let choices = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let safeguards = visible(&guard, &mut connection, person.id, &SAFEGUARD).await?;
        let places = places(&guard, &mut connection, person.id).await?;
        let _ = connection.close().await;
        Ok(Choices {
            safeguards: safeguards.into_iter().map(Named::from).collect(),
            places,
        })
    })
    .await?;
    Ok(sign_in::private(Json(choices)))
}

/// `POST /api/checks`: applies a safeguard, which makes a check that waits for its answers,
/// registers it and records the security event.
async fn apply(
    State(guard): State<Guard>,
    jar: CookieJar,
    body: Result<Json<Application>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "edit_records").await?;
    let Application { safeguard, place } = read(body)?;
    let id = Uuid::now_v7();
    let applied = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        // A record that is hidden from the person is answered as one that does not exist.
        if !known(&guard, &mut connection, person.id, &SAFEGUARD, safeguard).await? {
            return Ok(Err(Unapplied::Safeguard));
        }
        if let Some(place) = place {
            let mut found = false;
            for record_type in PLACES {
                found |= known(&guard, &mut connection, person.id, record_type, place).await?;
            }
            if !found {
                return Ok(Err(Unapplied::Place));
            }
        }
        let mut transaction = connection.begin().await?;
        sqlx::query(
            "INSERT INTO safeguard_check (id, safeguard_id, place_id, applied_by) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(safeguard)
        .bind(place)
        .bind(person.id)
        .execute(&mut *transaction)
        .await?;
        let registration = Registration {
            record: RecordRef::new(CHECK.name, id),
            workspace: WORKSPACE,
            parent: None,
            owner: person.id,
            attributes: Default::default(),
        };
        registry::register(&mut transaction, &registration)
            .await
            .map_err(|_| Unavailable("the check could not be registered"))?;
        let applied = event(security_events::CHECK_APPLIED, person.id, id, safeguard);
        security_events::write(&mut transaction, applied).await?;
        transaction.commit().await?;
        let check = check(&guard, &mut connection, person.id, id).await?;
        let _ = connection.close().await;
        Ok(Ok(check))
    })
    .await?;
    match applied {
        Ok(Some(check)) => Ok(sign_in::private((StatusCode::CREATED, Json(check)))),
        Ok(None) => Err(refusal::not_found()),
        Err(Unapplied::Safeguard) => Err(unprocessable("safeguard_unknown")),
        Err(Unapplied::Place) => Err(unprocessable("place_unknown")),
    }
}

/// `GET /api/checks/{id}`: one check.
async fn open(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id: Uuid = id.parse().map_err(|_| refusal::not_found())?;
    guard
        .require_on_record(person.id, &CHECK, id, "view")
        .await?;
    let check = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        let check = check(&guard, &mut connection, person.id, id).await?;
        let _ = connection.close().await;
        Ok(check)
    })
    .await?;
    match check {
        Some(check) => Ok(sign_in::private(Json(check))),
        None => Err(refusal::not_found()),
    }
}

/// `PUT /api/checks/{id}/result`: saves what the person found, once, with the person and the
/// time, and records the security event.
async fn assess(
    State(guard): State<Guard>,
    Path(id): Path<String>,
    jar: CookieJar,
    body: Result<Json<Finding>, JsonRejection>,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let id: Uuid = id.parse().map_err(|_| refusal::not_found())?;
    guard
        .require_on_record(person.id, &CHECK, id, "edit_records")
        .await?;
    let finding = checked(read(body)?)?;
    let assessed = within(async {
        let (_turn, mut connection) = guard.sign_in.connect().await?;
        // The check of a safeguard that is hidden from the person does not exist for them.
        let Some(before) = check(&guard, &mut connection, person.id, id).await? else {
            return Ok(None);
        };
        let mut transaction = connection.begin().await?;
        // Of two that save at once, the second waits here and then changes nothing.
        let saved = sqlx::query(
            "UPDATE safeguard_check \
             SET in_place = $2, works = $3, why = $4, assessed_by = $5, assessed_at = now() \
             WHERE id = $1 AND assessed_at IS NULL",
        )
        .bind(id)
        .bind(finding.in_place)
        .bind(finding.works)
        .bind(&finding.why)
        .bind(person.id)
        .execute(&mut *transaction)
        .await?
        .rows_affected()
            == 1;
        if !saved {
            return Ok(Some(Err(())));
        }
        let assessed = event(
            security_events::CHECK_ASSESSED,
            person.id,
            id,
            before.safeguard.id,
        );
        security_events::write(&mut transaction, assessed).await?;
        let result = Verdict::of(Some((finding.in_place, finding.works)));
        findings::raise(&mut transaction, id, result, person.id).await?;
        transaction.commit().await?;
        let after = check(&guard, &mut connection, person.id, id).await?;
        let _ = connection.close().await;
        Ok(after.map(Ok))
    })
    .await?;
    match assessed {
        Some(Ok(check)) => Ok(sign_in::private(Json(check))),
        Some(Err(())) => {
            let body = Json(json!({ "reason": "already_checked" }));
            Err(sign_in::private((StatusCode::CONFLICT, body)))
        }
        None => Err(refusal::not_found()),
    }
}

/// The check as `person` sees it, or nothing when the person may not view its safeguard. The
/// caller has asked whether the person may view the check.
async fn check(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
    id: Uuid,
) -> Result<Option<Check>, Unavailable> {
    let stored: Stored = sqlx::query_as(STORED)
        .bind(Some(id))
        .fetch_one(&mut *connection)
        .await?;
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
    let criteria = sqlx::query_scalar("SELECT criteria FROM safeguard WHERE id = $1")
        .bind(safeguard.id)
        .fetch_one(&mut *connection)
        .await?;
    let place = match stored.place_id {
        None => Place::Organisation,
        Some(place) => places(guard, connection, person)
            .await?
            .into_iter()
            .find(|named| named.id == place)
            .map_or(Place::Hidden, |named| Place::Record(named.title)),
    };
    let result = stored.verdict();
    let answers = match (stored.in_place, stored.works) {
        (Some(in_place), Some(works)) => Some(Answers {
            in_place,
            works,
            why: stored.why.unwrap_or_default(),
            checked_by: stored.assessed_by.unwrap_or_default(),
            checked_on: stored.assessed_on.unwrap_or_default(),
        }),
        _ => None,
    };
    let finding = findings::of_check(guard, connection, person, id).await?;
    Ok(Some(Check {
        id,
        safeguard: Named::from(safeguard),
        criteria,
        place,
        result,
        answers,
        applied_by: stored.applied_by,
        applied_on: stored.applied_on,
        finding,
    }))
}

/// Whether there is a record of this type with this id that `person` may view.
pub(super) async fn known(
    guard: &Guard,
    connection: &mut PgConnection,
    person: Uuid,
    record_type: &RecordType,
    id: Uuid,
) -> Result<bool, Unavailable> {
    let link = registry::resolve(connection, &guard.authorization, person, record_type, id)
        .await
        .map_err(|_| Unavailable("the record could not be read"))?;
    Ok(link.is_some())
}

/// The event holds ids and none of the texts: rows of the chain cannot be erased.
fn event(action: &'static str, person: Uuid, check: Uuid, safeguard: Uuid) -> Event {
    Event {
        action,
        actor: Some(person),
        initiator: None,
        payload: json!({ "check": check, "safeguard": safeguard }),
    }
}

/// What `work` gives, or 503 when the database does not give it in time.
async fn within<T>(work: impl Future<Output = Result<T, Unavailable>>) -> Result<T, Response> {
    let done = timeout(sign_in::LIMIT, work).await;
    done.unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| {
            tracing::warn!("the checks could not be used: {why}");
            sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
        })
}

/// The body of a request. Read only once the person is allowed to send it.
fn read<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, Response> {
    body.map(|Json(body)| body)
        .map_err(|rejection| sign_in::private((rejection.status(), "Not a check.\n")))
}

fn unprocessable(reason: &str) -> Response {
    let body = Json(json!({ "reason": reason }));
    sign_in::private((StatusCode::UNPROCESSABLE_ENTITY, body))
}

/// The finding as it is stored, or 422 with the reason it cannot be.
fn checked(mut finding: Finding) -> Result<Finding, Response> {
    finding.why = finding.why.trim().to_string();
    let reason = if finding.in_place == Presence::Inapplicable && finding.why.is_empty() {
        "why_required"
    } else if finding.why.chars().count() > WHY_LIMIT {
        "why_too_long"
    } else if finding.why.contains('\0') {
        // PostgreSQL stores no such character.
        "unreadable_text"
    } else {
        return Ok(finding);
    };
    Err(unprocessable(reason))
}
