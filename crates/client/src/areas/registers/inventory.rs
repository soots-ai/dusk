//! The inventory register: its list, one record in its window and on its page, and the form that
//! adds or changes a record. The server decides what a person may do; see docs/inventory.md.

mod confirmation;
mod list;

use std::pin::pin;

use futures::future::{select, Either};
use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local, text_prop::TextProp};
use leptos_router::hooks::{use_location, use_navigate};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

pub(super) use self::list::filter;
use self::{confirmation::Confirm, list::List};
use super::risks::Source;
use crate::{
    areas::records::{self, Detail, Loaded, Problem, RecordPage, RecordWindow, Terms},
    capability::{Capabilities, Capability},
    components::{
        button::{Button, ButtonKind},
        card::Card,
        dialog::Dialog,
        select::Select,
        table::Table,
        text_area::TextArea,
        text_field::TextField,
    },
    i18n::t,
    icons::Icon,
    no_pack::NoPack,
    page_area::Scrolling,
    page_states::{PageStates, Retry},
    sign_in,
};

const TERMS: Terms = Terms {
    register: "/registers/inventory",
    name: "inventory.title",
    subtitle: "inventory.record-subtitle",
};

/// A fixed set of values of which a record holds one.
pub(super) trait Choice: Copy + PartialEq + Send + Sync + 'static {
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
    /// `None`: never confirmed.
    last_confirmed: Option<String>,
    confirmed_by: Option<String>,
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
pub(super) enum Failure {
    NameRequired,
    NameTooLong,
    DescriptionTooLong,
    NotAllowed,
    NotFound,
    /// A safeguard that is said not to apply, without the reason.
    WhyRequired,
    /// A check that has its answers already.
    AlreadyChecked,
    /// A safeguard or a place that can no longer be chosen.
    UnknownChoice,
    Unusable,
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

/// Sends `request` and reads the answer. A person whose session has ended leaves the workspace.
pub(super) async fn ask<T: DeserializeOwned>(request: Result<Request, gloo_net::Error>) -> Result<T, Failure> {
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
            "name_required" | "title_required" => Failure::NameRequired,
            "name_too_long" | "title_too_long" => Failure::NameTooLong,
            "description_too_long" | "why_too_long" => Failure::DescriptionTooLong,
            "why_required" => Failure::WhyRequired,
            "already_checked" => Failure::AlreadyChecked,
            "safeguard_unknown" | "place_unknown" => Failure::UnknownChoice,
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
pub(super) fn load<T>(address: Memo<Option<String>>, into: RwSignal<Option<Result<T, Failure>>>) -> Retry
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
pub(super) fn day(iso: &str) -> String {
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
        "inventory.column.last-confirmed",
    ]
    .into_iter()
    .map(|key| t(key).into())
    // Above what can be done with a row stands no word.
    .chain([String::new().into()])
    .collect()
}

/// The cell that says the day on which a record was last confirmed.
fn last_confirmed(day_of: Option<&str>) -> impl IntoView {
    match day_of {
        Some(iso) => day(iso).into_any(),
        None => view! { <span class="muted">{t("inventory.never")}</span> }.into_any(),
    }
}

/// A record that a risk can be added from.
fn supplier(item: &Item) -> Option<Source> {
    (item.kind == Kind::third_party).then(|| Source {
        id: item.id.clone(),
        name: item.name.clone(),
    })
}

/// What the page of the registers keeps of the inventory while another tab is open.
#[derive(Clone, Copy)]
pub(super) struct Inventory {
    list: List,
    /// The form that adds a record is open.
    adding: RwSignal<bool>,
}

impl Inventory {
    pub(super) fn new() -> Self {
        Self {
            list: List::new(),
            adding: RwSignal::new(false),
        }
    }

    /// How many records there are, once that is known.
    pub(super) fn count(self) -> Signal<Option<u32>> {
        Signal::derive(move || self.list.total())
    }

