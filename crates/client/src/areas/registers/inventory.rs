//! The inventory register: the list, one record in its window and on its page, and the form that
//! adds or changes a record. The server decides what a person may do; see docs/inventory.md.

mod list;

use std::pin::pin;

use futures::future::{select, Either};
use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local, text_prop::TextProp};
use leptos_router::hooks::{use_location, use_navigate, use_query_map};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use self::list::List;
use crate::{
    areas::records::{self, Detail, Loaded, Problem, RecordPage, RecordWindow, Terms},
    capability::{Capabilities, Capability},
    components::{
        button::{Button, ButtonKind},
        card::Card,
        dialog::Dialog,
        select::Select,
        table::Table,
        tabs::{Tab, Tabs},
        text_area::TextArea,
        text_field::TextField,
    },
    i18n::t,
    icons::Icon,
    no_pack::NoPack,
    page_area::Scrolling,
    page_states::{PageStates, Retry},
    sign_in, Page,
};

const TERMS: Terms = Terms {
    register: "/registers/inventory",
    name: "inventory.title",
    subtitle: "inventory.record-subtitle",
};

/// A fixed set of values of which a record holds one.
trait Choice: Copy + PartialEq + Send + Sync + 'static {
    /// In the order in which the form offers them.
    const ALL: &'static [Self];
    /// The key of its name.
    fn key(self) -> &'static str;
}

// The variants of these three are written as the server writes them.
#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[allow(non_camel_case_types)]
enum Kind {
    third_party,
    system,
    data,
    operation,
}

impl Choice for Kind {
    const ALL: &'static [Self] = &[Self::third_party, Self::system, Self::data, Self::operation];

