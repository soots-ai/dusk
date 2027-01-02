//! What the list of findings is searched and filtered by, and the part of it that the page has.
//! The server searches, filters and counts: this says what is asked and shows the answer. See
//! docs/findings.md.

use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local, text_prop::TextProp};
use leptos_router::hooks::{use_location, use_navigate};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{
    ask, plain, Choice, Failure, FollowUp, Gap, Named, Place, Severity, State as FindingState,
    CONFIRMED_MS, TERMS,
};
use crate::{
    areas::{records, registers::inventory::filter, tasks::status_badge},
    capability::{Capabilities, Capability},
    components::{
        banner::MessageKind,
        button::{Button, ButtonKind},
        card::Card,
        empty_state::EmptyState,
        table::{SearchField, Table},
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    page_area::Scrolling,
    page_states::{PageStates, State},
};

const LIST: &str = "/api/findings";
/// How long the page waits for more typing before it searches, in milliseconds.
const TYPING_MS: u32 = 250;

/// What the list is narrowed to, as the server reads it.
#[derive(Clone, Default, PartialEq, Serialize)]
struct Wanted {
    search: String,
    state: Option<FindingState>,
    severity: Option<Severity>,
}

impl Wanted {
    /// The request for the findings from `from` on. Only what has a value is sent.
    fn request(&self, from: usize) -> Result<Request, gloo_net::Error> {
        let from = from.to_string();
        let asked = serde_json::to_value(Asked { wanted: self, from });
        let fields = match asked {
            Ok(Value::Object(fields)) => fields,
            _ => Map::new(),
        };
        let given: Vec<(String, String)> = fields
            .into_iter()
            .filter_map(|(name, value)| match value {
                Value::String(value) if !value.is_empty() => Some((name, value)),
                _ => None,
            })
            .collect();
        let given = given.iter().map(|(name, value)| (name.as_str(), value));
        Request::get(LIST).query(given).build()
    }

    /// What the list is narrowed to, each part in words.
    fn described(&self) -> Vec<String> {
        let part = |label: &str, value: &str| {
            let values = [("label", &*t(label)), ("value", &*t(value))];
            t_with("inventory.filtered.part", &values)
        };
        let state = self
            .state
            .map(|state| part("findings.column.state", state.key()));
        let severity = self
            .severity
            .map(|severity| part("findings.column.severity", severity.key()));
        let search = (!self.search.is_empty())
            .then(|| t_with("inventory.filtered.search", &[("search", &self.search)]));
        [state, severity, search].into_iter().flatten().collect()
    }
}

/// What a request for the list says.
#[derive(Serialize)]
struct Asked<'a> {
    #[serde(flatten)]
    wanted: &'a Wanted,
    /// How many findings the page has already.
    from: String,
}

/// A finding as the list shows it.
#[derive(Clone, Deserialize)]
struct Entry {
    id: String,
    result: Gap,
    safeguard: Named,
    place: Place,
    severity: Severity,
    task: Option<FollowUp>,
    state: FindingState,
}

/// One answer of the list.
#[derive(Deserialize)]
struct Answer {
    items: Vec<Entry>,
    matched: usize,
    total: usize,
}

/// What the page has of the list.
struct Shown {
    /// What was asked for.
    wanted: Wanted,
    items: Vec<Entry>,
    /// How many findings match.
    matched: usize,
    /// How many findings there are.
    total: usize,
}

/// What a message says after the filters were removed, or when more could not be had.
#[derive(Clone, Copy, PartialEq)]
enum Said {
    Cleared,
    NoMore,
}

impl Said {
    fn key(self) -> &'static str {
        match self {
            Self::Cleared => "inventory.view.cleared",
            Self::NoMore => "inventory.more.failed",
        }
    }
}

/// The list of one page: what is asked of the server, and what it answered.
#[derive(Clone, Copy)]
pub(in super::super) struct List {
    shown: RwSignal<Option<Result<Shown, Failure>>>,
    /// The search and the filters.
    wanted: RwSignal<Wanted>,
    /// The number of the newest request for the list: the answer to an older one is dropped.
    newest: StoredValue<u64>,
    /// The next part of the list is on its way.
    loading_more: RwSignal<bool>,
    /// The list is asked for again after a failure.
    retrying: RwSignal<bool>,
    said: RwSignal<Option<Said>>,
    /// The number of the newest message: only its own time takes it away.
    messages: StoredValue<u64>,
}

