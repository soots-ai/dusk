//! The security events in the settings: the list, the check of the whole chain and the export of
//! a checkpoint. The server searches, filters, sorts, checks and exports: this says what is asked
//! and shows the answer. See `docs/security-events.md`.

use std::pin::pin;

use futures::future::{select, Either};
use gloo_net::http::RequestBuilder;
use gloo_timers::future::TimeoutFuture;
use leptos::{html::A, prelude::*, task::spawn_local};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

use super::Area;
use crate::{
    capability::{Capabilities, Capability},
    components::{
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        card::Card,
        date_field::DateField,
        empty_state::EmptyState,
        save_json,
        select::Select,
        table::{Direction, SearchField, Sort, Table},
        toast::{Toast, ToastStack},
        SaveLink,
    },
    i18n::{t, t_with},
    icons::Icon,
    sign_in::{self, SessionCheck},
};

/// How long a toast that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 2_600;
/// How long the page waits for a check of the whole chain, in milliseconds: longer than the
/// server takes at most.
const VERIFY_LIMIT_MS: u32 = 310_000;
/// How long the page waits for a checkpoint, in milliseconds: longer than the server takes at
/// most, so that it does not give up on an export that is then recorded.
const EXPORT_LIMIT_MS: u32 = 35_000;

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/security_events/en.json"),
        include_str!("../../locales/security_events/nl.json"),
    ],
    ..Area::EMPTY
};

/// What narrows the list. An empty text narrows nothing.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
struct Filters {
    search: String,
    /// The email address of the acting person.
    person: String,
    /// The action's key.
    action: String,
    /// The first day, as `2026-03-14`.
    from: String,
    /// The last day.
    to: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Column {
    When,
    Who,
    Action,
    Detail,
    Hash,
}

/// The columns, from left to right.
const COLUMNS: [Column; 5] = [
    Column::When,
    Column::Who,
    Column::Action,
    Column::Detail,
    Column::Hash,
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Order {
    Asc,
    Desc,
}

/// What the client asks the server for.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Query {
    #[serde(flatten)]
    filters: Filters,
    sort: Option<Column>,
    order: Option<Order>,
    /// The language of the page, whose words the server searches and sorts by.
    lang: String,
}

impl Query {
    fn new(filters: Filters, sorted: Option<Sort>, lang: String) -> Self {
        let sort = sorted.and_then(|sort| COLUMNS.get(sort.column).copied());
        let order = sorted.map(|sort| match sort.direction {
            Direction::Ascending => Order::Asc,
            Direction::Descending => Order::Desc,
        });
        Self {
            filters,
            sort,
            order,
            lang,
        }
    }

    /// The parameters of the request: what has a value.
    fn parameters(&self) -> Vec<(String, String)> {
        let Ok(Value::Object(fields)) = serde_json::to_value(self) else {
            return Vec::new();
        };
        fields
            .into_iter()
            .filter_map(|(name, value)| match value {
                Value::String(value) if !value.is_empty() => Some((name, value)),
                _ => None,
            })
            .collect()
    }
}

/// One event as the server gives it. Keys are put into words here.
#[derive(Clone, Deserialize)]
struct Event {
    when: String,
    who: Option<String>,
    console: bool,
    action: String,
    capability: Option<String>,
    detail: String,
    hash: String,
}

#[derive(Clone, Deserialize)]
struct Listed {
    events: Vec<Event>,
    total: usize,
    people: Vec<String>,
    actions: Vec<String>,
}

/// What a check of the chain found: how many events it has, or the first number that fails.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Verdict {
    Verified(u64),
    Changed(i64),
    Gap(i64),
}

/// A checkpoint as the server gives it, and as the file holds it.
#[derive(Deserialize, Serialize)]
struct Checkpoint {
    sequence: i64,
    hash: String,
    time: String,
    exported_by: String,
}

/// Saves the checkpoint as a file. `false`: it could not.
fn download(link: NodeRef<A>, checkpoint: &Checkpoint) -> bool {
    let name = format!("dusk-checkpoint-{}.json", checkpoint.sequence);
    serde_json::to_string_pretty(checkpoint)
        .is_ok_and(|file| save_json(link, &name, &format!("{file}\n")))
}

