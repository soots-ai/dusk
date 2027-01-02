//! The safeguards: their list, one safeguard in its window and on its page, the form that adds or
//! changes one, and the links to risks on an open record. The server decides what a person may
//! do; see docs/safeguards.md.

mod links;
mod list;

use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local, text_prop::TextProp};
use leptos_router::hooks::{use_location, use_navigate};
use serde::{Deserialize, Serialize};

pub(super) use self::links::{open_other, options, section};
pub(super) use self::list::{List, Panel};
use super::inventory::{ask, choice, history, load, Choice, Failure};
use crate::{
    areas::records::{self, Detail, Loaded, Problem, RecordPage, RecordWindow, Terms},
    components::{
        banner::MessageKind,
        dialog::Dialog,
        text_area::TextArea,
        text_field::TextField,
        toast::{Toast, ToastStack},
    },
    i18n::t,
    page_area::Scrolling,
    page_states::Retry,
};

const TERMS: Terms = Terms {
    register: "/registers/safeguards",
    name: "safeguards.title",
    subtitle: "safeguards.record-subtitle",
};
/// The address of the list of safeguards among the registers.
pub(super) const LIST_PAGE: &str = "/registers?tab=safeguards";
/// How long a message that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 2_600;

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Field {
    Preventive,
    Operational,
    Organisational,
}

impl Field {
    /// The key of the line that says what kind of safeguard it is.
    fn summary(self) -> &'static str {
        match self {
            Self::Preventive => "safeguards.summary.preventive",
            Self::Operational => "safeguards.summary.operational",
            Self::Organisational => "safeguards.summary.organisational",
        }
    }
}

impl Choice for Field {
    const ALL: &'static [Self] = &[Self::Preventive, Self::Operational, Self::Organisational];

    fn key(self) -> &'static str {
        match self {
            Self::Preventive => "safeguards.area.preventive",
            Self::Operational => "safeguards.area.operational",
            Self::Organisational => "safeguards.area.organisational",
        }
    }
}

/// A safeguard as the server gives it when it is opened.
#[derive(Clone, PartialEq, Deserialize)]
pub(super) struct Safeguard {
    id: String,
    title: String,
    area: Field,
    criteria: String,
    created_by: String,
    created_on: String,
    changed_by: String,
    changed_on: String,
}

/// What the form sends.
#[derive(Serialize)]
struct Draft {
    title: String,
    criteria: String,
    /// Only for a new safeguard: its area stays.
    area: Option<Field>,
}

/// The window over the list of safeguards, and the form that changes the safeguard in it.
#[component]
pub(super) fn Window(
    /// The id of the safeguard that the address names.
    open: Memo<Option<String>>,
    list: List,
) -> impl IntoView {
    let (safeguard, editing, retry) = one(open);
    let saved = saved(open);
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
    let changed = Callback::new(move |changed: Safeguard| {
        editing.set(false);
        // The server says what the list shows now.
        list.load();
        if open.get_untracked().as_ref() == Some(&changed.id) {
            confirm(saved);
            safeguard.set(Some(Ok(changed)));
        }
    });

    view! {
        <RecordWindow
            terms=TERMS
            open=Signal::derive(move || open.with(Option::is_some))
            record=Signal::derive(move || loaded(safeguard.get(), saved))
            on_close=close
            on_open_page=open_page
            on_edit=Callback::new(move |()| editing.set(true))
            retry=retry
        />
        {edit_form(safeguard, editing, changed)}
    }
}

/// `/registers/safeguards/<id>`: one safeguard.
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
    let (safeguard, editing, retry) = one(id);
    let saved = saved(id);
    let navigate = use_navigate();
    let back = Callback::new(move |()| records::leave(&navigate, LIST_PAGE, false));
    let changed = Callback::new(move |changed: Safeguard| {
        editing.set(false);
        if id.get_untracked().as_ref() == Some(&changed.id) {
            confirm(saved);
            safeguard.set(Some(Ok(changed)));
        }
    });

    view! {
        <RecordPage
            terms=TERMS
            record=Signal::derive(move || loaded(safeguard.get(), saved))
            on_back=back
            on_edit=Callback::new(move |()| editing.set(true))
            retry=retry
        />
        {edit_form(safeguard, editing, changed)}
    }
}

