//! What the list of risks is searched and sorted by, and the part of it that the page has. The
//! server searches, sorts and counts: this says what is asked and shows the answer. See
//! docs/risks.md.

use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local, text_prop::TextProp};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{
    ask, rating, show, Failure, Impact, Likelihood, Risk, RiskForm, TERMS,
};
use crate::{
    capability::{Capabilities, Capability},
    components::{
        banner::MessageKind,
        button::{Button, ButtonKind},
        card::Card,
        empty_state::EmptyState,
        table::{Direction, SearchField, Sort, Table},
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    page_states::{PageStates, State},
};

const LIST: &str = "/api/risks";
/// How long the page waits for more typing before it searches, in milliseconds.
const TYPING_MS: u32 = 250;
/// How long a message that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 2_600;

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Column {
    Title,
    Likelihood,
    Impact,
}

/// The columns, from left to right.
const COLUMNS: [Column; 3] = [Column::Title, Column::Likelihood, Column::Impact];

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Order {
    Asc,
    Desc,
}

/// What the list is searched for and how it is sorted, as the server reads it.
#[derive(Clone, PartialEq, Serialize)]
struct Wanted {
    search: String,
    sort: Option<Column>,
    order: Option<Order>,
}

impl Wanted {
    fn new(search: String, sorted: Option<Sort>) -> Self {
        Self {
            search,
            sort: sorted.and_then(|sort| COLUMNS.get(sort.column).copied()),
            order: sorted.map(|sort| match sort.direction {
                Direction::Ascending => Order::Asc,
                Direction::Descending => Order::Desc,
            }),
        }
    }

    /// The request for the risks from `from` on. Only what has a value is sent.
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
}

/// What a request for the list says.
#[derive(Serialize)]
struct Asked<'a> {
    #[serde(flatten)]
    wanted: &'a Wanted,
    /// How many risks the page has already.
    from: String,
}

/// A risk as the list shows it.
#[derive(Clone, Deserialize)]
struct Entry {
    id: String,
    title: String,
    likelihood: Likelihood,
    impact: Impact,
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
    /// How many risks match.
    matched: usize,
    /// How many risks there are.
    total: usize,
}

/// What a message says after a risk was added, or when more could not be had.
#[derive(Clone, Copy, PartialEq)]
enum Said {
    Added,
    NoMore,
}

/// The list of one page: what is asked of the server, and what it answered.
#[derive(Clone, Copy)]
pub(in super::super) struct List {
    shown: RwSignal<Option<Result<Shown, Failure>>>,
    search: RwSignal<String>,
    sorted: RwSignal<Option<Sort>>,
    /// What the controls ask for now.
    current: Memo<Wanted>,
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
    /// Asks for the list, and again whenever the search or the order changes.
    pub(in super::super) fn new() -> Self {
        let search = RwSignal::new(String::new());
        let sorted = RwSignal::new(None::<Sort>);
        let list = Self {
            shown: RwSignal::new(None),
            search,
            sorted,
            current: Memo::new(move |_| Wanted::new(search.get(), sorted.get())),
            newest: StoredValue::new(0),
            loading_more: RwSignal::new(false),
            retrying: RwSignal::new(false),
            said: RwSignal::new(None),
            messages: StoredValue::new(0),
        };
        Effect::new(move |_| {
            list.current.track();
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
        let wanted = self.current.get_untracked();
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
                // A risk that was added in the meantime moves the others on.
                let new: Vec<Entry> = answer
                    .items
                    .into_iter()
                    .filter(|item| shown.items.iter().all(|had| had.id != item.id))
                    .collect();
                shown.items.extend(new);
            });
        });
    }

    /// A risk was added: says so, and asks the server where it stands.
    pub(in super::super) fn added(self) {
        self.say(Said::Added);
        self.load();
    }

    /// A confirmation goes by itself; a failure stays until the person closes it.
    fn say(self, message: Said) {
        let Some(number) = self.messages.try_get_value().map(|number| number + 1) else {
            return;
        };
        self.messages.set_value(number);
        self.said.set(Some(message));
        if message == Said::Added {
            spawn_local(async move {
                TimeoutFuture::new(CONFIRMED_MS).await;
                if self.messages.try_get_value() == Some(number) {
                    self.said.set(None);
                }
            });
        }
    }

    /// Where the list stands. It is empty when there are no risks at all.
    pub(in super::super) fn state(self) -> State {
        self.shown
            .with(|shown| State::of(shown.as_ref(), |shown| shown.total == 0))
    }

    /// How many risks there are, once that is known.
    pub(in super::super) fn total(self) -> Option<u32> {
        self.shown.with(|shown| match shown {
            Some(Ok(shown)) => u32::try_from(shown.total).ok(),
            _ => None,
        })
    }

    /// How many risks match, in words.
    fn heading(self) -> String {
        self.shown.with(|shown| match shown {
            Some(Ok(shown)) if shown.matched == 1 => t("inventory.items.one"),
            Some(Ok(shown)) => {
                let count = shown.matched.to_string();
                t_with("inventory.items.other", &[("count", &count)])
            }
            _ => t("risks.title"),
        })
    }

    /// Shows everything again.
    fn clear(self) {
        self.search.set(String::new());
    }

    /// The line that says what the risks on screen are searched for, when they are.
    fn narrowed_to(self) -> Option<impl IntoView> {
        let (search, matched, total) = self.shown.with(|shown| match shown {
            Some(Ok(shown)) if !shown.wanted.search.is_empty() => {
                Some((shown.wanted.search.clone(), shown.matched, shown.total))
            }
            _ => None,
        })?;
        // Of a search that nothing matches, no count is shown.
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
                    {t_with("inventory.filtered.search", &[("search", &search)])}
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
        "risks.column.title",
        "risks.column.likelihood",
        "risks.column.impact",
    ]
    .into_iter()
    .map(|key| t(key).into())
    .collect()
}