impl List {
    /// Asks for the list, and again whenever the search or a filter changes.
    pub(in super::super) fn new() -> Self {
        let list = Self {
            shown: RwSignal::new(None),
            wanted: RwSignal::new(Wanted::default()),
            newest: StoredValue::new(0),
            loading_more: RwSignal::new(false),
            retrying: RwSignal::new(false),
            said: RwSignal::new(None),
            messages: StoredValue::new(0),
        };
        let current = Memo::new(move |_| list.wanted.get());
        Effect::new(move |_| {
            // Read, not only tracked: a memo that was never read follows nothing.
            current.with(|_| ());
            list.load();
        });
        // Again after a failure, once the session is asked anew.
        let person: Capabilities = expect_context();
        Effect::new(move |_| {
            let answered = person.allows(Some(Capability::EditRecords)).is_some();
            let failed = list
                .shown
                .with_untracked(|shown| matches!(shown, Some(Err(Failure::Unusable))));
            if answered && failed {
                list.shown.set(None);
                list.load();
            }
        });
        list
    }

    /// Asks for the first part of the list.
    pub(in super::super) fn load(self) {
        let Some(wanted) = self.wanted.try_get_untracked() else {
            return;
        };
        let number = self.newest.get_value() + 1;
        self.newest.set_value(number);
        self.loading_more.set(false);
        let failed = self
            .shown
            .with_untracked(|shown| matches!(shown, Some(Err(_))));
        self.retrying.set(failed);
        let typed = self.shown.with_untracked(
            |shown| matches!(shown, Some(Ok(shown)) if shown.wanted.search != wanted.search),
        );
        spawn_local(async move {
            if typed {
                TimeoutFuture::new(TYPING_MS).await;
                if self.newest.try_get_value() != Some(number) {
                    return;
                }
            }
            let answer = ask::<Answer>(wanted.request(0)).await;
            if self.newest.try_get_value() != Some(number) {
                return;
            }
            let shown = answer.map(|answer| Shown {
                wanted,
                items: answer.items,
                matched: answer.matched,
                total: answer.total,
            });
            let _ = self.retrying.try_set(false);
            let _ = self.shown.try_set(Some(shown));
        });
    }

    /// Asks for the part of the list after what the page has.
    fn load_more(self) {
        if self.loading_more.get_untracked() {
            return;
        }
        let had = self.shown.with_untracked(|shown| match shown {
            Some(Ok(shown)) => Some((shown.wanted.clone(), shown.items.len())),
            _ => None,
        });
        let Some((wanted, from)) = had else {
            return;
        };
        let number = self.newest.get_value();
        self.loading_more.set(true);
        spawn_local(async move {
            let answer = ask::<Answer>(wanted.request(from)).await;
            if self.newest.try_get_value() != Some(number) {
                return;
            }
            self.loading_more.set(false);
            let Ok(answer) = answer else {
                self.say(Said::NoMore);
                return;
            };
            self.shown.update(|shown| {
                let Some(Ok(shown)) = shown else {
                    return;
                };
                if shown.wanted != wanted || shown.items.len() != from {
                    return;
                }
                shown.matched = answer.matched;
                shown.total = answer.total;
                let new: Vec<Entry> = answer
                    .items
                    .into_iter()
                    .filter(|item| shown.items.iter().all(|had| had.id != item.id))
                    .collect();
                shown.items.extend(new);
            });
        });
    }

    /// Shows everything again.
    fn clear(self) {
        self.wanted.set(Wanted::default());
        self.say(Said::Cleared);
    }

    /// A confirmation goes by itself; a failure stays until the person closes it.
    fn say(self, message: Said) {
        let Some(number) = self.messages.try_get_value().map(|number| number + 1) else {
            return;
        };
        self.messages.set_value(number);
        self.said.set(Some(message));
        if message != Said::NoMore {
            spawn_local(async move {
                TimeoutFuture::new(CONFIRMED_MS).await;
                if self.messages.try_get_value() == Some(number) {
                    self.said.set(None);
                }
            });
        }
    }

    /// Where the list stands. It is empty when there are no findings at all.
    fn state(self) -> State {
        self.shown
            .with(|shown| State::of(shown.as_ref(), |shown| shown.total == 0))
    }

    /// How many findings there are, once that is known.
    pub(in super::super) fn total(self) -> Option<u32> {
        self.shown.with(|shown| match shown {
            Some(Ok(shown)) => u32::try_from(shown.total).ok(),
            _ => None,
        })
    }

    /// How many findings match, in words.
    fn heading(self) -> String {
        self.shown.with(|shown| match shown {
            Some(Ok(shown)) if shown.matched == 1 => t("inventory.items.one"),
            Some(Ok(shown)) => {
                let count = shown.matched.to_string();
                t_with("inventory.items.other", &[("count", &count)])
            }
            _ => t(TERMS.name),
        })
    }

