//! What the server says about tasks, and how it is asked.

use std::pin::pin;

use futures::future::{select, Either};
use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, wasm_bindgen::JsValue};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::{
    i18n::{t, t_with},
    page_states::{self, Retry},
    sign_in,
};

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[allow(non_camel_case_types)]
pub enum Kind {
    investigate,
    fix,
    review,
    exercise,
    evidence_request,
    procedure,
    improvement,
}

impl Kind {
    /// In the order in which the form offers them.
    pub const ALL: [Self; 7] = [
        Self::investigate,
        Self::fix,
        Self::review,
        Self::exercise,
        Self::evidence_request,
        Self::procedure,
        Self::improvement,
    ];

    /// The key of its name.
    pub fn key(self) -> &'static str {
        match self {
            Self::investigate => "tasks.kind.investigate",
            Self::fix => "tasks.kind.fix",
            Self::review => "tasks.kind.review",
            Self::exercise => "tasks.kind.exercise",
            Self::evidence_request => "tasks.kind.evidence-request",
            Self::procedure => "tasks.kind.procedure",
            Self::improvement => "tasks.kind.improvement",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[allow(non_camel_case_types)]
pub enum Status {
    open,
    blocked,
    done,
    cancelled,
}

impl Status {
    /// The key of its name.
    pub fn key(self) -> &'static str {
        match self {
            Self::open => "tasks.status.open",
            Self::blocked => "tasks.status.blocked",
            Self::done => "tasks.status.done",
            Self::cancelled => "tasks.status.cancelled",
        }
    }

    /// Whether nothing is left to do.
    pub fn completed(self) -> bool {
        matches!(self, Self::done | Self::cancelled)
    }
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub kind: Kind,
    pub status: Status,
    pub blocker: String,
    /// The email address. None while nobody has taken it.
    pub owner: Option<String>,
    /// Whether the signed in person owns it.
    pub mine: bool,
    /// As `YYYY-MM-DD`.
    pub due: Option<String>,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Note {
    pub author: String,
    pub text: String,
    /// Milliseconds since 1970.
    pub added_at: f64,
}

/// A task on its own.
#[derive(Clone, PartialEq, Deserialize)]
pub struct Detail {
    #[serde(flatten)]
    pub task: Task,
    pub notes: Vec<Note>,
    pub may_change_status: bool,
    /// What the task follows up, when something does.
    pub about: Option<About>,
}

/// What a task follows up, as the person may be told.
#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum About {
    Finding {
        id: String,
        safeguard: String,
        result: Gap,
    },
    /// A finding that the person may not view.
    Hidden,
}

/// What the check of a finding says.
#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gap {
    Missing,
    Weak,
}

impl Gap {
    /// The name of the finding of the safeguard with this title.
    pub fn name(self, safeguard: &str) -> String {
        let key = match self {
            Self::Missing => "findings.name.missing",
            Self::Weak => "findings.name.weak",
        };
        t_with(key, &[("title", safeguard)])
    }
}

/// The tasks of the list, once the server has answered.
pub type Tasks = RwSignal<Option<Result<Vec<Task>, Failure>>>;

/// Why the server did not give what was asked.
#[derive(Clone, Copy, PartialEq)]
pub enum Failure {
    TitleRequired,
    TitleTooLong,
    DueUnreadable,
    OwnerUnknown,
    BlockerRequired,
    BlockerTooLong,
    NoteRequired,
    NoteTooLong,
    AlreadyOwned,
    /// A finding that has its task already.
    TaskExists,
    /// A finding whose task is still to be done.
    TaskNotDone,
    NotAllowed,
    Unusable,
}

