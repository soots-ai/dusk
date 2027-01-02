//! The security events, for a person with `read_security_events`: `GET /api/security-events`
//! searches, filters and sorts the list, and `POST /api/security-events/verify` checks the whole
//! chain. Nothing here changes an event; a check adds one. See docs/security-events.md.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, LazyLock},
    time::Duration,
};

use axum::{
    extract::{RawQuery, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use serde::Serialize;
use serde_json::Value;
use sqlx::{Connection, PgConnection};
use time::{macros::format_description, Date, OffsetDateTime, UtcOffset};
use tokio::time::timeout;
use url::form_urlencoded;
use uuid::Uuid;

use super::{Area, Server};
use crate::{
    refusal::Guard,
    security_events::{self, Event, Verdict},
    session,
    sign_in::{self, SignIn, Unavailable},
    sign_out,
};

pub const AREA: Area = Area {
    routes: |server: &Server| router(Guard::shipped(Arc::clone(&server.sign_in))),
    ..Area::EMPTY
};

/// The action that a refusal is shown and filtered as, whichever capability was missing.
const DENIED: &str = "denied";
/// How many characters of a hash the list shows.
const HASH_SHOWN: usize = 8;

/// How long one check of the whole chain may take.
const VERIFY_LIMIT: Duration = Duration::from_secs(5 * 60);

/// The words of the web client's list, which the search and the sort go by.
struct Words(BTreeMap<String, String>);

impl Words {
    fn new(file: &str) -> Self {
        // A file that cannot be read gives no words. The repository's tests refuse such a file.
        Self(serde_json::from_str(file).unwrap_or_default())
    }

    /// The words of `language`, which is `en` unless it is `nl`.
    fn of(language: &str) -> &'static Self {
        static ENGLISH: LazyLock<Words> = LazyLock::new(|| {
            Words::new(include_str!(
                "../../../client/locales/security_events/en.json"
            ))
        });
        static DUTCH: LazyLock<Words> = LazyLock::new(|| {
            Words::new(include_str!(
                "../../../client/locales/security_events/nl.json"
            ))
        });
        match language {
            "nl" => &DUTCH,
            _ => &ENGLISH,
        }
    }

    fn get(&self, key: &str) -> String {
        self.0.get(key).cloned().unwrap_or_default()
    }

    /// The words for an action or a capability. A key without a text reads as its own words.
    fn plain(&self, kind: &str, key: &str) -> String {
        let text = self.0.get(&format!("events.{kind}.{key}"));
        text.cloned().unwrap_or_else(|| {
            let spaced = key.replace(['.', '_'], " ");
            let mut letters = spaced.chars();
            let first = letters.next().map(char::to_uppercase);
            first.into_iter().flatten().chain(letters).collect()
        })
    }
}

/// An event as the list shows it. The client puts keys into words.
#[derive(Clone, Debug, Serialize)]
struct Entry {
    /// The day and the time in UTC, as `YYYY-MM-DD HH:MM`.
    when: String,
    /// The acting person's email address.
    who: Option<String>,
    /// Nobody acted: nobody is signed in on the server's console.
    console: bool,
    /// The action key, or [`DENIED`].
    action: String,
    /// The key of the capability that a refused person lacked.
    capability: Option<String>,
    detail: String,
    hash: String,
    #[serde(skip)]
    at: OffsetDateTime,
    #[serde(skip)]
    sequence: i64,
}

impl Entry {
    fn who_text(&self, words: &Words) -> String {
        match &self.who {
            Some(who) => who.clone(),
            None if self.console => words.get("events.who.console"),
            None => words.get("events.who.unknown"),
        }
    }

    fn detail_text(&self, words: &Words) -> String {
        let capability = self.capability.as_deref();
        let capability = capability.map(|key| words.plain("capability", key));
        let parts: Vec<String> = capability
            .into_iter()
            .chain(Some(self.detail.clone()).filter(|detail| !detail.is_empty()))
            .collect();
        parts.join(", ")
    }

    /// The cells of the row, in the order of the columns.
    fn cells(&self, words: &Words) -> [String; 5] {
        [
            self.when.clone(),
            self.who_text(words),
            words.plain("action", &self.action),
            self.detail_text(words),
            self.hash.clone(),
        ]
    }
}

/// What to show of the payload: its values. A refusal's outcome is its action, and a changed
/// value shows as the old and the new one, after the person it is about if there is one.
/// `addresses` holds the email address behind each id of an account, invitation or person.
fn detail(payload: Value, addresses: &HashMap<String, String>) -> (bool, String) {
    let text = |value: Value| match value {
        Value::String(text) => text,
        other => other.to_string(),
    };
    let Value::Object(mut fields) = payload else {
        return (false, text(payload));
    };
    if let (2, Some(old), Some(new)) = (fields.len(), fields.get("old"), fields.get("new")) {
        return (
            false,
            format!("{} → {}", text(old.clone()), text(new.clone())),
        );
    }
    if let (3, Some(person), Some(old), Some(new)) = (
        fields.len(),
        fields.get("person"),
        fields.get("old"),
        fields.get("new"),
    ) {
        let person = text(person.clone());
        let person = addresses.get(&person).cloned().unwrap_or(person);
        // A person who joined without a role had none.
        let old = match old {
            Value::Null => "–".to_string(),
            old => text(old.clone()),
        };
        return (false, format!("{person}, {old} → {}", text(new.clone())));
    }
    // What one person owned went to another.
    if let (2, Some(person), Some(to)) = (fields.len(), fields.get("person"), fields.get("to")) {
        let address = |value: &Value| {
            let value = text(value.clone());
            addresses.get(&value).cloned().unwrap_or(value)
        };
        return (false, format!("{} → {}", address(person), address(to)));
    }
    // Someone who was suspended, restored or removed.
    if let (1, Some(person)) = (fields.len(), fields.get("person")) {
        let person = text(person.clone());
        return (false, addresses.get(&person).cloned().unwrap_or(person));
    }
    let denied = fields.get("outcome").and_then(Value::as_str) == Some("denied");
    if denied {
        fields.remove("outcome");
    }
    let values: Vec<String> = fields
        .into_iter()
        .map(|(name, value)| {
            let value = text(value);
            // An invitation names itself or the account, whose address says more to a reader.
            match addresses.get(&value) {
                Some(email) if name == "account" || name == "invitation" => email.clone(),
                _ => value,
            }
        })
        .collect();
    (denied, values.join(", "))
}

#[derive(sqlx::FromRow)]
struct Stored {
    sequence: i64,
    occurred_at: OffsetDateTime,
    has_actor: bool,
    email: Option<String>,
    action: String,
    content: Option<String>,
    hash: Vec<u8>,
}

/// Every event, newest first.
async fn read(connection: &mut PgConnection) -> Result<Vec<Entry>, sqlx::Error> {
    let addresses: HashMap<String, String> = sqlx::query_as(
        "SELECT account, email FROM invitation WHERE account IS NOT NULL \
         UNION ALL SELECT id::text, email FROM invitation \
         UNION ALL SELECT id::text, email FROM person",
    )
    .fetch_all(&mut *connection)
    .await?
    .into_iter()
    .collect();
    let stored: Vec<Stored> = sqlx::query_as(
        "SELECT e.sequence, e.occurred_at, e.actor_id IS NOT NULL AS has_actor, p.email, \
         e.action, c.content, e.hash \
         FROM security_event e \
         LEFT JOIN security_event_payload c ON c.sequence = e.sequence \
         LEFT JOIN person p ON p.id = e.actor_id \
         ORDER BY e.occurred_at DESC, e.sequence DESC",
    )
    .fetch_all(connection)
    .await?;
    Ok(stored
        .into_iter()
        .map(|stored| entry(stored, &addresses))
        .collect())
}

fn entry(stored: Stored, addresses: &HashMap<String, String>) -> Entry {
    let content = stored.content.unwrap_or_default();
    let payload = serde_json::from_str(&content).unwrap_or(Value::String(content));
    let (denied, detail) = detail(payload, addresses);
    let (action, capability) = match denied {
        true => (DENIED.to_string(), Some(stored.action)),
        false => (stored.action, None),
    };
    let at = stored.occurred_at.to_offset(UtcOffset::UTC);
    let mut hash = session::hex(&stored.hash);
    hash.truncate(HASH_SHOWN);
    Entry {
        when: format!(
            "{} {:02}:{:02}",
            day(at.date()),
            at.time().hour(),
            at.time().minute()
        ),
        who: stored.email,
        console: !stored.has_actor,
        action,
        capability,
        detail,
        hash,
        at,
        sequence: stored.sequence,
    }
}

fn day(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Column {
    When,
    Who,
    Action,
    Detail,
    Hash,
}

/// What a request asks for. A parameter that is not given narrows nothing.
struct Wanted {
    search: String,
    person: Option<String>,
    action: Option<String>,
    from: Option<Date>,
    to: Option<Date>,
    sort: Column,
    descending: bool,
    words: &'static Words,
}

impl Wanted {
    /// Reads the parameters of a query. `Err` says which one cannot be used.
    fn parse(query: &str) -> Result<Self, &'static str> {
        let given: HashMap<_, _> = form_urlencoded::parse(query.as_bytes())
            .filter(|(_, value)| !value.is_empty())
            .collect();
        let value = |name: &str| given.get(name).map(|value| value.to_string());
        let date = |name: &str| {
            let format = format_description!("[year]-[month]-[day]");
            value(name)
                .map(|text| Date::parse(&text, format))
                .transpose()
                .map_err(|_| "from and to are dates such as 2026-03-14.\n")
        };
        let sort = match value("sort").as_deref() {
            None | Some("when") => Column::When,
            Some("who") => Column::Who,
            Some("action") => Column::Action,
            Some("detail") => Column::Detail,
            Some("hash") => Column::Hash,
            Some(_) => return Err("sort is when, who, action, detail or hash.\n"),
        };
        let descending = match value("order").as_deref() {
            // The newest event comes first unless asked otherwise.
            None => !given.contains_key("sort"),
            Some("asc") => false,
            Some("desc") => true,
            Some(_) => return Err("order is asc or desc.\n"),
        };
        Ok(Self {
            search: value("search").unwrap_or_default().to_lowercase(),
            person: value("person"),
            action: value("action"),
            from: date("from")?,
            to: date("to")?,
            sort,
            descending,
            words: Words::of(value("lang").as_deref().unwrap_or_default()),
        })
    }

    fn matches(&self, entry: &Entry) -> bool {
        let date = entry.at.date();
        self.person
            .as_ref()
            .is_none_or(|person| entry.who.as_ref() == Some(person))
            && self.action.as_ref().is_none_or(|key| *key == entry.action)
            && self.from.is_none_or(|from| date >= from)
            && self.to.is_none_or(|to| date <= to)
            && (self.search.is_empty()
                || entry
                    .cells(self.words)
                    .join(" ")
                    .to_lowercase()
                    .contains(&self.search))
    }

    /// Sorts `events`, which come newest first. Equal texts stay so, in both directions.
    fn sort(&self, events: &mut [Entry]) {
        let text = |entry: &Entry| {
            let cells = entry.cells(self.words);
            cells[self.sort as usize].to_lowercase()
        };
        events.sort_by(|a, b| {
            let order = match self.sort {
                Column::When => (a.at, a.sequence).cmp(&(b.at, b.sequence)),
                _ => text(a).cmp(&text(b)),
            };
            if self.descending {
                order.reverse()
            } else {
                order
            }
        });
    }
}

/// The answer: the events asked for, and what the list can be filtered by.
#[derive(Serialize)]
struct Listed {
    events: Vec<Entry>,
    /// How many events there are in all.
    total: usize,
    /// The email addresses of those who acted.
    people: Vec<String>,
    /// The action keys that occur, in the order of their words.
    actions: Vec<String>,
}

fn list_of(all: Vec<Entry>, wanted: &Wanted) -> Listed {
    let total = all.len();
    let people: BTreeSet<String> = all.iter().filter_map(|entry| entry.who.clone()).collect();
    let actions: BTreeSet<(String, String)> = all
        .iter()
        .map(|entry| {
            let words = wanted.words.plain("action", &entry.action);
            (words, entry.action.clone())
        })
        .collect();
    let mut events: Vec<Entry> = all
        .into_iter()
        .filter(|entry| wanted.matches(entry))
        .collect();
    wanted.sort(&mut events);
    Listed {
        events,
        total,
        people: people.into_iter().collect(),
        actions: actions.into_iter().map(|(_, key)| key).collect(),
    }
}

fn router(guard: Guard) -> Router {
    Router::new()
        .route("/api/security-events", get(list))
        .route("/api/security-events/verify", post(verify))
        .with_state(guard)
}

/// 200 with the events, 403 for a person without the capability, which is recorded, and 400 for
/// a parameter that cannot be used.
async fn list(
    State(guard): State<Guard>,
    jar: CookieJar,
    RawQuery(query): RawQuery,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, "read_security_events").await?;
    let wanted = Wanted::parse(query.as_deref().unwrap_or_default())
        .map_err(|why| sign_in::private((StatusCode::BAD_REQUEST, why)))?;
    let found = timeout(sign_in::LIMIT, events(&guard.sign_in)).await;
    let found = found.unwrap_or(Err(Unavailable("it took too long")));
    let all = found.map_err(|why| {
        tracing::warn!("the security events could not be read: {why}");
        sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
    })?;
    Ok(sign_in::private(Json(list_of(all, &wanted))))
}

