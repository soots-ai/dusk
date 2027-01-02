//! The findings: their list, one finding in its window and on its page, and what follows it up:
//! one task, and closing it once that is done. The server decides what a person may do; see
//! docs/findings.md.

mod list;

use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use leptos_router::hooks::{use_location, use_navigate};
use serde::{Deserialize, Serialize};

pub(super) use self::list::{List, Panel};
use super::{
    checks::Place,
    inventory::{ask, history, load, Choice, Failure},
    safeguards::{open_other, plain},
};
use crate::{
    areas::{
        records::{self, Detail, Loaded, Problem, RecordPage, RecordWindow, Terms},
        tasks::{
            data::{ask as send, Failure as Refusal, Gap, Status as TaskStatus},
            status_badge, AddForm,
        },
    },
    capability::{self, Capability},
    components::{
        badge::{Badge, BadgeKind},
        banner::MessageKind,
        button::{Button, ButtonKind},
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    page_area::Scrolling,
    page_states::Retry,
};

const TERMS: Terms = Terms {
    register: "/registers/findings",
    name: "findings.title",
    subtitle: "findings.record-subtitle",
};
/// The address of the list of findings among the registers.
pub(super) const LIST_PAGE: &str = "/registers?tab=findings";
/// How long a message that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 2_600;

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Severity {
    High,
    Medium,
    Low,
}

impl Choice for Severity {
    const ALL: &'static [Self] = &[Self::High, Self::Medium, Self::Low];

    fn key(self) -> &'static str {
        match self {
            Self::High => "findings.severity.high",
            Self::Medium => "findings.severity.medium",
            Self::Low => "findings.severity.low",
        }
    }
}

impl Severity {
    fn badge(self) -> impl IntoView {
        let kind = match self {
            Self::High => BadgeKind::Bad,
            Self::Medium | Self::Low => BadgeKind::Warning,
        };
        view! { <Badge text=t(self.key()) kind=kind/> }
    }
}

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum State {
    Open,
    Closed,
}

impl Choice for State {
    const ALL: &'static [Self] = &[Self::Open, Self::Closed];

    fn key(self) -> &'static str {
        match self {
            Self::Open => "findings.state.open",
            Self::Closed => "findings.state.closed",
        }
    }
}

impl State {
    fn badge(self) -> impl IntoView {
        let kind = match self {
            Self::Open => BadgeKind::Warning,
            Self::Closed => BadgeKind::Good,
        };
        view! { <Badge text=t(self.key()) kind=kind/> }
    }
}

#[derive(Clone, PartialEq, Deserialize)]
struct Named {
    id: String,
    title: String,
}

/// The task of a finding, as the person may be told.
#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum FollowUp {
    Shown {
        id: String,
        title: String,
        status: TaskStatus,
        owner: Option<String>,
    },
    Hidden,
}

/// A finding as the server gives it when it is opened.
#[derive(Clone, PartialEq, Deserialize)]
struct Finding {
    id: String,
    result: Gap,
    severity: Severity,
    state: State,
    safeguard: Named,
    place: Place,
    check: String,
    task: Option<FollowUp>,
    created_by: String,
    created_on: String,
    changed_by: String,
    changed_on: String,
}

impl Finding {
    fn name(&self) -> String {
        self.result.name(&self.safeguard.title)
    }

    /// Whether nothing but closing it is left to do.
    fn can_close(&self) -> bool {
        self.state == State::Open
            && matches!(
                self.task,
                Some(FollowUp::Shown {
                    status: TaskStatus::done,
                    ..
                })
            )
    }
}

/// What a message says after the finding was followed up, or when that did not work.
#[derive(Clone, PartialEq)]
enum Said {
    /// For this person, or for nobody yet.
    TaskCreated(Option<String>),
    Closed,
    /// The finding was not closed.
    Refused(Refusal),
}

impl Said {
    fn text(&self) -> String {
        match self {
            Self::TaskCreated(Some(owner)) => t_with("findings.task-created", &[("name", owner)]),
            Self::TaskCreated(None) => t("findings.task-created.unassigned"),
            Self::Closed => t("findings.closed"),
            Self::Refused(why) => t(why.key()),
        }
    }

    fn failed(&self) -> bool {
        matches!(self, Self::Refused(_))
    }
}