/// What a request led to.
enum Answer<T> {
    Got(T),
    /// The person may not read the events, or not any more.
    Refused,
    /// There is no session: the browser belongs at this address.
    Leave(&'static str),
    Failed,
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

async fn ask(parameters: Vec<(String, String)>) -> Answer<Listed> {
    let parameters = parameters
        .iter()
        .map(|(name, value)| (name.as_str(), value));
    let request = gloo_net::http::Request::get("/api/security-events").query(parameters);
    send(request, sign_in::LIMIT_MS).await
}

async fn send<T: DeserializeOwned>(request: RequestBuilder, limit_ms: u32) -> Answer<T> {
    let answer = async {
        let Ok(response) = request.send().await else {
            return Answer::Failed;
        };
        if response.status() == 200 {
            let got = response.json::<T>().await;
            return got.map_or(Answer::Failed, Answer::Got);
        }
        let Ok(refusal) = response.json::<Refusal>().await else {
            return Answer::Failed;
        };
        if refusal.reason == "not_allowed" {
            return Answer::Refused;
        }
        sign_in::destination(response.status(), &refusal.reason)
            .map_or(Answer::Failed, Answer::Leave)
    };
    match select(pin!(answer), TimeoutFuture::new(limit_ms)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Answer::Failed,
    }
}

/// A key without a text reads as its own words.
fn plain(key: &str) -> String {
    let spaced = key.replace(['.', '_'], " ");
    let mut letters = spaced.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}

fn words(text_key: String, key: &str) -> String {
    let text = t(&text_key);
    if text == text_key {
        plain(key)
    } else {
        text
    }
}

fn action_words(key: &str) -> String {
    words(format!("events.action.{key}"), key)
}

/// The cells of one row, as texts, in the order of [`COLUMNS`].
fn cells(event: &Event) -> [String; 5] {
    let who = event.who.clone().unwrap_or_else(|| {
        if event.console {
            t("events.who.console")
        } else {
            t("events.who.unknown")
        }
    });
    let capability = event.capability.as_deref();
    let capability = capability.map(|key| words(format!("events.capability.{key}"), key));
    let detail: Vec<String> = capability
        .into_iter()
        .chain(Some(event.detail.clone()).filter(|detail| !detail.is_empty()))
        .collect();
    [
        event.when.clone(),
        who,
        action_words(&event.action),
        detail.join(", "),
        event.hash.clone(),
    ]
}

fn row(event: &Event) -> Vec<ViewFn> {
    let [when, who, action, detail, hash] = cells(event);
    let text = |text: String| ViewFn::from(move || text.clone());
    let code = ViewFn::from(move || view! { <code class="events-hash">{hash.clone()}</code> });
    vec![text(when), text(who), text(action), text(detail), code]
}

fn items(count: usize) -> String {
    if count == 1 {
        t("events.items.one")
    } else {
        t_with("events.items.other", &[("count", &count.to_string())])
    }
}

/// What the list is filtered by, each part in words.
fn described(filters: &Filters) -> Vec<String> {
    let action = Some(&filters.action)
        .filter(|key| !key.is_empty())
        .map(|key| action_words(key));
    let mut parts: Vec<String> = [
        ("events.filter.person", filters.person.clone()),
        ("events.filter.action", action.unwrap_or_default()),
        ("events.filter.from", filters.from.clone()),
        ("events.filter.to", filters.to.clone()),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_empty())
    .map(|(label, value)| {
        t_with(
            "events.filtered.part",
            &[("label", &t(label)), ("value", &value)],
        )
    })
    .collect();
    if !filters.search.is_empty() {
        let search = [("search", filters.search.as_str())];
        parts.push(t_with("events.filtered.search", &search));
    }
    parts
}

/// Where this browser keeps the filters of the person with the id `person`.
fn storage_key(person: &str) -> String {
    format!("dusk-events-filters-{person}")
}

/// The browser's storage, when it can be used.
fn storage() -> Option<leptos::web_sys::Storage> {
    window().local_storage().ok().flatten()
}

fn stored(person: &str) -> Option<Filters> {
    let text = storage()?.get_item(&storage_key(person)).ok().flatten()?;
    serde_json::from_str(&text).ok()
}

/// Keeps `filters` for the person, or forgets what was kept. `false`: the browser did not.
fn store(person: &str, filters: Option<&Filters>) -> bool {
    let Some(storage) = storage() else {
        // Without storage nothing is kept, so there is nothing to forget.
        return filters.is_none();
    };
    let key = storage_key(person);
    match filters {
        Some(filters) => {
            serde_json::to_string(filters).is_ok_and(|text| storage.set_item(&key, &text).is_ok())
        }
        None => storage.remove_item(&key).is_ok(),
    }
}

/// What a toast says after the filters were kept or cleared, or after a check of the chain or an
/// export.
#[derive(Clone, Copy, PartialEq)]
enum Said {
    Saved,
    NotSaved,
    Cleared,
    NotRemoved,
    Checked(Verdict),
    NotChecked,
    Exported,
    NotExported,
}

impl Said {
    fn text(self) -> String {
        let at = |key, number: i64| t_with(key, &[("value", &number.to_string())]);
        match self {
            Self::Saved => t("events.save.done"),
            Self::NotSaved => t("events.save.failed"),
            Self::Cleared => t("events.clear.done"),
            Self::NotRemoved => t("events.clear.failed"),
            Self::Checked(Verdict::Verified(events)) => {
                t_with("events.verify.done", &[("count", &events.to_string())])
            }
            Self::Checked(Verdict::Changed(number)) => at("events.verify.changed", number),
            Self::Checked(Verdict::Gap(number)) => at("events.verify.gap", number),
            Self::NotChecked => t("events.verify.failed"),
            Self::Exported => t("events.checkpoint.done"),
            Self::NotExported => t("events.checkpoint.failed"),
        }
    }

    fn failed(self) -> bool {
        !matches!(
            self,
            Self::Saved | Self::Cleared | Self::Checked(Verdict::Verified(_)) | Self::Exported
        )
    }
}

/// The section "Security events": the list, or that it is not for this person.
#[component]
pub fn SecurityEvents() -> impl IntoView {
    let person: Capabilities = expect_context();
    let allowed = Memo::new(move |_| person.allows(Some(Capability::ReadSecurityEvents)));

    move || {
        allowed.get().map(|allowed| {
            if allowed {
                view! { <List/> }.into_any()
            } else {
                refused().into_any()
            }
        })
    }
}

fn refused() -> impl IntoView {
    view! {
        <Card
            title=t("settings.events.title")
            description=Some(t("events.refused.description"))
        >
            <p class="events-muted">{t("events.refused")}</p>
        </Card>
    }
}

#[component]
fn List() -> impl IntoView {
    let session: SessionCheck = expect_context();
    let filters = RwSignal::new(Filters::default());
    let saved = RwSignal::new(None::<Filters>);
    // The signed in person, once the filters they kept are in place.
    let reader = RwSignal::new(None::<String>);
    let sorted = RwSignal::new(None::<Sort>);
    let open = RwSignal::new(false);
    let listed = RwSignal::new(None::<Listed>);
    let refusal = RwSignal::new(false);
    let failed = RwSignal::new(false);
    let loading = RwSignal::new(false);
    // The number of the newest request: the answer to an older one is dropped.
    let newest = StoredValue::new(0_u64);
    let said = RwSignal::new(None::<Said>);
    // The number of the newest toast: only its own time takes it away.
    let toasts = StoredValue::new(0_u64);
    let lang = document()
        .document_element()
        .and_then(|root| root.get_attribute("lang"))
        .unwrap_or_default();

    Effect::new(move |_| {
        let Some(id) = session.person().get() else {
            return;
        };
        if reader.get_untracked().as_ref() != Some(&id) {
            let kept = stored(&id);
            saved.set(kept.clone());
            filters.set(kept.unwrap_or_default());
            reader.set(Some(id));
        }
    });

    let query = Memo::new(move |_| {
        reader.get()?;
        Some(Query::new(filters.get(), sorted.get(), lang.clone()))
    });
    let load = move || {
        let Some(query) = query.get_untracked() else {
            return;
        };
        let number = newest.get_value() + 1;
        newest.set_value(number);
        loading.set(true);
        spawn_local(async move {
            let answer = ask(query.parameters()).await;
            // Nothing is there any more when the person left the page in the meantime.
            if newest.try_get_value() != Some(number) {
                return;
            }
            loading.set(false);
            match answer {
                Answer::Got(answer) => {
                    failed.set(false);
                    listed.set(Some(answer));
                }
                Answer::Refused => refusal.set(true),
                // Fails only for an address that is none, which these are not.
                Answer::Leave(address) => {
                    let _ = window().location().replace(address);
                }
                // The events on screen would not be those asked for.
                Answer::Failed => {
                    listed.set(None);
                    failed.set(true);
                }
            }
        });
    };
    Effect::new(move |_| {
        query.track();
        load();
    });

    // A confirmation goes by itself; a failure stays until the person closes it.
    let say = move |message: Said| {
        let number = toasts.get_value() + 1;
        toasts.set_value(number);
        said.set(Some(message));
        if !message.failed() {
            spawn_local(async move {
                TimeoutFuture::new(CONFIRMED_MS).await;
                if toasts.try_get_value() == Some(number) {
                    said.set(None);
                }
            });
        }
    };
    let save = Callback::new(move |()| {
        if let Some(person) = reader.get_untracked() {
            let now = filters.get_untracked();
            if store(&person, Some(&now)) {
                saved.set(Some(now));
                say(Said::Saved);
            } else {
                say(Said::NotSaved);
            }
        }
    });
    let clear = Callback::new(move |()| {
        filters.set(Filters::default());
        if let Some(person) = reader.get_untracked() {
            if store(&person, None) {
                saved.set(None);
                say(Said::Cleared);
            } else {
                say(Said::NotRemoved);
            }
        }
    });

    let verifying = RwSignal::new(false);
    let verify = Callback::new(move |()| {
        verifying.set(true);
        said.set(None);
        spawn_local(async move {
            let request = gloo_net::http::Request::post("/api/security-events/verify");
            let answer = send(request, VERIFY_LIMIT_MS).await;
            // Nothing is there any more when the person left the page in the meantime.
            if verifying.try_get_untracked().is_none() {
                return;
            }
            verifying.set(false);
            match answer {
                Answer::Got(verdict) => say(Said::Checked(verdict)),
                Answer::Refused => refusal.set(true),
                // Fails only for an address that is none, which these are not.
                Answer::Leave(address) => {
                    let _ = window().location().replace(address);
                }
                Answer::Failed => say(Said::NotChecked),
            }
        });
    });

    let exporting = RwSignal::new(false);
    let link = NodeRef::<A>::new();
    let export = Callback::new(move |()| {
        exporting.set(true);
        said.set(None);
        spawn_local(async move {
            let request = gloo_net::http::Request::post("/api/security-events/checkpoint");
            let answer = send::<Checkpoint>(request, EXPORT_LIMIT_MS).await;
            // Nothing is there any more when the person left the page in the meantime.
            if exporting.try_get_untracked().is_none() {
                return;
            }
            exporting.set(false);
            match answer {
                Answer::Got(checkpoint) => {
                    if download(link, &checkpoint) {
                        say(Said::Exported);
                    } else {
                        say(Said::NotExported);
                    }
                    // The export is an event of the list.
                    load();
                }
                Answer::Refused => refusal.set(true),
                // Fails only for an address that is none, which these are not.
                Answer::Leave(address) => {
                    let _ = window().location().replace(address);
                }
                Answer::Failed => say(Said::NotExported),
            }
        });
    });

    let search = Signal::derive(move || filters.with(|filters| filters.search.clone()));
    let active = Memo::new(move |_| filters.with(|filters| described(filters).len()));
    let filters_label = move || match active.get() {
        0 => t("events.filters"),
        count => t_with("events.filters.count", &[("count", &count.to_string())]),
    };
    let chevron = Signal::derive(move || {
        Some(if open.get() {
            Icon::ChevronUp
        } else {
            Icon::SlidersHorizontal
        })
    });

    let summary = move || {
        let parts = filters.with(described);
        let (shown, total) = listed.with(|listed| {
            let listed = listed.as_ref()?;
            Some((listed.events.len(), listed.total))
        })?;
        if parts.is_empty() {
            return None;
        }
        let kept = saved.with(|saved| saved.as_ref() == Some(&filters.get()));
        let title = if kept {
            t("events.filtered.saved")
        } else {
            t("events.filtered")
        };
        let counts = t_with(
            "events.filtered.shown",
            &[("shown", &shown.to_string()), ("total", &total.to_string())],
        );
        Some(view! {
            <div class="events-filtered" aria-live="polite">
                {Icon::Funnel.draw("events-filtered-icon")}
                <span>
                    <b>{title}</b>
                    " "
                    {parts.join(" · ")}
                    " "
                    <span class="events-muted">"· " {counts}</span>
                </span>
                {(!kept)
                    .then(|| {
                        view! {
                            <span class="events-link">
                                <Button
                                    label=t("events.save")
                                    kind=ButtonKind::Quiet
                                    small=true
                                    on_press=save
                                />
                            </span>
                        }
                    })}
                <Button
                    label=t("events.remove")
                    icon=Icon::X
                    icon_only=true
                    kind=ButtonKind::Quiet
                    small=true
                    attr:title=t("events.show-everything")
                    on_press=clear
                />
            </div>
        })
    };

    // Memos, so that a new answer leaves the table and the focus on its headings where they are.
    let none = Memo::new(move |_| {
        listed.with(|listed| {
            listed
                .as_ref()
                .is_some_and(|listed| listed.events.is_empty())
        })
    });
    let no_table = Memo::new(move |_| {
        listed.with(|listed| {
            listed
                .as_ref()
                .is_none_or(|listed| listed.events.is_empty())
        })
    });
    let no_empty_state = Memo::new(move |_| !none.get());
    let no_banner = Memo::new(move |_| !failed.get());
    let count = move || {
        items(listed.with(|listed| listed.as_ref().map_or(0, |listed| listed.events.len())))
    };
    let rows = Signal::derive(move || {
        listed.with(|listed| {
            let events = listed.iter().flat_map(|listed| &listed.events);
            events.map(row).collect::<Vec<_>>()
        })
    });
    let columns = [
        "events.column.when",
        "events.column.who",
        "events.column.action",
        "events.column.detail",
        "events.column.hash",
    ];

    let toolbar = move || {
        view! {
            <div class="events-tools">
                <SearchField
                    label=t("events.search")
                    placeholder=t("events.search")
                    value=search
                    on_input=move |text| filters.update(|filters| filters.search = text)
                />
                <Button
                    label=filters_label
                    icon=chevron
                    kind=ButtonKind::Outlined
                    attr:aria-expanded=move || open.get().to_string()
                    on_press=move |()| open.update(|open| *open = !*open)
                />
            </div>
            {move || open.get().then(|| view! { <Panel filters listed save clear/> })}
            {summary}
        }
        .into_any()
    };
    // In place of the events, while they are on their way or when they could not be had.
    let waiting = move || {
        view! {
            <Banner
                text=t("events.failed")
                kind=MessageKind::Error
                close_label=t("events.retry")
                on_close=move |()| load()
                loading=loading
                hidden=no_banner
            />
            {move || {
                (!failed.get() && listed.with(Option::is_none))
                    .then(|| view! { <p class="state">{t("events.loading")}</p> })
            }}
        }
        .into_any()
    };
    let events = move || {
        view! {
            <Card title=count hidden=no_table>
                <Table
                    name=t("settings.events.title")
                    columns=columns.into_iter().map(|key| t(key).into()).collect()
                    rows=rows
                    empty_text=t("events.empty")
                    sortable=(0..COLUMNS.len()).collect()
                    sorted=sorted
                />
            </Card>
            <EmptyState
                icon=Icon::FilterX
                title=t("events.empty")
                text=t("events.empty.text")
                hidden=no_empty_state
            >
                <Button
                    label=t("events.show-everything")
                    kind=ButtonKind::Outlined
                    on_press=clear
                />
            </EmptyState>
        }
        .into_any()
    };
    let quiet = Memo::new(move |_| said.get().is_none());
    let toast = move || {
        view! {
            <ToastStack>
                <Toast
                    text=move || said.get().map(Said::text).unwrap_or_default()
                    kind=Signal::derive(move || {
                        if said.get().is_some_and(Said::failed) {
                            MessageKind::Error
                        } else {
                            MessageKind::Info
                        }
                    })
                    close_label=t("events.toast.close")
                    on_close=move |()| said.set(None)
                    hidden=quiet
                />
            </ToastStack>
        }
        .into_any()
    };
    let list = move || {
        view! {
            <div class="events-head">
                <h2>{t("settings.events.title")}</h2>
                <div class="events-actions">
                    <Button
                        label=t("events.verify")
                        icon=Icon::ShieldCheck
                        small=true
                        loading=verifying
                        capability=Capability::ReadSecurityEvents
                        on_press=verify
                    />
                    <Button
                        label=t("events.checkpoint")
                        icon=Icon::Download
                        kind=ButtonKind::Quiet
                        small=true
                        loading=exporting
                        capability=Capability::ReadSecurityEvents
                        on_press=export
                    />
                    <SaveLink node=link/>
                </div>
            </div>
            <p class="events-description">{t("events.description")}</p>
            {toolbar()}
            {waiting()}
            {events()}
            {toast()}
        }
        .into_any()
    };
    // A memo: the list is built once, and only a refusal replaces it.
    let refusal = Memo::new(move |_| refusal.get());
    move || {
        if refusal.get() {
            refused().into_any()
        } else {
            list()
        }
    }
}

/// The filters, one field each, with what keeps and clears them.
#[component]
fn Panel(
    filters: RwSignal<Filters>,
    listed: RwSignal<Option<Listed>>,
    save: Callback<()>,
    clear: Callback<()>,
) -> impl IntoView {
    let all = t("events.filter.all");
    let people = {
        let all = all.clone();
        Signal::derive(move || {
            let mut options = vec![all.clone()];
            listed.with(|listed| {
                options.extend(listed.iter().flat_map(|listed| listed.people.clone()));
            });
            options
        })
    };
    let actions = {
        let all = all.clone();
        Signal::derive(move || {
            let mut options = vec![all.clone()];
            listed.with(|listed| {
                let keys = listed.iter().flat_map(|listed| &listed.actions);
                options.extend(keys.map(|key| action_words(key)));
            });
            options
        })
    };
    let person = {
        let all = all.clone();
        Signal::derive(move || {
            let person = filters.with(|filters| filters.person.clone());
            Some(if person.is_empty() {
                all.clone()
            } else {
                person
            })
        })
    };
    let action = {
        let all = all.clone();
        Signal::derive(move || {
            let key = filters.with(|filters| filters.action.clone());
            Some(if key.is_empty() {
                all.clone()
            } else {
                action_words(&key)
            })
        })
    };
    let choose_person = {
        let all = all.clone();
        move |chosen: String| {
            let chosen = if chosen == all { String::new() } else { chosen };
            filters.update(|filters| filters.person = chosen);
        }
    };
    // The options are words: the filter keeps the key behind them.
    let choose_action = move |chosen: String| {
        let key = listed.with_untracked(|listed| {
            let mut keys = listed.iter().flat_map(|listed| &listed.actions);
            keys.find(|key| action_words(key) == chosen).cloned()
        });
        filters.update(|filters| filters.action = key.unwrap_or_default());
    };

    view! {
        <div class="events-filters">
            <div class="events-fields">
                <Select
                    label=t("events.filter.person")
                    options=people
                    value=person
                    on_change=choose_person
                />
                <Select
                    label=t("events.filter.action")
                    options=actions
                    value=action
                    on_change=choose_action
                />
                <DateField
                    label=t("events.filter.from")
                    value=Signal::derive(move || filters.with(|filters| filters.from.clone()))
                    on_input=move |day| filters.update(|filters| filters.from = day)
                />
                <DateField
                    label=t("events.filter.to")
                    value=Signal::derive(move || filters.with(|filters| filters.to.clone()))
                    on_input=move |day| filters.update(|filters| filters.to = day)
                />
            </div>
            <div class="events-panel-actions">
                <Button
                    label=t("events.save")
                    icon=Icon::Bookmark
                    kind=ButtonKind::Outlined
                    small=true
                    on_press=save
                />
                <Button
                    label=t("events.clear")
                    icon=Icon::FilterX
                    kind=ButtonKind::Quiet
                    small=true
                    on_press=clear
                />
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted_by_name(mut parameters: Vec<(String, String)>) -> Vec<(String, String)> {
        parameters.sort();
        parameters
    }

    #[test]
    fn a_request_has_what_narrows_and_sorts_it_and_nothing_else() {
        let filters = Filters {
            person: "ann@example.test".into(),
            ..Filters::default()
        };
        let sorted = Some(Sort {
            column: 1,
            direction: Direction::Descending,
        });
        let pairs = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect()
        };
        assert_eq!(
            sorted_by_name(Query::new(filters, sorted, "en".into()).parameters()),
            pairs(&[
                ("lang", "en"),
                ("order", "desc"),
                ("person", "ann@example.test"),
                ("sort", "who"),
            ])
        );
        assert_eq!(
            Query::new(Filters::default(), None, "nl".into()).parameters(),
            pairs(&[("lang", "nl")])
        );
    }

    #[test]
    fn a_key_without_a_text_reads_as_words() {
        assert_eq!(plain("pack.file_removed"), "Pack file removed");
        assert_eq!(plain(""), "");
    }
}
