//! The risk register: its list, one risk in its window and on its page, and the form that adds or
//! changes a risk. The server decides what a person may do; see docs/risks.md.

mod list;

use gloo_net::http::Request;
use leptos::{prelude::*, task::spawn_local, text_prop::TextProp};
use leptos_router::hooks::{use_location, use_navigate};
use serde::{Deserialize, Serialize};

pub(super) use self::list::{List, Panel};
use super::inventory::{ask, choice, history, load, Choice, Failure};
use crate::{
    areas::records::{self, Detail, Loaded, Problem, RecordPage, RecordWindow, Terms},
    components::{
        banner::Notice, dialog::Dialog, text_area::TextArea, text_field::TextField,
    },
    i18n::t,
    page_area::Scrolling,
    page_states::Retry,
};

const TERMS: Terms = Terms {
    register: "/registers/risks",
    name: "risks.title",
    subtitle: "risks.record-subtitle",
};
/// The address of the list of risks among the registers.
pub(super) const LIST_PAGE: &str = "/registers?tab=risks";

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Likelihood {
    Unknown,
    Unlikely,
    Possible,
    Likely,
}

impl Choice for Likelihood {
    const ALL: &'static [Self] = &[Self::Unknown, Self::Unlikely, Self::Possible, Self::Likely];

    fn key(self) -> &'static str {
        match self {
            Self::Unknown => "risks.not-rated",
            Self::Unlikely => "risks.likelihood.unlikely",
            Self::Possible => "risks.likelihood.possible",
            Self::Likely => "risks.likelihood.likely",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Impact {
    Unknown,
    Minor,
    Serious,
    Severe,
}

impl Choice for Impact {
    const ALL: &'static [Self] = &[Self::Unknown, Self::Minor, Self::Serious, Self::Severe];

    fn key(self) -> &'static str {
        match self {
            Self::Unknown => "risks.not-rated",
            Self::Minor => "risks.impact.minor",
            Self::Serious => "risks.impact.serious",
            Self::Severe => "risks.impact.severe",
        }
    }
}

/// A rating in words. One that nobody has given stands back.
fn rating<C: Choice>(value: C, unknown: C) -> impl IntoView {
    view! { <span class:muted=value == unknown>{t(value.key())}</span> }
}

/// The supplier that a risk was added from.
#[derive(Clone, PartialEq, Deserialize)]
pub(super) struct Source {
    pub(super) id: String,
    pub(super) name: String,
}

/// A risk as the server gives it when it is opened.
#[derive(Clone, PartialEq, Deserialize)]
pub(super) struct Risk {
    id: String,
    title: String,
    description: String,
    likelihood: Likelihood,
    impact: Impact,
    /// Also missing for a person who may not see the supplier.
    source: Option<Source>,
    created_by: String,
    created_on: String,
    changed_by: String,
    changed_on: String,
}

/// What the form sends.
#[derive(Serialize)]
struct Draft {
    title: String,
    description: String,
    likelihood: Likelihood,
    impact: Impact,
    /// Only for a new risk: where a risk comes from stays.
    source: Option<String>,
}

/// The window over the list of risks, and the form that changes the risk in it.
#[component]
pub(super) fn Window(
    /// The id of the risk that the address names.
    open: Memo<Option<String>>,
    list: List,
) -> impl IntoView {
    let (risk, editing, retry) = one(open);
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
    let changed = Callback::new(move |changed: Risk| {
        editing.set(false);
        // The change can move the risk, or take it out of the search: the server says.
        list.load();
        if open.get_untracked().as_ref() == Some(&changed.id) {
            risk.set(Some(Ok(changed)));
        }
    });

    view! {
        <RecordWindow
            terms=TERMS
            open=Signal::derive(move || open.with(Option::is_some))
            record=Signal::derive(move || loaded(risk.get()))
            on_close=close
            on_open_page=open_page
            on_edit=Callback::new(move |()| editing.set(true))
            retry=retry
        />
        {edit_form(risk, editing, changed)}
    }
}

/// Opens the window of the risk with this id over the list.
pub(super) fn show() -> Callback<String> {
    let navigate = use_navigate();
    let scrolling: Scrolling = expect_context();
    let path = use_location().pathname;
    Callback::new(move |id: String| {
        // The window is a history entry of its own: the list keeps where it was.
        scrolling.remember(&path.get_untracked());
        records::enter(&navigate, &format!("/registers?tab=risks&record={id}"));
    })
}

/// `/registers/risks/<id>`: one risk.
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
    let (risk, editing, retry) = one(id);
    let navigate = use_navigate();
    let back = Callback::new(move |()| records::leave(&navigate, LIST_PAGE, false));
    let changed = Callback::new(move |changed: Risk| {
        editing.set(false);
        if id.get_untracked().as_ref() == Some(&changed.id) {
            risk.set(Some(Ok(changed)));
        }
    });

