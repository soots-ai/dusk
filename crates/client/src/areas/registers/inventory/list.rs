//! What the inventory list is searched, filtered and sorted by, and the part of it that the page
//! has. The server searches, filters, sorts and counts: this says what is asked and shows the
//! answer. See docs/inventory.md.

use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{ask, Choice, Criticality, Failure, Item, Kind};
use crate::{
    capability::{Capabilities, Capability},
    components::{
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        empty_state::EmptyState,
        select::Select,
        table::{Direction, SearchField, Sort},
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    page_states::State,
};

const LIST: &str = "/api/inventory";
const SAVED: &str = "/api/inventory/saved-view";
/// How long the page waits for more typing before it searches, in milliseconds.
const TYPING_MS: u32 = 250;
/// How long a message that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 2_600;
/// The kinds in the order in which the filter offers them.
const KINDS: [Kind; 4] = [Kind::operation, Kind::system, Kind::data, Kind::third_party];
/// The column that sorts: the name.
const NAME: usize = 0;

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Order {
    Asc,
    Desc,
}

/// Which records the list is narrowed to by when they were last confirmed.
#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Confirmation {
    Overdue,
}

impl Choice for Confirmation {
    const ALL: &'static [Self] = &[Self::Overdue];

    fn key(self) -> &'static str {
        match self {
            Self::Overdue => "inventory.confirmed.not-in-12-months",
        }
    }
}

/// What the list is narrowed to and how it is sorted, as the server reads and keeps it.
#[derive(Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
struct Wanted {
    search: String,
    r#type: Option<Kind>,
    criticality: Option<Criticality>,
    confirmed: Option<Confirmation>,
    order: Option<Order>,
}

impl Wanted {
    fn sort(&self) -> Option<Sort> {
        self.order.map(|order| Sort {
            column: NAME,
            direction: match order {
                Order::Asc => Direction::Ascending,
                Order::Desc => Direction::Descending,
            },
        })
    }

    /// The request for the records from `from` on. Only what has a value is sent.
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
        let kind = self
            .r#type
            .map(|kind| part("inventory.column.type", kind.key()));
        let criticality = self
            .criticality
            .map(|value| part("inventory.column.criticality", value.key()));
        let confirmed = self
            .confirmed
            .map(|value| part("inventory.column.last-confirmed", value.key()));
        let search = (!self.search.is_empty())
            .then(|| t_with("inventory.filtered.search", &[("search", &self.search)]));
        [kind, criticality, confirmed, search]
            .into_iter()
            .flatten()
            .collect()
    }
}

/// What a request for the list says.
#[derive(Serialize)]
struct Asked<'a> {
    #[serde(flatten)]
    wanted: &'a Wanted,
    /// How many records the page has already.
    from: String,
}

/// One answer of the list.
#[derive(Deserialize)]
struct Answer {
    items: Vec<Item>,
    /// Left out when no record matches.
    #[serde(default)]
    matched: usize,
    total: usize,
}

/// What the page has of the list.
pub(super) struct Shown {
    /// What was asked for.
    wanted: Wanted,
    pub(super) items: Vec<Item>,
    /// How many records match.
    matched: usize,
    /// How many records there are.
    total: usize,
}

/// What a message says after the view was saved or cleared, or when something could not be had.
#[derive(Clone, Copy, PartialEq)]
enum Said {
    Saved,
    NotSaved,
    Cleared,
    NotRemoved,
    NoMore,
}

impl Said {
    fn text(self) -> String {
        t(match self {
            Self::Saved => "inventory.view.saved",
            Self::NotSaved => "inventory.error.not-saved",
            Self::Cleared => "inventory.view.cleared",
            Self::NotRemoved => "inventory.view.not-cleared",
            Self::NoMore => "inventory.more.failed",
        })
    }

    fn failed(self) -> bool {
        !matches!(self, Self::Saved | Self::Cleared)
    }
}