    /// The search, the filters and what the list is narrowed to: what stands above the list.
    fn tools(self) -> impl IntoView {
        let open = RwSignal::new(false);
        let search = Signal::derive(move || self.wanted.with(|wanted| wanted.search.clone()));
        let active = Memo::new(move |_| self.wanted.with(|wanted| wanted.described().len()));
        let label = move || match active.get() {
            0 => t("inventory.filters"),
            count => t_with("inventory.filters.count", &[("count", &count.to_string())]),
        };
        let chevron = Signal::derive(move || {
            Some(if open.get() {
                Icon::ChevronUp
            } else {
                Icon::SlidersHorizontal
            })
        });
        view! {
            <div class="list-tools">
                <SearchField
                    label=t("inventory.search")
                    placeholder=t("inventory.search")
                    value=search
                    on_input=move |text| self.wanted.update(|wanted| wanted.search = text)
                />
                <Button
                    label=label
                    icon=chevron
                    kind=ButtonKind::Outlined
                    attr:aria-expanded=move || open.get().to_string()
                    on_press=move |()| open.update(|open| *open = !*open)
                />
            </div>
            {move || open.get().then(|| self.panel())}
            {move || self.narrowed_to()}
        }
    }

    /// One field for each filter, and what clears them.
    fn panel(self) -> impl IntoView {
        let state = Signal::derive(move || self.wanted.with(|wanted| wanted.state));
        let severity = Signal::derive(move || self.wanted.with(|wanted| wanted.severity));
        view! {
            <div class="list-filters">
                <div class="list-fields">
                    {filter(
                        "findings.column.state",
                        "inventory.filter.all",
                        FindingState::ALL,
                        state,
                        move |state| self.wanted.update(|wanted| wanted.state = state),
                    )}
                    {filter(
                        "findings.column.severity",
                        "inventory.filter.all",
                        Severity::ALL,
                        severity,
                        move |severity| self.wanted.update(|wanted| wanted.severity = severity),
                    )}
                </div>
                <div class="list-panel-actions">
                    <Button
                        label=t("inventory.view.clear")
                        icon=Icon::FilterX
                        kind=ButtonKind::Quiet
                        small=true
                        on_press=move |()| self.clear()
                    />
                </div>
            </div>
        }
    }

    /// The line that says what the findings on screen are narrowed to, when they are.
    fn narrowed_to(self) -> Option<impl IntoView> {
        let (parts, matched, total) = self.shown.with(|shown| match shown {
            Some(Ok(shown)) => Some((shown.wanted.described(), shown.matched, shown.total)),
            _ => None,
        })?;
        if parts.is_empty() {
            return None;
        }
        // Of a view that nothing matches, no count is shown.
        let counts = (matched > 0).then(|| {
            let (shown, total) = (matched.to_string(), total.to_string());
            let values = [("shown", &*shown), ("total", &*total)];
            t_with("inventory.filtered.shown", &values)
        });
        Some(view! {
            <div class="list-filtered" aria-live="polite">
                {Icon::Funnel.draw("list-filtered-icon")}
                <span>
                    <b>{t("inventory.filtered")}</b>
                    " "
                    {parts.join(" · ")}
                    {counts
                        .map(|counts| view! { <span class="muted">" · " {counts}</span> })}
                </span>
                <Button
                    label=t("inventory.remove-filter")
                    icon=Icon::X
                    icon_only=true
                    kind=ButtonKind::Quiet
                    small=true
                    attr:title=t("inventory.show-everything")
                    on_press=move |()| self.clear()
                />
            </div>
        })
    }
}

/// The headings of the list.
fn columns() -> Vec<TextProp> {
    [
        "findings.kind",
        "findings.column.severity",
        "findings.column.about",
        "findings.column.task",
        "findings.column.state",
    ]
    .into_iter()
    .map(|key| t(key).into())
    .collect()
}

/// What can be opened from a row.
#[derive(Clone, Copy)]
struct Opens {
    finding: Callback<String>,
    safeguard: Callback<String>,
    task: Callback<String>,
}

impl Opens {
    fn new() -> Self {
        let navigate = use_navigate();
        let scrolling: Scrolling = expect_context();
        let path = use_location().pathname;
        // Each is a history entry of its own: the list keeps where it was.
        let to = |address: fn(&str) -> String| {
            let navigate = navigate.clone();
            Callback::new(move |id: String| {
                scrolling.remember(&path.get_untracked());
                records::enter(&navigate, &address(plain(&id)));
            })
        };
        Self {
            finding: to(|id| format!("/registers?tab=findings&record={id}")),
            safeguard: to(|id| format!("/registers?tab=safeguards&record={id}")),
            task: to(|id| format!("/tasks/{id}")),
        }
    }
}