/// What the server gives for one finding, the way to ask again, and what the window or the page
/// does with it.
#[derive(Clone, Copy)]
struct One {
    finding: RwSignal<Option<Result<Finding, Failure>>>,
    retry: Retry,
    /// The form of the task is open.
    creating: RwSignal<bool>,
    /// The request to close the finding is on its way.
    closing: RwSignal<bool>,
    said: RwSignal<Option<Said>>,
    /// The number of the newest message: only its own time takes it away.
    messages: StoredValue<u64>,
}

impl One {
    /// A confirmation goes by itself; a failure stays until the person closes it.
    fn say(self, message: Said) {
        let Some(number) = self.messages.try_get_value().map(|number| number + 1) else {
            return;
        };
        self.messages.set_value(number);
        let failed = message.failed();
        self.said.set(Some(message));
        if !failed {
            spawn_local(async move {
                TimeoutFuture::new(CONFIRMED_MS).await;
                if self.messages.try_get_value() == Some(number) {
                    self.said.set(None);
                }
            });
        }
    }
}

/// The finding with the id in `id`, which comes from the address.
fn one(id: Memo<Option<String>>) -> One {
    let address = Memo::new(move |_| {
        id.with(|id| {
            let id = id.as_deref()?;
            Some(format!("/api/findings/{}", plain(id)))
        })
    });
    let finding = RwSignal::new(None);
    let retry = load(address, finding);
    let one = One {
        finding,
        retry,
        creating: RwSignal::new(false),
        closing: RwSignal::new(false),
        said: RwSignal::new(None),
        messages: StoredValue::new(0),
    };
    // The form and the message are about the finding that was open.
    Effect::new(move |_| {
        id.track();
        one.creating.set(false);
        one.closing.set(false);
        one.said.set(None);
    });
    one
}

/// The window over the list of findings, and the form of the task of the finding in it.
#[component]
pub(super) fn Window(
    /// The id of the finding that the address names.
    open: Memo<Option<String>>,
    list: List,
) -> impl IntoView {
    let one = one(open);
    let navigate = use_navigate();
    // Closing twice before the address has followed must not go back twice.
    let closing = StoredValue::new(false);
    Effect::new(move |_| {
        open.track();
        closing.set_value(false);
    });
    let close = Callback::new({
        let navigate = navigate.clone();
        move |()| {
            if !closing.get_value() {
                closing.set_value(true);
                records::close(&navigate, LIST_PAGE);
            }
        }
    });
    let open_page = Callback::new(move |()| {
        if let Some(id) = open.get_untracked() {
            records::enter(&navigate, &format!("{}/{id}", TERMS.register));
        }
    });
    let links = Links::new();
    let changed = Callback::new(move |()| list.load());

    view! {
        <RecordWindow
            terms=TERMS
            open=Signal::derive(move || open.with(Option::is_some))
            record=Signal::derive(move || loaded(one, open, links, changed))
            on_close=close
            on_open_page=open_page
            retry=one.retry
        />
        {task_form(one, open, changed)}
    }
}

/// `/registers/findings/<id>`: one finding.
#[component]
pub fn Record() -> impl IntoView {
    let path = use_location().pathname;
    // None once the address is that of another page.
    let id = Memo::new(move |_| {
        path.with(|path| {
            path.strip_prefix(TERMS.register)?
                .strip_prefix('/')
                .map(String::from)
        })
    });
    let one = one(id);
    let navigate = use_navigate();
    let back = Callback::new(move |()| records::leave(&navigate, LIST_PAGE, false));
    let links = Links::new();
    let changed = Callback::new(|()| {});

    view! {
        <RecordPage
            terms=TERMS
            record=Signal::derive(move || loaded(one, id, links, changed))
            on_back=back
            retry=one.retry
        />
        {task_form(one, id, changed)}
    }
}

/// The ways from a finding to what it is linked with.
#[derive(Clone, Copy)]
struct Links {
    safeguard: StoredValue<Callback<(String, String)>>,
    check: StoredValue<Callback<(String, String)>>,
    task: Callback<String>,
}

impl Links {
    /// Made once for a window or a page: the views that use them are made again and again.
    fn new() -> Self {
        let safeguard = leading_back("/registers/safeguards", "/registers?tab=safeguards&record=");
        let check = leading_back("/registers/checks", "/registers?tab=checks&record=");
        let navigate = use_navigate();
        let scrolling: Scrolling = expect_context();
        let path = use_location().pathname;
        let task = Callback::new(move |id: String| {
            scrolling.remember(&path.get_untracked());
            records::enter(&navigate, &format!("/tasks/{}", plain(&id)));
        });
        Self {
            safeguard: StoredValue::new(safeguard),
            check: StoredValue::new(check),
            task,
        }
    }