/// The list of one page: what is asked of the server, and what it answered.
#[derive(Clone, Copy)]
pub(super) struct List {
    pub(super) shown: RwSignal<Option<Result<Shown, Failure>>>,
    /// The search and the filters. The order is in `sorted`.
    filters: RwSignal<Wanted>,
    /// How the table says it is sorted.
    pub(super) sorted: RwSignal<Option<Sort>>,
    /// What the person saved for next time.
    saved: RwSignal<Option<Wanted>>,
    /// What the controls ask for now.
    current: Memo<Wanted>,
    /// What was saved has been asked for, and is in the controls when there is an answer.
    ready: RwSignal<bool>,
    /// What was saved could not be had: it is not known.
    saved_unknown: RwSignal<bool>,
    /// What was saved is being asked for.
    asking_saved: RwSignal<bool>,
    /// The number of the newest request for the list: the answer to an older one is dropped.
    newest: StoredValue<u64>,
    /// The next part of the list is on its way.
    loading_more: RwSignal<bool>,
    /// The list is asked for again after a failure.
    pub(super) retrying: RwSignal<bool>,
    said: RwSignal<Option<Said>>,
    /// The number of the newest message: only its own time takes it away.
    messages: StoredValue<u64>,
}

impl List {
    /// Asks what the person saved, and then for the list, again whenever the controls change.
    pub(super) fn new() -> Self {
        let filters = RwSignal::new(Wanted::default());
        let sorted = RwSignal::new(None::<Sort>);
        let current = Memo::new(move |_| Wanted {
            order: sorted.get().map(|sort| match sort.direction {
                Direction::Ascending => Order::Asc,
                Direction::Descending => Order::Desc,
            }),
            ..filters.get()
        });
        let list = Self {
            shown: RwSignal::new(None),
            filters,
            sorted,
            saved: RwSignal::new(None),
            current,
            ready: RwSignal::new(false),
            saved_unknown: RwSignal::new(false),
            asking_saved: RwSignal::new(false),
            newest: StoredValue::new(0),
            loading_more: RwSignal::new(false),
            retrying: RwSignal::new(false),
            said: RwSignal::new(None),
            messages: StoredValue::new(0),
        };

        list.ask_saved();
        let query = Memo::new(move |_| list.ready.get().then(|| current.get()));
        Effect::new(move |_| {
            // Read, not only tracked: a memo that was never read follows nothing.
            if query.get().is_some() {
                list.load();
            }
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
            if answered && list.saved_unknown.get_untracked() {
                list.ask_saved();
            }
        });
        list
    }

    /// Asks what the person saved, and puts it into the controls. Without an answer the list
    /// opens with everything, and the page says that the saved view is missing.
    fn ask_saved(self) {
        if self.asking_saved.get_untracked() {
            return;
        }
        self.asking_saved.set(true);
        spawn_local(async move {
            let answer = ask::<Option<Wanted>>(Request::get(SAVED).build()).await;
            // The page may be gone by now.
            let Some(ready) = self.ready.try_get_untracked() else {
                return;
            };
            self.asking_saved.set(false);
            // Saved or cleared in the meantime: this answer is old.
            if ready && !self.saved_unknown.get_untracked() {
                return;
            }
            self.saved_unknown.set(answer.is_err());
            if let Ok(kept) = answer {
                if let Some(kept) = &kept {
                    self.sorted.set(kept.sort());
                    self.filters.set(kept.clone());
                }
                self.saved.set(kept);
            }
            self.ready.set(true);
        });
    }