    /// The button of the page header that adds a record.
    pub(super) fn add_button(self) -> impl IntoView {
        view! {
            <Button
                label=t("inventory.add")
                icon=Icon::Plus
                capability=Capability::EditRecords
                hidden=Signal::derive(move || !self.list.state().answered())
                on_press=move |()| self.adding.set(true)
            />
        }
    }
}

/// The inventory's tab: the list, as the server narrows and sorts it for the person.
#[component]
pub(super) fn Panel(
    inventory: Inventory,
    /// How many records the other registers have, once that is known.
    others: Signal<Option<u32>>,
    /// Runs with the supplier on whose row a risk is to be added.
    on_risk: Callback<Source>,
) -> impl IntoView {
    let list = inventory.list;
    let navigate = use_navigate();
    let scrolling: Scrolling = expect_context();
    let path = use_location().pathname;
    let show = Callback::new(move |id: String| {
        // The window is a history entry of its own: the list keeps where it was.
        scrolling.remember(&path.get_untracked());
        records::enter(&navigate, &format!("/registers?record={id}"));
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
                let supplier = supplier(&item);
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
                let add_risk = ViewFn::from(move || {
                    supplier.clone().map(|supplier| {
                        view! {
                            <Button
                                label=t("risks.add")
                                icon=Icon::Flame
                                kind=ButtonKind::Quiet
                                small=true
                                capability=Capability::EditRecords
                                on_press=move |()| on_risk.run(supplier.clone())
                            />
                        }
                    })
                });
                let created_by = item.created_by;
                let confirmed = item.last_confirmed;
                vec![
                    name,
                    ViewFn::from(move || t(item.kind.key())),
                    ViewFn::from(move || criticality(item.criticality)),
                    ViewFn::from(move || t(item.lifecycle.key())),
                    ViewFn::from(move || created_by.clone()),
                    ViewFn::from(move || last_confirmed(confirmed.as_deref())),
                    add_risk,
                ]
            })
            .collect::<Vec<_>>()
    });
    let state = Signal::derive(move || list.state());
    let retry = Callback::new(move |()| list.load());
    let table = move || {
        view! {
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
        }
    };

    view! {
        <PageStates
            state=state
            on_retry=retry
            retrying=list.retrying
            empty=move || {
                // Of an organization without any record, the page says what it waits for.
                view! {
                    {move || {
                        if others.get().is_some_and(|others| others > 0) {
                            table().into_any()
                        } else {
                            view! { <NoPack/> }.into_any()
                        }
                    }}
                }
            }
        >
            {list.tools()}
            {table()}
            {list.below()}
        </PageStates>
    }
}

/// The window of one record, and the forms that add and change a record.
#[component]
pub(super) fn Over(
    inventory: Inventory,
    /// The id of the record that the address names.
    open: Memo<Option<String>>,
) -> impl IntoView {
    let Inventory { list, adding } = inventory;
    let (record, editing, record_retry) = one(open);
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
    let added = Callback::new(move |_: Item| {
        adding.set(false);
        // The server says where the new record stands.
        list.load();
    });
    let confirmed = Callback::new(move |item: Item| {
        list.load();
        if open.get_untracked().as_ref() == Some(&item.id) {
            record.set(Some(Ok(item)));
        }
    });
    let confirm = Confirm::new(open, record_retry, confirmed);

    view! {
        <RecordWindow
            terms=TERMS
            open=Signal::derive(move || open.with(Option::is_some))
            record=Signal::derive(move || loaded(record.get(), confirm))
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
    let confirmed = Callback::new(move |item: Item| {
        if id.get_untracked().as_ref() == Some(&item.id) {
            record.set(Some(Ok(item)));
        }
    });
    let confirm = Confirm::new(id, retry, confirmed);

    view! {
        <RecordPage
            terms=TERMS
            record=Signal::derive(move || loaded(record.get(), confirm))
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
fn loaded(record: Option<Result<Item, Failure>>, confirm: Confirm) -> Loaded {
    record.map(|record| match record {
        Ok(item) => Ok(Detail {
            id: item.id.clone(),
            name: item.name.clone(),
            meta: history(
                &item.created_by,
                &item.created_on,
                &item.changed_by,
                &item.changed_on,
            ),
            sections: ViewFn::from({
                let item = item.clone();
                move || confirm.line(&item)
            }),
            summary: ViewFn::from(move || summary(&item)),
        }),
        Err(Failure::NotFound) => Err(Problem::Hidden),
        Err(_) => Err(Problem::Failed),
    })
}

/// Who made a record and who last changed it, in one sentence.
pub(super) fn history(creator: &str, created: &str, changer: &str, changed: &str) -> String {
    filled("inventory.meta", |place| match place {
        "creator" => creator.to_string(),
        "created" => day(created),
        "changer" => changer.to_string(),
        "changed" => day(changed),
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
pub(super) fn choice<C: Choice>(label: &str, value: RwSignal<C>) -> impl IntoView {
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
        // The last three are about checks only.
        Some(
            Failure::NotFound
            | Failure::WhyRequired
            | Failure::AlreadyChecked
            | Failure::UnknownChoice
            | Failure::Unusable,
        ) => Some(t("inventory.error.not-saved")),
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