    fn key(self) -> &'static str {
        match self {
            Self::third_party => "inventory.kind.third-party",
            Self::system => "inventory.kind.system",
            Self::data => "inventory.kind.data",
            Self::operation => "inventory.kind.operation",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[allow(non_camel_case_types)]
enum Criticality {
    high,
    medium,
    low,
    unknown,
}

impl Choice for Criticality {
    const ALL: &'static [Self] = &[Self::high, Self::medium, Self::low, Self::unknown];

    fn key(self) -> &'static str {
        match self {
            Self::high => "inventory.criticality.high",
            Self::medium => "inventory.criticality.medium",
            Self::low => "inventory.criticality.low",
            Self::unknown => "inventory.criticality.unknown",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[allow(non_camel_case_types)]
enum Lifecycle {
    planned,
    in_use,
    retired,
}

impl Choice for Lifecycle {
    const ALL: &'static [Self] = &[Self::planned, Self::in_use, Self::retired];

    fn key(self) -> &'static str {
        match self {
            Self::planned => "inventory.lifecycle.planned",
            Self::in_use => "inventory.lifecycle.in-use",
            Self::retired => "inventory.lifecycle.retired",
        }
    }
}

/// A record as the server gives it.
#[derive(Clone, PartialEq, Deserialize)]
struct Item {
    id: String,
    kind: Kind,
    name: String,
    description: String,
    criticality: Criticality,
    lifecycle: Lifecycle,
    owner: String,
    created_by: String,
    created_on: String,
    changed_by: String,
    changed_on: String,
}

/// What the form sends.
#[derive(Serialize)]
struct Draft {
    /// Only for a new record: what a record is stays.
    kind: Option<Kind>,
    name: String,
    description: String,
    criticality: Criticality,
    lifecycle: Lifecycle,
}

/// Why the server did not give what was asked.
#[derive(Clone, Copy, PartialEq)]
enum Failure {
    NameRequired,
    NameTooLong,
    DescriptionTooLong,
    NotAllowed,
    NotFound,
    Unusable,
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

/// Sends `request` and reads the answer. A person whose session has ended leaves the workspace.
async fn ask<T: DeserializeOwned>(request: Result<Request, gloo_net::Error>) -> Result<T, Failure> {
    let request = request.map_err(|_| Failure::Unusable)?;
    let answer = pin!(async {
        let response = request.send().await.map_err(|_| Failure::Unusable)?;
        let status = response.status();
        if response.ok() {
            return response.json::<T>().await.map_err(|_| Failure::Unusable);
        }
        // Read also when there is no reason in it: until then the request stays open.
        let refusal = response.json::<Refusal>().await;
        if status == 404 {
            return Err(Failure::NotFound);
        }
        let reason = refusal.map(|refusal| refusal.reason).unwrap_or_default();
        if let Some(address) = sign_in::destination(status, &reason) {
            // Fails only for an address that is none, which these are not.
            let _ = window().location().replace(address);
        }
        Err(match reason.as_str() {
            "name_required" => Failure::NameRequired,
            "name_too_long" => Failure::NameTooLong,
            "description_too_long" => Failure::DescriptionTooLong,
            "not_allowed" => Failure::NotAllowed,
            _ => Failure::Unusable,
        })
    });
    match select(answer, TimeoutFuture::new(sign_in::LIMIT_MS)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Err(Failure::Unusable),
    }
}

/// Loads `address` into `into`, again with the returned [`Retry`], and by itself after a failure
/// once the session is asked anew.
fn load<T>(address: Memo<Option<String>>, into: RwSignal<Option<Result<T, Failure>>>) -> Retry
where
    T: DeserializeOwned + Send + Sync + 'static,
{
    let person: Capabilities = expect_context();
    let busy = RwSignal::new(false);
    let fetch = move |asked: String| {
        busy.set(true);
        spawn_local(async move {
            let answer = ask(Request::get(&asked).build()).await;
            // The page may be gone by now, or be about something else.
            if address.try_get_untracked().flatten() == Some(asked) {
                let _ = busy.try_set(false);
                let _ = into.try_set(Some(answer));
            }
        });
    };
    Effect::new(move |_| {
        if let Some(address) = address.get() {
            into.set(None);
            fetch(address);
        }
    });
    Effect::new(move |_| {
        let answered = person.allows(Some(Capability::EditRecords)).is_some();
        let failed = into.with_untracked(|into| matches!(into, Some(Err(Failure::Unusable))));
        if let Some(address) = address.get_untracked().filter(|_| answered && failed) {
            into.set(None);
            fetch(address);
        }
    });
    let run = Callback::new(move |()| {
        if let Some(address) = address.get_untracked().filter(|_| !busy.get_untracked()) {
            fetch(address);
        }
    });
    Retry { run, busy }
}

/// The day `iso`, written `YYYY-MM-DD`, as a person reads it.
fn day(iso: &str) -> String {
    let months = t("inventory.months");
    let mut parts = iso.split('-');
    let (year, month, day) = (parts.next(), parts.next(), parts.next());
    let month = month
        .and_then(|month| month.parse::<usize>().ok())
        .and_then(|month| months.split_whitespace().nth(month.checked_sub(1)?));
    match (day, month, year) {
        (Some(day), Some(month), Some(year)) => {
            format!("{} {month} {year}", day.trim_start_matches('0'))
        }
        _ => iso.to_string(),
    }
}

/// A criticality in words. One that nobody knows stands back.
fn criticality(value: Criticality) -> impl IntoView {
    view! { <span class:muted=value == Criticality::unknown>{t(value.key())}</span> }
}

/// The headings of the list.
fn columns() -> Vec<TextProp> {
    [
        "inventory.column.name",
        "inventory.column.type",
        "inventory.column.criticality",
        "inventory.column.lifecycle",
        "inventory.column.created-by",
    ]
    .into_iter()
    .map(|key| t(key).into())
    .collect()
}

/// `/registers`: the inventory, as the server narrows and sorts it for the person.
#[component]
pub fn Register() -> impl IntoView {
    let list = List::new();
    let adding = RwSignal::new(false);

    // The record in the window is the one that the address names.
    let query = use_query_map();
    let open = Memo::new(move |_| {
        query
            .get()
            .into_iter()
            .find(|(name, id)| name == "record" && !id.is_empty())
            .map(|(_, id)| id)
    });
    let (record, editing, record_retry) = one(open);
    let navigate = use_navigate();
    let scrolling: Scrolling = expect_context();
    let path = use_location().pathname;
    let show = Callback::new({
        let navigate = navigate.clone();
        move |id: String| {
            // The window is a history entry of its own: the list keeps where it was.
            scrolling.remember(&path.get_untracked());
            records::enter(&navigate, &format!("/registers?record={id}"));
        }
    });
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
                records::leave(&navigate, "/registers", true);
            }
        }
    });
    let open_page = Callback::new(move |()| {
        if let Some(id) = open.get_untracked() {
            records::enter(&navigate, &format!("{}/{id}", TERMS.register));
        }
    });
    let changed = Callback::new(move |item: Item| {
        editing.set(false);
        // The change can move the record, or take it out of the view: the server says.
        list.load();
        if open.get_untracked().as_ref() == Some(&item.id) {
            record.set(Some(Ok(item)));
        }
    });
    let show_row = Callback::new(move |at: usize| {
        let id = list.shown.with_untracked(|shown| match shown {
            Some(Ok(shown)) => shown.items.get(at).map(|item| item.id.clone()),
            _ => None,
        });
        if let Some(id) = id {
            show.run(id);
        }
    });