/// The list of risks with what stands above and below it, and the form that adds a risk while
/// `adding`.
#[component]
pub(in super::super) fn Panel(list: List, adding: RwSignal<bool>) -> impl IntoView {
    let show = show();
    let rows = Signal::derive(move || {
        let risks = list.shown.with(|shown| match shown {
            Some(Ok(shown)) => shown.items.clone(),
            _ => Vec::new(),
        });
        risks
            .into_iter()
            .map(|risk| {
                let id = risk.id;
                let title = risk.title;
                let title = ViewFn::from(move || {
                    let id = id.clone();
                    view! {
                        <span class="record-name">
                            <Button
                                label=title.clone()
                                kind=ButtonKind::Quiet
                                on_press=move |()| show.run(id.clone())
                            />
                        </span>
                    }
                });
                vec![
                    title,
                    ViewFn::from(move || rating(risk.likelihood, Likelihood::Unknown)),
                    ViewFn::from(move || rating(risk.impact, Impact::Unknown)),
                ]
            })
            .collect::<Vec<_>>()
    });
    let show_row = Callback::new(move |at: usize| {
        let id = list.shown.with_untracked(|shown| match shown {
            Some(Ok(shown)) => shown.items.get(at).map(|risk| risk.id.clone()),
            _ => None,
        });
        if let Some(id) = id {
            show.run(id);
        }
    });
    let state = Signal::derive(move || list.state());
    let retry = Callback::new(move |()| list.load());
    let search = Signal::derive(move || list.search.get());
    let nothing = Memo::new(move |_| {
        list.shown.with(
            |shown| matches!(shown, Some(Ok(shown)) if shown.matched == 0 && shown.total > 0),
        )
    });
    let something = Memo::new(move |_| !nothing.get());
    // Not while the page still shows the answer to what was asked before.
    let has_more = Memo::new(move |_| {
        let current = list.current.get();
        list.shown.with(|shown| {
            matches!(shown, Some(Ok(shown))
                if shown.items.len() < shown.matched && shown.wanted == current)
        })
    });
    let added = Callback::new(move |_: Risk| {
        adding.set(false);
        list.added();
    });

    view! {
        <PageStates
            state=state
            on_retry=retry
            retrying=list.retrying
            empty=|| {
                view! { <EmptyState icon=Icon::FilterX title=t("risks.empty") text=""/> }
            }
        >
            <div class="list-tools">
                <SearchField
                    label=t("inventory.search")
                    placeholder=t("inventory.search")
                    value=search
                    on_input=move |text| list.search.set(text)
                />
            </div>
            {move || list.narrowed_to()}
            <Card title=move || list.heading() hidden=nothing>
                <Table
                    name=t(TERMS.name)
                    columns=columns()
                    rows=rows
                    empty_text=t("risks.empty")
                    sortable=vec![0, 1, 2]
                    sorted=list.sorted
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
        {move || {
            adding
                .get()
                .then(|| {
                    view! {
                        <RiskForm
                            risk=None
                            on_close=Callback::new(move |()| adding.set(false))
                            on_saved=added
                        />
                    }
                })
        }}
        <Messages list=list/>
    }
}

/// The message about the list, such as that a risk was added. It stands also while the list is on
/// its way.
#[component]
fn Messages(list: List) -> impl IntoView {
    let quiet = Memo::new(move |_| list.said.get().is_none());
    view! {
        <ToastStack>
            <Toast
                text=move || {
                    list.said
                        .get()
                        .map(|said| match said {
                            Said::Added => t("risks.added"),
                            Said::NoMore => t("inventory.more.failed"),
                        })
                        .unwrap_or_default()
                }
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