    /// Asks for the first part of the list.
    pub(super) fn load(self) {
        if !self.ready.get_untracked() {
            return;
        }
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
                // A record that was added in the meantime moves the others on.
                let new: Vec<Item> = answer
                    .items
                    .into_iter()
                    .filter(|item| shown.items.iter().all(|had| had.id != item.id))
                    .collect();
                shown.items.extend(new);
            });
        });
    }

    /// Keeps what the controls ask for, for the next time.
    fn save(self) {
        let wanted = self.current.get_untracked();
        spawn_local(async move {
            let answer = ask::<Wanted>(Request::put(SAVED).json(&wanted)).await;
            if answer.is_ok() {
                let _ = self.saved.try_set(Some(wanted));
                let _ = self.saved_unknown.try_set(false);
                self.say(Said::Saved);
            } else {
                self.say(Said::NotSaved);
            }
        });
    }

    /// Shows everything and forgets what was saved.
    fn clear(self) {
        self.filters.set(Wanted::default());
        self.sorted.set(None);
        spawn_local(async move {
            let answer = ask::<Option<Wanted>>(Request::delete(SAVED).build()).await;
            if answer.is_ok() {
                let _ = self.saved.try_set(None);
                let _ = self.saved_unknown.try_set(false);
                self.say(Said::Cleared);
            } else {
                self.say(Said::NotRemoved);
            }
        });
    }

    /// A confirmation goes by itself; a failure stays until the person closes it.
    fn say(self, message: Said) {
        let Some(number) = self.messages.try_get_value().map(|number| number + 1) else {
            return;
        };
        self.messages.set_value(number);
        self.said.set(Some(message));
        if !message.failed() {
            spawn_local(async move {
                TimeoutFuture::new(CONFIRMED_MS).await;
                if self.messages.try_get_value() == Some(number) {
                    self.said.set(None);
                }
            });
        }
    }

    /// Where the list stands. It is empty when there are no records at all.
    pub(super) fn state(self) -> State {
        self.shown
            .with(|shown| State::of(shown.as_ref(), |shown| shown.total == 0))
    }

    /// How many records there are, once that is known.
    pub(super) fn total(self) -> Option<u32> {
        self.shown.with(|shown| match shown {
            Some(Ok(shown)) => u32::try_from(shown.total).ok(),
            _ => None,
        })
    }

    /// How many records match, in words. The name of the list until that is known.
    pub(super) fn heading(self) -> String {
        self.shown.with(|shown| match shown {
            Some(Ok(shown)) if shown.matched == 1 => t("inventory.items.one"),
            Some(Ok(shown)) => {
                let count = shown.matched.to_string();
                t_with("inventory.items.other", &[("count", &count)])
            }
            _ => t("inventory.title"),
        })
    }

    /// There are records, and none of them matches.
    pub(super) fn nothing_matches(self) -> Memo<bool> {
        Memo::new(move |_| {
            self.shown.with(
                |shown| matches!(shown, Some(Ok(shown)) if shown.matched == 0 && shown.total > 0),
            )
        })
    }

    /// The search, the filters and what the list is narrowed to: what stands above the list.
    pub(super) fn tools(self) -> impl IntoView {
        let open = RwSignal::new(false);
        let search = Signal::derive(move || self.filters.with(|filters| filters.search.clone()));
        let active = Memo::new(move |_| self.filters.with(|filters| filters.described().len()));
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
        let ready = Memo::new(move |_| self.ready.get());
        // A memo: another failed try leaves the button, and the focus on it, where they are.
        let unknown = Memo::new(move |_| self.saved_unknown.get());

        move || {
            ready.get().then(|| {
                view! {
                    {move || {
                        unknown
                            .get()
                            .then(|| {
                                view! {
                                    <div class="list-unloaded">
                                        <Banner
                                            text=t("inventory.view.not-loaded")
                                            kind=MessageKind::Error
                                            close_label=t("inventory.view.retry")
                                            on_close=move |()| self.ask_saved()
                                            loading=self.asking_saved
                                        />
                                    </div>
                                }
                            })
                    }}
                    <div class="list-tools">
                        <SearchField
                            label=t("inventory.search")
                            placeholder=t("inventory.search")
                            value=search
                            on_input=move |text| {
                                self.filters.update(|filters| filters.search = text)
                            }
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
            })
        }
    }

    /// One field for each filter, with what saves and clears them.
    fn panel(self) -> impl IntoView {
        let kind = Signal::derive(move || self.filters.with(|filters| filters.r#type));
        let criticality = Signal::derive(move || self.filters.with(|filters| filters.criticality));
        let confirmed = Signal::derive(move || self.filters.with(|filters| filters.confirmed));
        view! {
            <div class="list-filters">
                <div class="list-fields">
                    {filter(
                        "inventory.column.type",
                        "inventory.filter.all",
                        &KINDS,
                        kind,
                        move |kind| self.filters.update(|filters| filters.r#type = kind),
                    )}
                    {filter(
                        "inventory.column.criticality",
                        "inventory.filter.any",
                        Criticality::ALL,
                        criticality,
                        move |value| self.filters.update(|filters| filters.criticality = value),
                    )}
                    {filter(
                        "inventory.column.last-confirmed",
                        "inventory.filter.any",
                        Confirmation::ALL,
                        confirmed,
                        move |value| self.filters.update(|filters| filters.confirmed = value),
                    )}
                </div>
                <div class="list-panel-actions">
                    <Button
                        label=t("inventory.view.save")
                        icon=Icon::Bookmark
                        kind=ButtonKind::Outlined
                        small=true
                        on_press=move |()| self.save()
                    />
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

    /// The line that says what the records on screen are narrowed to, when they are.
    fn narrowed_to(self) -> Option<impl IntoView> {
        let (parts, kept, matched, total) = self.shown.with(|shown| {
            let Some(Ok(shown)) = shown else {
                return None;
            };
            let kept = self
                .saved
                .with(|saved| saved.as_ref() == Some(&shown.wanted));
            Some((shown.wanted.described(), kept, shown.matched, shown.total))
        })?;
        if parts.is_empty() {
            return None;
        }
        let title = if kept {
            t("inventory.filtered.saved")
        } else {
            t("inventory.filtered")
        };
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
                    <b>{title}</b>
                    " "
                    {parts.join(" · ")}
                    {counts
                        .map(|counts| view! { <span class="muted">" · " {counts}</span> })}
                </span>
                {(!kept)
                    .then(|| {
                        view! {
                            <span class="list-link">
                                <Button
                                    label=t("inventory.view.save")
                                    kind=ButtonKind::Quiet
                                    small=true
                                    on_press=move |()| self.save()
                                />
                            </span>
                        }
                    })}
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

    /// What stands below the list: that nothing matches, the control for more records and the
    /// messages.
    pub(super) fn below(self) -> impl IntoView {
        let nothing = self.nothing_matches();
        let something = Memo::new(move |_| !nothing.get());
        // Not while the page still shows the answer to what was asked before.
        let has_more = Memo::new(move |_| {
            let current = self.current.get();
            self.shown.with(|shown| {
                matches!(shown, Some(Ok(shown))
                    if shown.items.len() < shown.matched && shown.wanted == current)
            })
        });
        let quiet = Memo::new(move |_| self.said.get().is_none());
        view! {
            <EmptyState
                icon=Icon::FilterX
                title=t("inventory.no-match")
                text=t("inventory.no-match.text")
                hidden=something
            >
                <Button
                    label=t("inventory.show-everything")
                    kind=ButtonKind::Outlined
                    on_press=move |()| self.clear()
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
                                    loading=self.loading_more
                                    on_press=move |()| self.load_more()
                                />
                            </div>
                        }
                    })
            }}
            <ToastStack>
                <Toast
                    text=move || self.said.get().map(Said::text).unwrap_or_default()
                    kind=Signal::derive(move || {
                        if self.said.get().is_some_and(Said::failed) {
                            MessageKind::Error
                        } else {
                            MessageKind::Info
                        }
                    })
                    close_label=t("inventory.toast.close")
                    on_close=move |()| self.said.set(None)
                    hidden=quiet
                />
            </ToastStack>
        }
    }
}

/// The select of one filter: nothing, named by the text of `none`, or one of `values`.
pub(in super::super) fn filter<C: Choice>(
    label: &str,
    none: &str,
    values: &'static [C],
    chosen: Signal<Option<C>>,
    on_pick: impl Fn(Option<C>) + Send + Sync + 'static,
) -> impl IntoView {
    let none = t(none);
    let options: Vec<String> = std::iter::once(none.clone())
        .chain(values.iter().map(|value| t(value.key())))
        .collect();
    let texts = options.clone();
    let value = Signal::derive(move || {
        Some(
            chosen
                .get()
                .map_or_else(|| none.clone(), |value| t(value.key())),
        )
    });
    // The first option is nothing, and each after it one place further than its value.
    let pick = move |text: String| {
        let at = texts.iter().position(|option| *option == text);
        if let Some(at) = at {
            on_pick(at.checked_sub(1).and_then(|at| values.get(at).copied()));
        }
    };
    view! { <Select label=t(label) options=options value=value on_change=pick/> }
}