async fn events(sign_in: &SignIn) -> Result<Vec<Entry>, Unavailable> {
    let (_turn, mut connection) = sign_in.connect().await?;
    let events = read(&mut connection).await?;
    let _ = connection.close().await;
    Ok(events)
}

/// 200 with what the check found, which is recorded as an event, and 403 when another website
/// asks or for a person without the capability.
async fn verify(
    State(guard): State<Guard>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    if !sign_out::from_own_page(&headers, guard.sign_in.public_url().ok()) {
        tracing::warn!("chain check: refused, the request is not from a page of Dusk");
        return Err(sign_in::private(StatusCode::FORBIDDEN));
    }
    guard.require(person.id, "read_security_events").await?;
    // A task of its own: the check is finished and recorded also when the client no longer waits.
    let sign_in = Arc::clone(&guard.sign_in);
    let checking = tokio::spawn(async move {
        let checked = timeout(VERIFY_LIMIT, check(&sign_in, person.id)).await;
        checked.unwrap_or(Err(Unavailable("it took too long")))
    });
    let checked = checking.await;
    let checked = checked.unwrap_or(Err(Unavailable("it did not finish")));
    let verdict = checked.map_err(|why| {
        tracing::warn!("the chain of security events could not be checked: {why}");
        sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
    })?;
    Ok(sign_in::private(Json(verdict)))
}

/// Checks the chain, then adds the check of `person` to it, with what it found.
async fn check(sign_in: &SignIn, person: Uuid) -> Result<Verdict, Unavailable> {
    let (_turn, mut connection) = sign_in.connect().await?;
    let verdict = security_events::verify(&mut connection).await?;
    let mut transaction = connection.begin().await?;
    let checked = Event {
        action: security_events::CHAIN_CHECKED,
        actor: Some(person),
        initiator: None,
        payload: verdict.payload(),
    };
    security_events::write(&mut transaction, checked).await?;
    transaction.commit().await?;
    let _ = connection.close().await;
    Ok(verdict)
}

#[cfg(test)]
mod tests;