    view! {
        <RecordPage
            terms=TERMS
            record=Signal::derive(move || loaded(risk.get()))
            on_back=back
            on_edit=Callback::new(move |()| editing.set(true))
            retry=retry
        />
        {edit_form(risk, editing, changed)}
    }
}

/// What the server gives for one risk, whether the form that changes it is open, and the way to
/// ask again.
type One = (
    RwSignal<Option<Result<Risk, Failure>>>,
    RwSignal<bool>,
    Retry,
);

/// The risk with the id in `id`, which comes from the address.
fn one(id: Memo<Option<String>>) -> One {
    let address = Memo::new(move |_| {
        id.with(|id| {
            let id = id.as_deref()?;
            // Nothing else can be an id, and nothing else may shape the request.
            let plain = id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
            Some(format!("/api/risks/{}", if plain { id } else { "-" }))
        })
    });
    let risk = RwSignal::new(None);
    let retry = load(address, risk);
    let editing = RwSignal::new(false);
    // The form is about the risk that was open when it was asked for.
    Effect::new(move |_| {
        id.track();
        editing.set(false);
    });
    (risk, editing, retry)
}

/// The form that changes the risk, while `editing`.
fn edit_form(
    risk: RwSignal<Option<Result<Risk, Failure>>>,
    editing: RwSignal<bool>,
    on_saved: Callback<Risk>,
) -> impl IntoView {
    move || {
        let risk = editing
            .get()
            .then(|| risk.get_untracked())
            .flatten()
            .and_then(Result::ok)?;
        Some(view! {
            <RiskForm
                risk=Some(risk)
                on_close=Callback::new(move |()| editing.set(false))
                on_saved=on_saved
            />
        })
    }
}

/// What the window and the page show of what the server gave.
fn loaded(risk: Option<Result<Risk, Failure>>) -> Loaded {
    risk.map(|risk| match risk {
        Ok(risk) => Ok(Detail {
            id: risk.id.clone(),
            name: risk.title.clone(),
            meta: history(
                &risk.created_by,
                &risk.created_on,
                &risk.changed_by,
                &risk.changed_on,
            ),
            summary: ViewFn::from(move || summary(&risk)),
            sections: ViewFn::default(),
        }),
        Err(Failure::NotFound) => Err(Problem::Hidden),
        Err(_) => Err(Problem::Failed),
    })
}

/// What could happen, how it is rated and where it comes from.
fn summary(risk: &Risk) -> impl IntoView {
    let title = risk.title.clone();
    let description = risk.description.clone();
    let source = risk.source.clone();
    let (likelihood, impact) = (risk.likelihood, risk.impact);
    let unrated = likelihood == Likelihood::Unknown || impact == Impact::Unknown;
    view! {
        <p>
            <b>{t("risks.summary.what")}</b>
            " "
            {title}
        </p>
        {(!description.is_empty())
            .then(|| view! { <p class="record-description muted">{description}</p> })}
        <p>
            {t("risks.column.likelihood")}
            " "
            <b>{t(likelihood.key())}</b>
            " · "
            {t("risks.summary.impact")}
            " "
            <b>{t(impact.key())}</b>
        </p>
        {source
            .map(|source| {
                view! {
                    <p>
                        {t("risks.source")}
                        " "
                        <b>{source.name}</b>
                    </p>
                }
            })}
        {unrated.then(|| view! { <Notice text=t("risks.unrated")/> })}
    }
}