/// Opens the window of the safeguard with this id over the list.
fn show() -> Callback<String> {
    let navigate = use_navigate();
    let scrolling: Scrolling = expect_context();
    let path = use_location().pathname;
    Callback::new(move |id: String| {
        // The window is a history entry of its own: the list keeps where it was.
        scrolling.remember(&path.get_untracked());
        records::enter(&navigate, &format!("/registers?tab=safeguards&record={id}"));
    })
}

/// Whether the message that a change was saved shows. It does not follow to another record.
fn saved(id: Memo<Option<String>>) -> RwSignal<bool> {
    let saved = RwSignal::new(false);
    Effect::new(move |_| {
        id.track();
        saved.set(false);
    });
    saved
}

/// Says for a moment that the change was saved.
fn confirm(saved: RwSignal<bool>) {
    saved.set(true);
    spawn_local(async move {
        TimeoutFuture::new(CONFIRMED_MS).await;
        let _ = saved.try_set(false);
    });
}

/// What the server gives for one safeguard, whether the form that changes it is open, and the way
/// to ask again.
type One = (
    RwSignal<Option<Result<Safeguard, Failure>>>,
    RwSignal<bool>,
    Retry,
);

/// The safeguard with the id in `id`, which comes from the address.
fn one(id: Memo<Option<String>>) -> One {
    let address = Memo::new(move |_| {
        id.with(|id| {
            let id = id.as_deref()?;
            Some(format!("/api/safeguards/{}", plain(id)))
        })
    });
    let safeguard = RwSignal::new(None);
    let retry = load(address, safeguard);
    let editing = RwSignal::new(false);
    // The form is about the safeguard that was open when it was asked for.
    Effect::new(move |_| {
        id.track();
        editing.set(false);
    });
    (safeguard, editing, retry)
}

/// `id` as a part of a request: nothing else than an id may shape it.
pub(super) fn plain(id: &str) -> &str {
    let plain = id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    if plain {
        id
    } else {
        "-"
    }
}

/// The form that changes the safeguard, while `editing`.
fn edit_form(
    safeguard: RwSignal<Option<Result<Safeguard, Failure>>>,
    editing: RwSignal<bool>,
    on_saved: Callback<Safeguard>,
) -> impl IntoView {
    move || {
        let safeguard = editing
            .get()
            .then(|| safeguard.get_untracked())
            .flatten()
            .and_then(Result::ok)?;
        Some(view! {
            <SafeguardForm
                safeguard=Some(safeguard)
                on_close=Callback::new(move |()| editing.set(false))
                on_saved=on_saved
            />
        })
    }
}

/// What the window and the page show of what the server gave.
fn loaded(safeguard: Option<Result<Safeguard, Failure>>, saved: RwSignal<bool>) -> Loaded {
    safeguard.map(|safeguard| match safeguard {
        Ok(safeguard) => Ok(Detail {
            id: safeguard.id.clone(),
            name: safeguard.title.clone(),
            meta: history(
                &safeguard.created_by,
                &safeguard.created_on,
                &safeguard.changed_by,
                &safeguard.changed_on,
            ),
            summary: ViewFn::from(move || summary(&safeguard, saved)),
            sections: ViewFn::default(),
        }),
        Err(Failure::NotFound) => Err(Problem::Hidden),
        Err(_) => Err(Problem::Failed),
    })
}

/// What kind of safeguard it is and what would show that it works.
fn summary(safeguard: &Safeguard, saved: RwSignal<bool>) -> impl IntoView {
    let criteria = safeguard.criteria.clone();
    let area = safeguard.area;
    let quiet = Memo::new(move |_| !saved.get());
    view! {
        <p>{t(area.summary())}</p>
        <p>
            <b>{t("safeguards.criteria")}</b>
            <br/>
            {if criteria.is_empty() {
                view! { <span class="muted">{t("safeguards.criteria.none")}</span> }.into_any()
            } else {
                view! { <span class="record-description">{criteria}</span> }.into_any()
            }}
        </p>
        <ToastStack>
            <Toast
                text=t("safeguards.saved")
                kind=MessageKind::Info
                close_label=t("inventory.toast.close")
                on_close=move |()| saved.set(false)
                hidden=quiet
            />
        </ToastStack>
    }
}