impl Failure {
    /// The key of what it says to the person.
    pub fn key(self) -> &'static str {
        match self {
            Self::TitleRequired => "tasks.error.title-required",
            Self::TitleTooLong => "tasks.error.title-too-long",
            Self::DueUnreadable => "tasks.error.due-unreadable",
            Self::OwnerUnknown => "tasks.error.owner-unknown",
            Self::BlockerRequired => "tasks.error.blocker-required",
            Self::BlockerTooLong => "tasks.error.blocker-too-long",
            Self::NoteRequired => "tasks.error.note-required",
            Self::NoteTooLong => "tasks.error.note-too-long",
            Self::AlreadyOwned => "tasks.error.already-owned",
            Self::TaskExists => "tasks.error.task-exists",
            Self::TaskNotDone => "tasks.error.task-not-done",
            Self::NotAllowed => "tasks.error.not-allowed",
            Self::Unusable => "tasks.error.not-saved",
        }
    }
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

/// Sends `request` and reads the answer. A person whose session has ended leaves the workspace.
pub async fn ask<T: DeserializeOwned>(
    request: Result<Request, gloo_net::Error>,
) -> Result<T, Failure> {
    let request = request.map_err(|_| Failure::Unusable)?;
    let answer = pin!(async {
        let response = request.send().await.map_err(|_| Failure::Unusable)?;
        let status = response.status();
        if response.ok() {
            return response.json::<T>().await.map_err(|_| Failure::Unusable);
        }
        // Read also when there is no reason in it: until then the request stays open.
        let refusal = response.json::<Refusal>().await;
        let reason = refusal.map(|refusal| refusal.reason).unwrap_or_default();
        if let Some(address) = sign_in::destination(status, &reason) {
            // Fails only for an address that is none, which these are not.
            let _ = window().location().replace(address);
        }
        Err(match reason.as_str() {
            "title_required" => Failure::TitleRequired,
            "title_too_long" => Failure::TitleTooLong,
            "due_unreadable" => Failure::DueUnreadable,
            "owner_unknown" => Failure::OwnerUnknown,
            "blocker_required" => Failure::BlockerRequired,
            "blocker_too_long" => Failure::BlockerTooLong,
            "note_required" => Failure::NoteRequired,
            "note_too_long" => Failure::NoteTooLong,
            "already_owned" => Failure::AlreadyOwned,
            "task_exists" => Failure::TaskExists,
            "task_not_done" => Failure::TaskNotDone,
            "not_allowed" => Failure::NotAllowed,
            _ => Failure::Unusable,
        })
    });
    match select(answer, TimeoutFuture::new(sign_in::LIMIT_MS)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Err(Failure::Unusable),
    }
}

/// Loads `address` into `into`. See [`page_states::load`].
pub fn load<T>(address: String, into: RwSignal<Option<Result<T, Failure>>>) -> Retry
where
    T: DeserializeOwned + Send + Sync + 'static,
{
    let address = StoredValue::new(address);
    page_states::load(
        move || ask(Request::get(&address.get_value()).build()),
        into,
    )
}

/// The day of the month and the year with the month `month`, from 0, by its name.
fn date(day: &str, month: usize, year: &str) -> String {
    let months = t("tasks.months");
    let month = months.split_whitespace().nth(month).unwrap_or_default();
    t_with(
        "tasks.date",
        &[("day", day), ("month", month), ("year", year)],
    )
}

/// The day `iso`, written `YYYY-MM-DD`, as a person reads it.
pub fn day(iso: &str) -> String {
    let mut parts = iso.split('-');
    let (year, month, day) = (parts.next(), parts.next(), parts.next());
    let month = month
        .and_then(|month| month.parse::<usize>().ok())
        .and_then(|month| month.checked_sub(1));
    match (day, month, year) {
        (Some(day), Some(month), Some(year)) => date(day.trim_start_matches('0'), month, year),
        _ => iso.to_string(),
    }
}

/// The day and the time of `milliseconds` since 1970, on the clock of this device.
pub fn moment(milliseconds: f64) -> String {
    let at = js_sys::Date::new(&JsValue::from_f64(milliseconds));
    let date = date(
        &at.get_date().to_string(),
        at.get_month() as usize,
        &at.get_full_year().to_string(),
    );
    t_with(
        "tasks.moment",
        &[
            ("date", &date),
            ("hour", &two(at.get_hours())),
            ("minute", &two(at.get_minutes())),
        ],
    )
}

/// A number of a clock, with two digits.
fn two(number: u32) -> String {
    format!("{number:02}")
}
