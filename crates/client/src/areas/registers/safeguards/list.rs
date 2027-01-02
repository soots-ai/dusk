//! The part of the list of safeguards that the page has, and what stands around it. The server
//! counts and gives it in parts. See docs/safeguards.md.

use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local, text_prop::TextProp};
use serde::Deserialize;

use super::{
    ask, show, Choice, Failure, Field, Safeguard, SafeguardForm, CONFIRMED_MS, TERMS,
};
use crate::{
    capability::{Capabilities, Capability},
    components::{
        banner::MessageKind,
        button::{Button, ButtonKind},
        card::Card,
        empty_state::EmptyState,
        table::Table,
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    page_states::{PageStates, State},
};

/// A safeguard as the list shows it.
#[derive(Clone, Deserialize)]
struct Entry {
    id: String,
    title: String,
    area: Field,
    /// How many risks it addresses.
    risks: usize,
}

/// One answer of the list.
#[derive(Deserialize)]
struct Answer {
    items: Vec<Entry>,
    total: usize,
}

/// What a message says after a safeguard was added, or when more could not be had.
#[derive(Clone, Copy, PartialEq)]
enum Said {
    Added,
    NoMore,
}

/// The list of one page: what the server answered.
#[derive(Clone, Copy)]
pub(in super::super) struct List {
    shown: RwSignal<Option<Result<Answer, Failure>>>,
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

/// The request for the safeguards from `from` on.
async fn part(from: usize) -> Result<Answer, Failure> {
    ask(Request::get(&format!("/api/safeguards?from={from}")).build()).await
}

impl List {
    /// Asks for the list.
    pub(in super::super) fn new() -> Self {
        let list = Self {
            shown: RwSignal::new(None),
            newest: StoredValue::new(0),
            loading_more: RwSignal::new(false),
            retrying: RwSignal::new(false),
            said: RwSignal::new(None),
            messages: StoredValue::new(0),
        };
        Effect::new(move |_| list.load());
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
        let number = self.newest.get_value() + 1;
        self.newest.set_value(number);
        self.loading_more.set(false);
        let failed = self
            .shown
            .with_untracked(|shown| matches!(shown, Some(Err(_))));
        self.retrying.set(failed);
        spawn_local(async move {
            let answer = part(0).await;
            if self.newest.try_get_value() != Some(number) {
                return;
            }
            let _ = self.retrying.try_set(false);
            let _ = self.shown.try_set(Some(answer));
        });
    }

    /// Asks for the part of the list after what the page has.
    fn load_more(self) {
        if self.loading_more.get_untracked() {
            return;
        }
        let had = self.shown.with_untracked(|shown| match shown {
            Some(Ok(shown)) => Some(shown.items.len()),
            _ => None,
        });
        let Some(from) = had else {
            return;
        };
        let number = self.newest.get_value();
        self.loading_more.set(true);
        spawn_local(async move {
            let answer = part(from).await;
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
                if shown.items.len() != from {
                    return;
                }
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

    /// A safeguard was added: says so, and asks the server where it stands.
    fn added(self) {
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

    /// Where the list stands. It is empty when there are no safeguards at all.
    pub(in super::super) fn state(self) -> State {
        self.shown
            .with(|shown| State::of(shown.as_ref(), |shown| shown.total == 0))
    }

    /// How many safeguards there are, once that is known.
    pub(in super::super) fn total(self) -> Option<u32> {
        self.shown.with(|shown| match shown {
            Some(Ok(shown)) => u32::try_from(shown.total).ok(),
            _ => None,
        })
    }

    /// How many safeguards there are, in words.
    fn heading(self) -> String {
        match self.total() {
            Some(1) => t("inventory.items.one"),
            Some(total) => t_with("inventory.items.other", &[("count", &total.to_string())]),
            None => t(TERMS.name),
        }
    }
}

/// The headings of the list.
fn columns() -> Vec<TextProp> {
    [
        "safeguards.column.title",
        "safeguards.column.area",
        "safeguards.column.risks",
    ]
    .into_iter()
    .map(|key| t(key).into())
    .collect()
}

/// The list of safeguards with what stands below it, and the form that adds one while `adding`.
#[component]
pub(in super::super) fn Panel(list: List, adding: RwSignal<bool>) -> impl IntoView {
    // A link made elsewhere changes what the list says: it is asked for again when it shows.
    if list.shown.with_untracked(Option::is_some) {
        list.load();
    }
    let show = show();
    let rows = Signal::derive(move || {
        let safeguards = list.shown.with(|shown| match shown {
            Some(Ok(shown)) => shown.items.clone(),
            _ => Vec::new(),
        });
        safeguards
            .into_iter()
            .map(|safeguard| {
                let id = safeguard.id;
                let title = safeguard.title;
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
                    ViewFn::from(move || t(safeguard.area.key())),
                    ViewFn::from(move || safeguard.risks.to_string()),
                ]
            })
            .collect::<Vec<_>>()
    });
    let show_row = Callback::new(move |at: usize| {
        let id = list.shown.with_untracked(|shown| match shown {
            Some(Ok(shown)) => shown.items.get(at).map(|safeguard| safeguard.id.clone()),
            _ => None,
        });
        if let Some(id) = id {
            show.run(id);
        }
    });
    let state = Signal::derive(move || list.state());
    let retry = Callback::new(move |()| list.load());
    let has_more = Memo::new(move |_| {
        list.shown.with(
            |shown| matches!(shown, Some(Ok(shown)) if shown.items.len() < shown.total),
        )
    });
    let added = Callback::new(move |_: Safeguard| {
        adding.set(false);
        list.added();
    });

    view! {
        <PageStates
            state=state
            on_retry=retry
            retrying=list.retrying
            empty=|| {
                view! { <EmptyState icon=Icon::ShieldCheck title=t("safeguards.empty") text=""/> }
            }
        >
            <Card title=move || list.heading()>
                <Table
                    name=t(TERMS.name)
                    columns=columns()
                    rows=rows
                    empty_text=t("safeguards.empty")
                    on_row_press=show_row
                />
            </Card>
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
                        <SafeguardForm
                            safeguard=None
                            on_close=Callback::new(move |()| adding.set(false))
                            on_saved=added
                        />
                    }
                })
        }}
        <Messages list=list/>
    }
}

/// The message about the list, such as that a safeguard was added. It stands also while the list
/// is on its way.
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
                            Said::Added => t("safeguards.added"),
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