    /// Opens the record with this id, from the finding named `from`.
    fn open(link: StoredValue<Callback<(String, String)>>, id: String, from: String) {
        link.get_value().run((id, from));
    }
}

/// [`open_other`] for a window that learns the name of its record later.
fn leading_back(register: &'static str, window: &'static str) -> Callback<(String, String)> {
    let navigate = use_navigate();
    let scrolling: Scrolling = expect_context();
    let path = use_location().pathname;
    Callback::new(move |(id, name): (String, String)| {
        let path = path.get_untracked();
        if path == "/registers" {
            scrolling.remember(&path);
            records::follow(&navigate, &format!("{window}{id}"), "findings.kind", &name);
        } else {
            records::enter(&navigate, &format!("{register}/{id}"));
        }
    })
}

/// A link to the finding of a check, from the window or the page of that check.
#[component]
pub(super) fn FindingLink(
    id: String,
    result: Gap,
    safeguard: String,
    /// The name of the check.
    check: String,
) -> impl IntoView {
    let open = open_other(
        TERMS.register,
        "/registers?tab=findings&record=",
        ("checks.kind", check),
    );
    view! {
        <ul class="record-links">
            <li>
                <span class="record-link">
                    <Button
                        label=result.name(&safeguard)
                        kind=ButtonKind::Quiet
                        attr:data-kind-name=t("findings.kind")
                        on_press=move |()| open.run(id.clone())
                    />
                </span>
            </li>
        </ul>
    }
}

/// The form of the task of the finding, while it is asked for. `on_changed` runs when the list
/// may no longer be what it was.
fn task_form(one: One, id: Memo<Option<String>>, on_changed: Callback<()>) -> impl IntoView {
    let created = Callback::new(move |finding: Finding| {
        on_changed.run(());
        if id.get_untracked().as_ref() != Some(&finding.id) {
            return;
        }
        one.creating.set(false);
        let owner = match &finding.task {
            Some(FollowUp::Shown { owner, .. }) => owner.clone(),
            _ => None,
        };
        one.finding.set(Some(Ok(finding)));
        one.say(Said::TaskCreated(owner));
    });
    let refused = Callback::new(move |why| {
        // Somebody else was first, or the person may not any more: what stands behind the form
        // is no longer so.
        if matches!(why, Refusal::TaskExists | Refusal::NotAllowed) {
            one.retry.run.run(());
            on_changed.run(());
        }
    });

    move || {
        let address = one
            .creating
            .get()
            .then(|| id.get_untracked())
            .flatten()
            .map(|id| format!("/api/findings/{}/task", plain(&id)))?;
        Some(view! {
            <AddForm
                address=address
                on_close=Callback::new(move |()| one.creating.set(false))
                on_added=created
                on_refused=refused
            />
        })
    }
}

/// Closing says nothing. The body is there so that the server takes it.
#[derive(Serialize)]
struct Closing {}

/// Asks the server to close the finding with this id.
fn close_finding(one: One, id: Memo<Option<String>>, on_changed: Callback<()>) {
    if one.closing.get_untracked() {
        return;
    }
    let Some(asked) = id.get_untracked() else {
        return;
    };
    one.closing.set(true);
    one.said.set(None);
    spawn_local(async move {
        let address = format!("/api/findings/{}/close", plain(&asked));
        let request = Request::post(&address).json(&Closing {});
        let answer = send::<Finding>(request).await;
        // The finding may be closed on the screen by now, or another may be open.
        if id.try_get_untracked().flatten() != Some(asked) {
            return;
        }
        one.closing.set(false);
        match answer {
            Ok(finding) => {
                one.finding.set(Some(Ok(finding)));
                one.say(Said::Closed);
            }
            Err(why) => {
                one.say(Said::Refused(why));
                // What stands on the page may no longer be so.
                one.retry.run.run(());
            }
        }
        on_changed.run(());
    });
}

/// What the window and the page show of what the server gave.
fn loaded(one: One, id: Memo<Option<String>>, links: Links, on_changed: Callback<()>) -> Loaded {
    one.finding.get().map(|finding| match finding {
        Ok(finding) => {
            let sections = finding.clone();
            let meta = history(
                &finding.created_by,
                &finding.created_on,
                &finding.changed_by,
                &finding.changed_on,
            );
            Ok(Detail {
                id: finding.id.clone(),
                name: finding.name(),
                meta,
                summary: ViewFn::from(move || summary(&finding, one)),
                sections: ViewFn::from(move || {
                    self::sections(&sections, one, id, links, on_changed)
                }),
            })
        }
        Err(Failure::NotFound) => Err(Problem::Hidden),
        Err(_) => Err(Problem::Failed),
    })
}