/// The dialog that adds a risk, from `source` when it is given, or changes `risk`.
#[component]
pub(super) fn RiskForm(
    risk: Option<Risk>,
    #[prop(optional)] source: Option<Source>,
    on_close: Callback<()>,
    /// Runs with the risk as the server stored it. The caller closes the form.
    on_saved: Callback<Risk>,
) -> impl IntoView {
    let dialog_title = if risk.is_some() {
        t("risks.form.edit")
    } else {
        t("risks.add")
    };
    let id = StoredValue::new(risk.as_ref().map(|risk| risk.id.clone()));
    let from = StoredValue::new(source.as_ref().map(|source| source.id.clone()));
    let title = RwSignal::new(
        risk.as_ref()
            .map_or_else(String::new, |risk| risk.title.clone()),
    );
    let description = RwSignal::new(
        risk.as_ref()
            .map_or_else(String::new, |risk| risk.description.clone()),
    );
    let likelihood = RwSignal::new(
        risk.as_ref()
            .map_or(Likelihood::Unknown, |risk| risk.likelihood),
    );
    let impact = RwSignal::new(risk.as_ref().map_or(Impact::Unknown, |risk| risk.impact));
    let saving = RwSignal::new(false);
    let failure = RwSignal::new(None::<Failure>);

    let save = move |()| {
        if saving.get_untracked() {
            return;
        }
        let draft = Draft {
            title: title.get_untracked().trim().to_string(),
            description: description.get_untracked(),
            likelihood: likelihood.get_untracked(),
            impact: impact.get_untracked(),
            source: from.get_value(),
        };
        if draft.title.is_empty() {
            failure.set(Some(Failure::NameRequired));
            return;
        }
        failure.set(None);
        saving.set(true);
        spawn_local(async move {
            let request = match id.get_value() {
                Some(id) => Request::put(&format!("/api/risks/{id}")).json(&draft),
                None => Request::post("/api/risks").json(&draft),
            };
            // The form or its page may be gone by the time the answer is here.
            match ask::<Risk>(request).await {
                Ok(risk) => {
                    let _ = on_saved.try_run(risk);
                }
                Err(why) => {
                    let _ = saving.try_set(false);
                    let _ = failure.try_set(Some(why));
                }
            }
        });
    };
    let title_message = Signal::derive(move || match failure.get() {
        Some(Failure::NameRequired) => Some(t("risks.error.title-required")),
        Some(Failure::NameTooLong) => Some(t("risks.error.title-too-long")),
        _ => None,
    });
    let error = Signal::derive(move || match failure.get() {
        None | Some(Failure::NameRequired | Failure::NameTooLong) => None,
        Some(Failure::DescriptionTooLong) => Some(t("inventory.error.description-too-long")),
        Some(Failure::NotAllowed) => Some(t("risks.error.not-allowed")),
        // The last three are about checks only.
        Some(
            Failure::NotFound
            | Failure::WhyRequired
            | Failure::AlreadyChecked
            | Failure::UnknownChoice
            | Failure::Unusable,
        ) => Some(t("inventory.error.not-saved")),
    });
    let source = source.map(|source| source.name);

    view! {
        <Dialog
            open=true
            title=dialog_title
            text=t("risks.form.text")
            confirm_label=t("inventory.save")
            cancel_label=t("inventory.cancel")
            on_confirm=save
            on_cancel=on_close
            loading=saving
            error=error
        >
            {source
                .clone()
                .map(|name| {
                    view! {
                        <p class="record-hint">
                            {t("risks.source")}
                            " "
                            <b>{name}</b>
                        </p>
                    }
                })}
            <div>
                <TextField
                    label=t("risks.form.title")
                    value=title
                    on_input=move |text: String| {
                        failure.set(None);
                        title.set(text);
                    }
                    placeholder=TextProp::from(|| t("risks.form.title-example"))
                    message=title_message
                />
                <p class="record-hint">{t("risks.form.title-hint")}</p>
            </div>
            {choice("risks.form.likelihood", likelihood)}
            {choice("risks.form.impact", impact)}
            <TextArea
                label=t("risks.form.description")
                value=description
                on_input=move |text: String| description.set(text)
            />
        </Dialog>
    }
}