/// The dialog that adds a safeguard, or changes `safeguard`.
#[component]
fn SafeguardForm(
    safeguard: Option<Safeguard>,
    on_close: Callback<()>,
    /// Runs with the safeguard as the server stored it. The caller closes the form.
    on_saved: Callback<Safeguard>,
) -> impl IntoView {
    let new = safeguard.is_none();
    let (dialog_title, dialog_text, title_label) = if new {
        (
            t("safeguards.add"),
            t("safeguards.form.text"),
            "safeguards.form.title",
        )
    } else {
        (
            t("safeguards.form.edit"),
            String::new(),
            "safeguards.column.title",
        )
    };
    let id = StoredValue::new(safeguard.as_ref().map(|safeguard| safeguard.id.clone()));
    let title = RwSignal::new(
        safeguard
            .as_ref()
            .map_or_else(String::new, |safeguard| safeguard.title.clone()),
    );
    let criteria = RwSignal::new(
        safeguard
            .as_ref()
            .map_or_else(String::new, |safeguard| safeguard.criteria.clone()),
    );
    let area = RwSignal::new(Field::Preventive);
    let saving = RwSignal::new(false);
    let failure = RwSignal::new(None::<Failure>);

    let save = move |()| {
        if saving.get_untracked() {
            return;
        }
        let draft = Draft {
            title: title.get_untracked().trim().to_string(),
            criteria: criteria.get_untracked(),
            area: new.then(|| area.get_untracked()),
        };
        if draft.title.is_empty() {
            failure.set(Some(Failure::NameRequired));
            return;
        }
        failure.set(None);
        saving.set(true);
        spawn_local(async move {
            let request = match id.get_value() {
                Some(id) => Request::put(&format!("/api/safeguards/{id}")).json(&draft),
                None => Request::post("/api/safeguards").json(&draft),
            };
            // The form or its page may be gone by the time the answer is here.
            match ask::<Safeguard>(request).await {
                Ok(safeguard) => {
                    let _ = on_saved.try_run(safeguard);
                }
                Err(why) => {
                    let _ = saving.try_set(false);
                    let _ = failure.try_set(Some(why));
                }
            }
        });
    };
    let title_message = Signal::derive(move || match failure.get() {
        Some(Failure::NameRequired) => Some(t("safeguards.error.title-required")),
        Some(Failure::NameTooLong) => Some(t("safeguards.error.title-too-long")),
        _ => None,
    });
    let error = Signal::derive(move || match failure.get() {
        None | Some(Failure::NameRequired | Failure::NameTooLong) => None,
        Some(Failure::DescriptionTooLong) => Some(t("safeguards.error.criteria-too-long")),
        Some(Failure::NotAllowed) => Some(t("safeguards.error.not-allowed")),
        // The last three are about checks only.
        Some(
            Failure::NotFound
            | Failure::WhyRequired
            | Failure::AlreadyChecked
            | Failure::UnknownChoice
            | Failure::Unusable,
        ) => Some(t("inventory.error.not-saved")),
    });

    view! {
        <Dialog
            open=true
            title=dialog_title
            text=dialog_text
            confirm_label=t("inventory.save")
            cancel_label=t("inventory.cancel")
            on_confirm=save
            on_cancel=on_close
            loading=saving
            error=error
        >
            <TextField
                label=t(title_label)
                value=title
                on_input=move |text: String| {
                    failure.set(None);
                    title.set(text);
                }
                placeholder=TextProp::from(move || {
                    if new { t("safeguards.form.title-example") } else { String::new() }
                })
                message=title_message
            />
            {new.then(|| choice("safeguards.column.area", area))}
            <TextArea
                label=t("safeguards.form.criteria")
                value=criteria
                on_input=move |text: String| criteria.set(text)
            />
        </Dialog>
    }
}