/// What fell short and where it stands, and the message about it.
fn summary(finding: &Finding, one: One) -> impl IntoView {
    let quiet = Memo::new(move |_| one.said.with(Option::is_none));
    view! {
        <p>
            <b>{finding.name()}</b>
        </p>
        <p>{finding.severity.badge()} " " {finding.state.badge()}</p>
        <ToastStack>
            <Toast
                text=move || one.said.get().map(|said| said.text()).unwrap_or_default()
                kind=Signal::derive(move || {
                    if one.said.get().is_some_and(|said| said.failed()) {
                        MessageKind::Error
                    } else {
                        MessageKind::Info
                    }
                })
                close_label=t("inventory.toast.close")
                on_close=move |()| one.said.set(None)
                hidden=quiet
            />
        </ToastStack>
    }
}

/// What the finding affects, the check that found it and what follows it up.
fn sections(
    finding: &Finding,
    one: One,
    id: Memo<Option<String>>,
    links: Links,
    on_changed: Callback<()>,
) -> impl IntoView {
    let name = finding.name();
    let safeguard = finding.safeguard.clone();
    let from = name.clone();
    let affects = view! {
        <ul class="record-links">
            <li>
                <span class="record-link">
                    <Button
                        label=safeguard.title
                        kind=ButtonKind::Quiet
                        attr:data-kind-name=t("safeguards.column.title")
                        on_press=move |()| {
                            Links::open(links.safeguard, safeguard.id.clone(), from.clone())
                        }
                    />
                </span>
                <span class="muted">{finding.place.words()}</span>
            </li>
        </ul>
    };
    let check = finding.check.clone();
    let found_in = view! {
        <ul class="record-links">
            <li>
                <span class="record-link">
                    <Button
                        label=t_with("checks.name", &[("title", &finding.safeguard.title)])
                        kind=ButtonKind::Quiet
                        attr:data-kind-name=t("checks.kind")
                        on_press=move |()| {
                            Links::open(links.check, check.clone(), name.clone())
                        }
                    />
                </span>
            </li>
        </ul>
    };
    view! {
        {records::section(t("findings.affects"), affects)}
        {records::section(t("findings.found-in"), found_in)}
        {records::section(
            t("findings.follow-up"),
            follow_up(finding, one, id, links.task, on_changed),
        )}
    }
}

/// The task with its status, or the way to create it, and the way to close the finding once the
/// task is done.
fn follow_up(
    finding: &Finding,
    one: One,
    id: Memo<Option<String>>,
    open_task: Callback<String>,
    on_changed: Callback<()>,
) -> impl IntoView {
    let writes = capability::permitted(Some(Capability::EditRecords));
    let task = match finding.task.clone() {
        Some(FollowUp::Shown {
            id: task,
            title,
            status,
            ..
        }) => view! {
            <ul class="record-links">
                <li>
                    <span class="record-link">
                        <Button
                            label=title
                            kind=ButtonKind::Quiet
                            attr:data-kind-name=t("tasks.column.task")
                            on_press=move |()| open_task.run(task.clone())
                        />
                    </span>
                    {status_badge(status)}
                </li>
            </ul>
        }
        .into_any(),
        Some(FollowUp::Hidden) => {
            view! { <p class="record-hint muted">{t("findings.task.hidden")}</p> }.into_any()
        }
        None => view! {
            {move || {
                if writes.get() {
                    view! {
                        <Button
                            label=t("findings.create-task")
                            icon=Icon::Plus
                            kind=ButtonKind::Outlined
                            small=true
                            capability=Capability::EditRecords
                            on_press=move |()| {
                                one.said.set(None);
                                one.creating.set(true);
                            }
                        />
                    }
                        .into_any()
                } else {
                    view! { <p class="record-hint muted">{t("findings.task.none")}</p> }
                        .into_any()
                }
            }}
        }
        .into_any(),
    };
    let close = finding.can_close().then(|| {
        view! {
            <p class="record-action">
                <Button
                    label=t("findings.close")
                    icon=Icon::Check
                    kind=ButtonKind::Outlined
                    small=true
                    capability=Capability::EditRecords
                    loading=one.closing
                    on_press=move |()| close_finding(one, id, on_changed)
                />
            </p>
        }
    });
    view! {
        {task}
        {close}
    }
}