    let rows = Signal::derive(move || {
        let records = list.shown.with(|shown| match shown {
            Some(Ok(shown)) => shown.items.clone(),
            _ => Vec::new(),
        });
        records
            .into_iter()
            .map(|item| {
                let id = item.id;
                let name = item.name;
                let name = ViewFn::from(move || {
                    let id = id.clone();
                    view! {
                        <span class="record-name">
                            <Button
                                label=name.clone()
                                kind=ButtonKind::Quiet
                                on_press=move |()| show.run(id.clone())
                            />
                        </span>
                    }
                });
                let created_by = item.created_by;
                vec![
                    name,
                    ViewFn::from(move || t(item.kind.key())),
                    ViewFn::from(move || criticality(item.criticality)),
                    ViewFn::from(move || t(item.lifecycle.key())),
                    ViewFn::from(move || created_by.clone()),
                ]
            })
            .collect::<Vec<_>>()
    });
    let state = Signal::derive(move || list.state());
    let retry = Callback::new(move |()| list.load());
    let count = Signal::derive(move || list.total());
    let added = Callback::new(move |_: Item| {
        adding.set(false);
        // The server says where the new record stands.
        list.load();
    });

    view! {
        <Page
            title=t("nav.registers")
            actions=move || {
                view! {
                    <Button
                        label=t("inventory.add")
                        icon=Icon::Plus
                        capability=Capability::EditRecords
                        hidden=Signal::derive(move || !state.get().answered())
                        on_press=move |()| adding.set(true)
                    />
                }
            }
        />
        <PageStates
            state=state
            on_retry=retry
            retrying=list.retrying
            empty=|| view! { <NoPack/> }
        >
            <Tabs
                name=t("nav.registers")
                tabs=vec![Tab::new(t("inventory.title")).count(count)]
                selected=0
                on_select=|_: usize| {}
            />
            {list.tools()}
            <Card title=move || list.heading() hidden=list.nothing_matches()>
                <Table
                    name=t("inventory.title")
                    columns=columns()
                    rows=rows
                    empty_text=t("inventory.empty")
                    sortable=vec![0]
                    sorted=list.sorted
                    on_row_press=show_row
                />
            </Card>
            {list.below()}
        </PageStates>
        <RecordWindow
            terms=TERMS
            open=Signal::derive(move || open.with(Option::is_some))
            record=Signal::derive(move || loaded(record.get()))
            on_close=close
            on_open_page=open_page
            on_edit=Callback::new(move |()| editing.set(true))
            retry=record_retry
        />
        {edit_form(record, editing, changed)}
        {move || {
            adding
                .get()
                .then(|| {
                    view! {
                        <RecordForm
                            record=None
                            on_close=Callback::new(move |()| adding.set(false))
                            on_saved=added
                        />
                    }
                })
        }}
    }
}

/// `/registers/inventory/<id>`: one record.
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
    let (record, editing, retry) = one(id);
    let navigate = use_navigate();
    let back = Callback::new(move |()| records::leave(&navigate, "/registers", false));
    let changed = Callback::new(move |item: Item| {
        editing.set(false);
        if id.get_untracked().as_ref() == Some(&item.id) {
            record.set(Some(Ok(item)));
        }
    });

    view! {
        <RecordPage
            terms=TERMS
            record=Signal::derive(move || loaded(record.get()))
            on_back=back
            on_edit=Callback::new(move |()| editing.set(true))
            retry=retry
        />
        {edit_form(record, editing, changed)}
    }
}