/// The cells of one finding, in the order of [`columns`].
fn cells(finding: Entry, opens: Opens) -> Vec<ViewFn> {
    let Entry {
        id,
        result,
        safeguard,
        place,
        severity,
        task,
        state,
    } = finding;
    let name = result.name(&safeguard.title);
    let name = ViewFn::from(move || {
        let id = id.clone();
        view! {
            <span class="record-name">
                <Button
                    label=name.clone()
                    kind=ButtonKind::Quiet
                    on_press=move |()| opens.finding.run(id.clone())
                />
            </span>
            <div class="record-hint">{place.words()}</div>
        }
    });
    let about = ViewFn::from(move || {
        let (id, title) = (safeguard.id.clone(), safeguard.title.clone());
        view! {
            <span class="list-link">
                <Button
                    label=title
                    kind=ButtonKind::Quiet
                    small=true
                    on_press=move |()| opens.safeguard.run(id.clone())
                />
            </span>
        }
    });
    let task = ViewFn::from(move || match task.clone() {
        Some(FollowUp::Shown {
            id, title, status, ..
        }) => view! {
            <span class="list-link">
                <Button
                    label=title
                    kind=ButtonKind::Quiet
                    small=true
                    on_press=move |()| opens.task.run(id.clone())
                />
            </span>
            " "
            {status_badge(status)}
        }
        .into_any(),
        Some(FollowUp::Hidden) => {
            view! { <span class="muted">{t("findings.task.hidden")}</span> }.into_any()
        }
        None => view! { <span class="muted">{t("findings.task.none")}</span> }.into_any(),
    });
    vec![
        name,
        ViewFn::from(move || severity.badge()),
        about,
        task,
        ViewFn::from(move || state.badge()),
    ]
}

/// The list of findings with what stands above and below it.
#[component]
pub(in super::super) fn Panel(list: List) -> impl IntoView {
    // A change made elsewhere, such as a task that is done now, changes what the list says.
    if list.shown.with_untracked(Option::is_some) {
        list.load();
    }
    let opens = Opens::new();
    let rows = Signal::derive(move || {
        let findings = list.shown.with(|shown| match shown {
            Some(Ok(shown)) => shown.items.clone(),
            _ => Vec::new(),
        });
        findings
            .into_iter()
            .map(|finding| cells(finding, opens))
            .collect::<Vec<_>>()
    });
    let show_row = Callback::new(move |at: usize| {
        let id = list.shown.with_untracked(|shown| match shown {
            Some(Ok(shown)) => shown.items.get(at).map(|finding| finding.id.clone()),
            _ => None,
        });
        if let Some(id) = id {
            opens.finding.run(id);
        }
    });
    let state = Signal::derive(move || list.state());
    let retry = Callback::new(move |()| list.load());
    let nothing = Memo::new(move |_| {
        list.shown
            .with(|shown| matches!(shown, Some(Ok(shown)) if shown.matched == 0 && shown.total > 0))
    });
    let something = Memo::new(move |_| !nothing.get());
    // Not while the page still shows the answer to what was asked before.
    let has_more = Memo::new(move |_| {
        let current = list.wanted.get();
        list.shown.with(|shown| {
            matches!(shown, Some(Ok(shown))
                if shown.items.len() < shown.matched && shown.wanted == current)
        })
    });

    view! {
        <PageStates
            state=state
            on_retry=retry
            retrying=list.retrying
            empty=|| {
                view! { <EmptyState icon=Icon::FilterX title=t("findings.empty") text=""/> }
            }
        >
            {list.tools()}
            <Card title=move || list.heading() hidden=nothing>
                <Table
                    name=t(TERMS.name)
                    columns=columns()
                    rows=rows
                    empty_text=t("findings.empty")
                    on_row_press=show_row
                />
            </Card>
            <EmptyState
                icon=Icon::FilterX
                title=t("inventory.no-match")
                text=t("inventory.no-match.text")
                hidden=something
            >
                <Button
                    label=t("inventory.show-everything")
                    kind=ButtonKind::Outlined
                    on_press=move |()| list.clear()
                />
            </EmptyState>
            {move || {
                has_more
                    .get()
                    .then(|| {
                        view! {
                            <div class="list-more">
                                <Button
                                    label=t("inventory.more")
                                    kind=ButtonKind::Outlined
                                    loading=list.loading_more
                                    on_press=move |()| list.load_more()
                                />
                            </div>
                        }
                    })
            }}
        </PageStates>
        <Messages list=list/>
    }
}

/// The message about the list, such as that more could not be had.
#[component]
fn Messages(list: List) -> impl IntoView {
    let quiet = Memo::new(move |_| list.said.get().is_none());
    view! {
        <ToastStack>
            <Toast
                text=move || list.said.get().map(|said| t(said.key())).unwrap_or_default()
                kind=Signal::derive(move || {
                    if list.said.get() == Some(Said::NoMore) {
                        MessageKind::Error
                    } else {
                        MessageKind::Info
                    }
                })
                close_label=t("inventory.toast.close")
                on_close=move |()| list.said.set(None)
                hidden=quiet
            />
        </ToastStack>
    }
}