/// What the server gives for one record, whether the form that changes it is open, and the way
/// to ask again.
type One = (
    RwSignal<Option<Result<Item, Failure>>>,
    RwSignal<bool>,
    Retry,
);

/// The record with the id in `id`, which comes from the address.
fn one(id: Memo<Option<String>>) -> One {
    let address = Memo::new(move |_| {
        id.with(|id| {
            let id = id.as_deref()?;
            // Nothing else can be an id, and nothing else may shape the request.
            let plain = id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
            Some(format!("/api/inventory/{}", if plain { id } else { "-" }))
        })
    });
    let record = RwSignal::new(None);
    let retry = load(address, record);
    let editing = RwSignal::new(false);
    // The form is about the record that was open when it was asked for.
    Effect::new(move |_| {
        id.track();
        editing.set(false);
    });
    (record, editing, retry)
}

/// The form that changes the record, while `editing`.
fn edit_form(
    record: RwSignal<Option<Result<Item, Failure>>>,
    editing: RwSignal<bool>,
    on_saved: Callback<Item>,
) -> impl IntoView {
    move || {
        let item = editing
            .get()
            .then(|| record.get_untracked())
            .flatten()
            .and_then(Result::ok)?;
        Some(view! {
            <RecordForm
                record=Some(item)
                on_close=Callback::new(move |()| editing.set(false))
                on_saved=on_saved
            />
        })
    }
}

/// What the window and the page show of what the server gave.
fn loaded(record: Option<Result<Item, Failure>>) -> Loaded {
    record.map(|record| match record {
        Ok(item) => Ok(Detail {
            id: item.id.clone(),
            name: item.name.clone(),
            meta: history(&item),
            summary: ViewFn::from(move || summary(&item)),
        }),
        Err(Failure::NotFound) => Err(Problem::Hidden),
        Err(_) => Err(Problem::Failed),
    })
}

/// Who made the record and who last changed it, in one sentence.
fn history(item: &Item) -> String {
    filled("inventory.meta", |place| match place {
        "creator" => item.created_by.clone(),
        "created" => day(&item.created_on),
        "changer" => item.changed_by.clone(),
        "changed" => day(&item.changed_on),
        _ => String::new(),
    })
}

/// The text of `key` with each `{name}` replaced by what `value` gives for the name.
fn filled(key: &str, value: impl Fn(&str) -> String) -> String {
    // Every second part is the name of a place. A value is not read again for places.
    t(key)
        .split(['{', '}'])
        .enumerate()
        .map(|(at, part)| match at % 2 {
            0 => part.to_string(),
            _ => value(part),
        })
        .collect()
}

/// What a record is and holds.
fn summary(item: &Item) -> impl IntoView {
    let facts = filled("inventory.summary", |place| match place {
        "owner" => item.owner.clone(),
        "criticality" => t(item.criticality.key()),
        "lifecycle" => t(item.lifecycle.key()),
        _ => String::new(),
    });
    let description = item.description.clone();
    view! {
        <p>
            <b>{t(item.kind.key())}</b>
            {facts}
        </p>
        {(!description.is_empty())
            .then(|| view! { <p class="record-description">{description}</p> })}
    }
}

/// The select of one of the values of a choice.
fn choice<C: Choice>(label: &str, value: RwSignal<C>) -> impl IntoView {
    let options: Vec<String> = C::ALL.iter().map(|choice| t(choice.key())).collect();
    let texts = options.clone();
    let chosen = Signal::derive(move || Some(t(value.get().key())));
    let pick = move |text: String| {
        let picked = texts.iter().position(|option| *option == text);
        if let Some(picked) = picked.and_then(|at| C::ALL.get(at)) {
            value.set(*picked);
        }
    };
    view! { <Select label=t(label) options=options value=chosen on_change=pick/> }
}

/// The dialog that adds a record, or changes `record`.
#[component]
fn RecordForm(
    record: Option<Item>,
    on_close: Callback<()>,
    /// Runs with the record as the server stored it. The caller closes the form.
    on_saved: Callback<Item>,
) -> impl IntoView {
    let new = record.is_none();
    let title = match &record {
        Some(item) => t("inventory.form.edit").replace("{name}", &item.name),
        None => t("inventory.form.add"),
    };
    let id = StoredValue::new(record.as_ref().map(|item| item.id.clone()));
    let kind = RwSignal::new(record.as_ref().map_or(Kind::third_party, |item| item.kind));
    let name = RwSignal::new(
        record
            .as_ref()
            .map_or_else(String::new, |item| item.name.clone()),
    );
    let description = RwSignal::new(
        record
            .as_ref()
            .map_or_else(String::new, |item| item.description.clone()),
    );
    let importance = RwSignal::new(
        record
            .as_ref()
            .map_or(Criticality::unknown, |item| item.criticality),
    );
    let lifecycle = RwSignal::new(
        record
            .as_ref()
            .map_or(Lifecycle::in_use, |item| item.lifecycle),
    );
    let saving = RwSignal::new(false);
    let failure = RwSignal::new(None::<Failure>);

    let save = move |()| {
        if saving.get_untracked() {
            return;
        }
        let draft = Draft {
            kind: new.then(|| kind.get_untracked()),
            name: name.get_untracked().trim().to_string(),
            description: description.get_untracked(),
            criticality: importance.get_untracked(),
            lifecycle: lifecycle.get_untracked(),
        };
        if draft.name.is_empty() {
            failure.set(Some(Failure::NameRequired));
            return;
        }
        failure.set(None);
        saving.set(true);
        spawn_local(async move {
            let request = match id.get_value() {
                Some(id) => Request::put(&format!("/api/inventory/{id}")).json(&draft),
                None => Request::post("/api/inventory").json(&draft),
            };
            // The form or its page may be gone by the time the answer is here.
            match ask::<Item>(request).await {
                Ok(item) => {
                    let _ = on_saved.try_run(item);
                }
                Err(why) => {
                    let _ = saving.try_set(false);
                    let _ = failure.try_set(Some(why));
                }
            }
        });
    };
    let name_message = Signal::derive(move || match failure.get() {
        Some(Failure::NameRequired) => Some(t("inventory.error.name-required")),
        Some(Failure::NameTooLong) => Some(t("inventory.error.name-too-long")),
        _ => None,
    });
    let error = Signal::derive(move || match failure.get() {
        None | Some(Failure::NameRequired | Failure::NameTooLong) => None,
        Some(Failure::DescriptionTooLong) => Some(t("inventory.error.description-too-long")),
        Some(Failure::NotAllowed) => Some(t("inventory.error.not-allowed")),
        Some(Failure::NotFound | Failure::Unusable) => Some(t("inventory.error.not-saved")),
    });
    let example = move || match kind.get() {
        Kind::third_party => t("inventory.form.name-example.third-party"),
        Kind::operation => t("inventory.form.name-example.operation"),
        Kind::system | Kind::data => t("inventory.column.name"),
    };

    view! {
        <Dialog
            open=true
            title=title
            text=t("inventory.form.text")
            confirm_label=t("inventory.save")
            cancel_label=t("inventory.cancel")
            on_confirm=save
            on_cancel=on_close
            loading=saving
            error=error
        >
            {new
                .then(|| {
                    view! {
                        <div>
                            {choice("inventory.form.kind", kind)}
                            <p class="record-hint">{t("inventory.form.kind-hint")}</p>
                        </div>
                    }
                })}
            <TextField
                label=t("inventory.column.name")
                value=name
                on_input=move |text: String| {
                    failure.set(None);
                    name.set(text);
                }
                placeholder=TextProp::from(example)
                message=name_message
            />
            <TextArea
                label=t("inventory.field.description-optional")
                value=description
                on_input=move |text: String| description.set(text)
            />
            {choice(
                if new { "inventory.form.criticality" } else { "inventory.column.criticality" },
                importance,
            )}
            {choice("inventory.column.lifecycle", lifecycle)}
        </Dialog>
    }
}
