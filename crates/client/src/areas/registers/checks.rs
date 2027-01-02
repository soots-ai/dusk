//! The checks: their list, one check in its window and on its page, the form that applies a
//! safeguard and the form that says what a check found. The server decides what a person may do;
//! see docs/checks.md.

mod list;

use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local, text_prop::TextProp};
use leptos_router::hooks::{use_location, use_navigate};
use serde::{Deserialize, Serialize};

pub(super) use self::list::{List, Panel};
use super::{
    findings::FindingLink,
    inventory::{ask, choice, day, load, Choice, Failure},
    safeguards::{open_other, options, plain},
};
use crate::{
    areas::{
        records::{self, Detail, Loaded, Problem, RecordPage, RecordWindow, Terms},
        tasks::data::Gap,
    },
    capability::Capability,
    components::{
        badge::{Badge, BadgeKind},
        banner::{Banner, MessageKind, Notice},
        button::{Button, ButtonKind},
        dialog::Dialog,
        select::Select,
        text_area::TextArea,
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    page_area::Scrolling,
    page_states::{PageStates, Retry, State},
};

const TERMS: Terms = Terms {
    register: "/registers/checks",
    name: "checks.title",
    subtitle: "checks.record-subtitle",
};
/// The address of the list of checks among the registers.
pub(super) const LIST_PAGE: &str = "/registers?tab=checks";
/// How long a message that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 2_600;
/// The longest name of a safeguard that the title of the form shows.
const FORM_NAME: usize = 60;

/// Whether the safeguard is in place.
#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Presence {
    Unknown,
    Missing,
    Partial,
    Present,
    Inapplicable,
}

impl Choice for Presence {
    const ALL: &'static [Self] = &[
        Self::Unknown,
        Self::Missing,
        Self::Partial,
        Self::Present,
        Self::Inapplicable,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Unknown => "checks.answer.unknown",
            Self::Missing => "checks.in-place.no",
            Self::Partial => "checks.in-place.partly",
            Self::Present => "checks.in-place.yes",
            Self::Inapplicable => "checks.answer.not-applicable",
        }
    }
}

/// Whether the safeguard works.
#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Works {
    Unknown,
    Untested,
    Ineffective,
    Partial,
    Effective,
}

impl Choice for Works {
    const ALL: &'static [Self] = &[
        Self::Unknown,
        Self::Untested,
        Self::Ineffective,
        Self::Partial,
        Self::Effective,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Unknown => "checks.answer.unknown",
            Self::Untested => "checks.works.untested",
            Self::Ineffective => "checks.works.no",
            Self::Partial => "checks.works.partly",
            Self::Effective => "checks.works.yes",
        }
    }
}

/// What a check says about its safeguard, as the server works it out.
#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Verdict {
    Effective,
    Unproven,
    Weak,
    Missing,
    Unknown,
    Inapplicable,
    Unchecked,
}

impl Choice for Verdict {
    const ALL: &'static [Self] = &[
        Self::Effective,
        Self::Unproven,
        Self::Weak,
        Self::Missing,
        Self::Unknown,
        Self::Inapplicable,
        Self::Unchecked,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Effective => "checks.result.works",
            Self::Unproven => "checks.result.not-proven",
            Self::Weak => "checks.result.weak",
            Self::Missing => "checks.in-place.no",
            Self::Unknown => "checks.answer.unknown",
            Self::Inapplicable => "checks.answer.not-applicable",
            Self::Unchecked => "safeguards.not-checked",
        }
    }
}

impl Verdict {
    fn badge(self) -> impl IntoView {
        let kind = match self {
            Self::Effective => BadgeKind::Good,
            Self::Unproven => BadgeKind::Info,
            Self::Weak => BadgeKind::Warning,
            Self::Missing => BadgeKind::Bad,
            Self::Unknown => BadgeKind::Neutral,
            Self::Inapplicable | Self::Unchecked => BadgeKind::Outlined,
        };
        view! { <Badge text=t(self.key()) kind=kind/> }
    }
}

/// Where a safeguard is applied, as the person may be told.
#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Place {
    Organisation,
    Record(String),
    Hidden,
}

impl Place {
    pub(super) fn words(&self) -> String {
        match self {
            Self::Organisation => t("checks.place.organisation"),
            Self::Record(name) => name.clone(),
            Self::Hidden => t("checks.place.hidden"),
        }
    }
}

/// What the latest check of a safeguard in one place says.
#[derive(Clone, Deserialize)]
pub(super) struct Outcome {
    result: Verdict,
    place: Place,
}

impl Outcome {
    /// The result and the place it is about, as a risk shows it beside its safeguard.
    pub(super) fn view(self) -> impl IntoView {
        view! {
            <span class="record-outcome">
                {self.result.badge()}
                <span class="muted">{self.place.words()}</span>
            </span>
        }
    }
}

#[derive(Clone, PartialEq, Deserialize)]
struct Named {
    id: String,
    title: String,
}

/// A check as the server gives it when it is opened.
#[derive(Clone, PartialEq, Deserialize)]
struct Check {
    id: String,
    safeguard: Named,
    criteria: String,
    place: Place,
    result: Verdict,
    answers: Option<Answers>,
    applied_by: String,
    applied_on: String,
    /// The finding of this check, when it has one that the person may view.
    finding: Option<String>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Answers {
    in_place: Presence,
    works: Works,
    why: String,
    checked_by: String,
    checked_on: String,
}

/// What the name of a check says: the question it answers.
fn title(safeguard: &str) -> String {
    t_with("checks.name", &[("title", safeguard)])
}

/// What the server gives for one check, the way to ask again, and what the window or the page
/// does with it.
#[derive(Clone, Copy)]
struct One {
    check: RwSignal<Option<Result<Check, Failure>>>,
    retry: Retry,
    /// The form that says what the check found is open.
    checking: RwSignal<bool>,
    /// What was just recorded, for as long as the message says so.
    recorded: RwSignal<Option<Verdict>>,
}

/// The check with the id in `id`, which comes from the address.
fn one(id: Memo<Option<String>>) -> One {
    let address = Memo::new(move |_| {
        id.with(|id| {
            let id = id.as_deref()?;
            Some(format!("/api/checks/{}", plain(id)))
        })
    });
    let check = RwSignal::new(None);
    let retry = load(address, check);
    let checking = RwSignal::new(false);
    let recorded = RwSignal::new(None);
    // The form and the message are about the check that was open.
    Effect::new(move |_| {
        id.track();
        checking.set(false);
        recorded.set(None);
    });
    One {
        check,
        retry,
        checking,
        recorded,
    }
}

/// The window over the list of checks, and the form that says what the check in it found.
#[component]
pub(super) fn Window(
    /// The id of the check that the address names.
    open: Memo<Option<String>>,
    list: List,
    /// Runs when a check was given its result, which can make a finding.
    on_checked: Callback<()>,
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

    view! {
        <RecordWindow
            terms=TERMS
            open=Signal::derive(move || open.with(Option::is_some))
            record=Signal::derive(move || loaded(one))
            on_close=close
            on_open_page=open_page
            retry=one.retry
        />
        {check_form(
            one,
            open,
            Callback::new(move |()| {
                list.load();
                on_checked.run(());
            }),
        )}
    }
}

/// `/registers/checks/<id>`: one check.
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

    view! {
        <RecordPage
            terms=TERMS
            record=Signal::derive(move || loaded(one))
            on_back=back
            retry=one.retry
        />
        {check_form(one, id, Callback::new(|()| {}))}
    }
}

/// Opens the window of the check with this id over the list.
fn show() -> Callback<String> {
    let navigate = use_navigate();
    let scrolling: Scrolling = expect_context();
    let path = use_location().pathname;
    Callback::new(move |id: String| {
        // The window is a history entry of its own: the list keeps where it was.
        scrolling.remember(&path.get_untracked());
        records::enter(&navigate, &format!("/registers?tab=checks&record={id}"));
    })
}

/// The form that says what the check found, while it is asked for. `on_changed` runs when the
/// check is no longer what the list may show.
fn check_form(one: One, id: Memo<Option<String>>, on_changed: Callback<()>) -> impl IntoView {
    let saved = Callback::new(move |saved: Check| {
        one.checking.set(false);
        on_changed.run(());
        if id.get_untracked().as_ref() == Some(&saved.id) {
            let result = saved.result;
            one.check.set(Some(Ok(saved)));
            one.recorded.set(Some(result));
            spawn_local(async move {
                TimeoutFuture::new(CONFIRMED_MS).await;
                let _ = one.recorded.try_set(None);
            });
        }
    });
    // Somebody else was first: what stands behind the form is no longer so.
    let stale = Callback::new(move |()| {
        one.retry.run.run(());
        on_changed.run(());
    });

    move || {
        let check = one
            .checking
            .get()
            .then(|| one.check.get_untracked())
            .flatten()
            .and_then(Result::ok)?;
        Some(view! {
            <CheckForm
                check=check
                on_close=Callback::new(move |()| one.checking.set(false))
                on_saved=saved
                on_stale=stale
            />
        })
    }
}

/// What the window and the page show of what the server gave.
fn loaded(one: One) -> Loaded {
    one.check.get().map(|check| match check {
        Ok(check) => {
            let sections = check.clone();
            Ok(Detail {
                id: check.id.clone(),
                name: title(&check.safeguard.title),
                meta: t_with(
                    "checks.applied-by",
                    &[
                        ("name", &check.applied_by),
                        ("date", &day(&check.applied_on)),
                    ],
                ),
                summary: ViewFn::from(move || summary(&check, one)),
                sections: ViewFn::from(move || self::sections(&sections)),
            })
        }
        Err(Failure::NotFound) => Err(Problem::Hidden),
        Err(_) => Err(Problem::Failed),
    })
}

/// The result, who checked it and what was answered, and the way to check what has not been.
fn summary(check: &Check, one: One) -> impl IntoView {
    let name = title(&check.safeguard.title);
    let place = check.place.words();
    let result = check.result;
    let quiet = Memo::new(move |_| one.recorded.get().is_none());
    let found = match check.answers.clone() {
        Some(answers) => {
            let by = t_with(
                "checks.checked-by",
                &[
                    ("date", &day(&answers.checked_on)),
                    ("name", &answers.checked_by),
                ],
            );
            view! {
                <p class="muted">{by}</p>
                <div class="check-answers">
                    <div>
                        <span class="muted">{t("checks.column.in-place")}</span>
                        <br/>
                        <b>{t(answers.in_place.key())}</b>
                    </div>
                    <div>
                        <span class="muted">{t("checks.works")}</span>
                        <br/>
                        <b>{t(answers.works.key())}</b>
                    </div>
                </div>
                {(!answers.why.is_empty())
                    .then(|| view! { <p class="record-description">{answers.why}</p> })}
            }
            .into_any()
        }
        None => view! {
            <p class="muted">{t("checks.state.in-progress")}</p>
            <Notice text=t("checks.unchecked")/>
            <p>
                <Button
                    label=t("checks.check")
                    icon=Icon::ClipboardCheck
                    kind=ButtonKind::Outlined
                    small=true
                    capability=Capability::EditRecords
                    on_press=move |()| one.checking.set(true)
                />
            </p>
        }
        .into_any(),
    };
    view! {
        <p>
            <b>{name}</b>
            " "
            {result.badge()}
        </p>
        <p>{t("checks.applies-to")} " " <b>{place}</b></p>
        {found}
        <ToastStack>
            <Toast
                text=move || {
                    one.recorded
                        .get()
                        .map(|result| {
                            t_with("checks.recorded", &[("value", &t(result.key()))])
                        })
                        .unwrap_or_default()
                }
                kind=MessageKind::Info
                close_label=t("inventory.toast.close")
                on_close=move |()| one.recorded.set(None)
                hidden=quiet
            />
        </ToastStack>
    }
}

/// What would show that the safeguard works, and which safeguard was checked where.
fn sections(check: &Check) -> impl IntoView {
    let criteria = check.criteria.clone();
    let criteria = if criteria.is_empty() {
        view! { <p class="record-hint muted">{t("safeguards.criteria.none")}</p> }.into_any()
    } else {
        view! { <p class="record-hint record-description">{criteria}</p> }.into_any()
    };
    // A check with a finding fell short in one of these two ways.
    let gap = match check.result {
        Verdict::Missing => Gap::Missing,
        _ => Gap::Weak,
    };
    let finding = check.finding.clone().map(|id| {
        records::section(
            t("findings.title"),
            view! {
                <FindingLink
                    id=id
                    result=gap
                    safeguard=check.safeguard.title.clone()
                    check=title(&check.safeguard.title)
                />
            },
        )
    });
    view! {
        {records::section(t("checks.criteria"), criteria)}
        {finding}
        {records::section(
            t("checks.safeguard-checked"),
            view! {
                <SafeguardLink
                    safeguard=check.safeguard.clone()
                    place=check.place.words()
                    check=title(&check.safeguard.title)
                />
            },
        )}
    }
}

/// The safeguard of a check, which opens it, and where it is applied.
#[component]
fn SafeguardLink(safeguard: Named, place: String, check: String) -> impl IntoView {
    let open = open_other(
        "/registers/safeguards",
        "/registers?tab=safeguards&record=",
        ("checks.kind", check),
    );
    let id = safeguard.id;
    view! {
        <ul class="record-links">
            <li>
                <span class="record-link">
                    <Button
                        label=safeguard.title
                        kind=ButtonKind::Quiet
                        attr:data-kind-name=t("safeguards.column.title")
                        on_press=move |()| open.run(id.clone())
                    />
                </span>
                <span class="muted">{place}</span>
            </li>
        </ul>
    }
}

/// What the form sends.
#[derive(Serialize)]
struct Finding {
    in_place: Presence,
    works: Works,
    why: String,
}

/// The dialog that says what a check found. Both answers start at unknown.
#[component]
fn CheckForm(
    check: Check,
    on_close: Callback<()>,
    /// Runs with the check as the server stored it. The caller closes the form.
    on_saved: Callback<Check>,
    /// Runs when the check turns out to have its answers already.
    on_stale: Callback<()>,
) -> impl IntoView {
    let mut name = check.safeguard.title;
    if name.chars().count() > FORM_NAME {
        name = name.chars().take(FORM_NAME - 1).chain(['…']).collect();
    }
    let criteria = check.criteria;
    let proof = move || {
        let criteria = if criteria.is_empty() {
            t("safeguards.criteria.none")
        } else {
            criteria.clone()
        };
        t_with("checks.form.proof", &[("value", &criteria)])
    };
    let id = StoredValue::new(check.id);
    let in_place = RwSignal::new(Presence::Unknown);
    let works = RwSignal::new(Works::Unknown);
    let why = RwSignal::new(String::new());
    let saving = RwSignal::new(false);
    let failure = RwSignal::new(None::<Failure>);

    let save = move |()| {
        if saving.get_untracked() {
            return;
        }
        let finding = Finding {
            in_place: in_place.get_untracked(),
            works: works.get_untracked(),
            why: why.get_untracked(),
        };
        if finding.in_place == Presence::Inapplicable && finding.why.trim().is_empty() {
            failure.set(Some(Failure::WhyRequired));
            return;
        }
        failure.set(None);
        saving.set(true);
        spawn_local(async move {
            let address = format!("/api/checks/{}/result", id.get_value());
            let request = Request::put(&address).json(&finding);
            // The form or its page may be gone by the time the answer is here.
            match ask::<Check>(request).await {
                Ok(check) => {
                    let _ = on_saved.try_run(check);
                }
                Err(why) => {
                    let _ = saving.try_set(false);
                    let _ = failure.try_set(Some(why));
                    if why == Failure::AlreadyChecked {
                        let _ = on_stale.try_run(());
                    }
                }
            }
        });
    };
    let why_message = Signal::derive(move || {
        (failure.get() == Some(Failure::WhyRequired)).then(|| t("checks.error.why-required"))
    });
    let error = Signal::derive(move || match failure.get() {
        None | Some(Failure::WhyRequired) => None,
        Some(Failure::AlreadyChecked) => Some(t("checks.error.already")),
        Some(Failure::DescriptionTooLong) => Some(t("checks.error.why-too-long")),
        Some(Failure::NotAllowed) => Some(t("checks.error.not-allowed")),
        Some(
            Failure::NameRequired
            | Failure::NameTooLong
            | Failure::UnknownChoice
            | Failure::NotFound
            | Failure::Unusable,
        ) => Some(t("inventory.error.not-saved")),
    });

    view! {
        <Dialog
            open=true
            title=t_with("checks.form.title", &[("name", &name)])
            text=check.place.words()
            confirm_label=t("checks.form.save")
            cancel_label=t("inventory.cancel")
            on_confirm=save
            on_cancel=on_close
            loading=saving
            error=error
        >
            <Notice text=TextProp::from(proof.clone())/>
            <p class="record-hint">{t("checks.form.note")}</p>
            {choice("checks.form.in-place", in_place)}
            <div>
                {choice("checks.form.works", works)}
                <p class="record-hint">{t("checks.form.works-hint")}</p>
            </div>
            <TextArea
                label=t("checks.form.why")
                value=why
                on_input=move |text: String| {
                    failure.set(None);
                    why.set(text);
                }
                placeholder=TextProp::from(|| t("checks.form.why-example"))
                message=why_message
            />
        </Dialog>
    }
}

/// What the form that applies a safeguard offers.
#[derive(Clone, Deserialize)]
struct Choices {
    safeguards: Vec<Named>,
    places: Vec<Named>,
}

/// What the form that applies a safeguard sends.
#[derive(Serialize)]
struct Application {
    safeguard: String,
    /// None is the whole organisation.
    place: Option<String>,
}

/// The dialog that applies a safeguard to a place.
#[component]
fn ApplyForm(on_close: Callback<()>, on_saved: Callback<()>) -> impl IntoView {
    let choices = RwSignal::new(None::<Result<Choices, Failure>>);
    let address = Memo::new(|_| Some(String::from("/api/checks/choices")));
    let retry = load(address, choices);
    // The places of the chosen safeguard and of the chosen place in their lists. Of the places,
    // the first one is the whole organisation.
    let safeguard = RwSignal::new(0);
    let place = RwSignal::new(0_usize);
    let saving = RwSignal::new(false);
    let failure = RwSignal::new(None::<Failure>);
    // There is no safeguard to choose.
    let nothing = RwSignal::new(false);

    let save = move |()| {
        if saving.get_untracked() {
            return;
        }
        // Without the choices there is nothing to send: the form says why.
        let Some(Ok(offered)) = choices.get_untracked() else {
            return;
        };
        let Some(chosen) = offered.safeguards.get(safeguard.get_untracked()) else {
            nothing.set(true);
            return;
        };
        let application = Application {
            safeguard: chosen.id.clone(),
            place: place
                .get_untracked()
                .checked_sub(1)
                .and_then(|at| offered.places.get(at))
                .map(|place| place.id.clone()),
        };
        failure.set(None);
        saving.set(true);
        spawn_local(async move {
            let request = Request::post("/api/checks").json(&application);
            // The form or its page may be gone by the time the answer is here.
            match ask::<Check>(request).await {
                Ok(_) => {
                    let _ = on_saved.try_run(());
                }
                Err(why) => {
                    let _ = saving.try_set(false);
                    let _ = failure.try_set(Some(why));
                }
            }
        });
    };
    let error = Signal::derive(move || {
        if nothing.get() {
            return Some(t("safeguards.link.first"));
        }
        match failure.get() {
            None => None,
            Some(Failure::NotAllowed) => Some(t("checks.error.not-allowed")),
            Some(Failure::UnknownChoice) => Some(t("checks.error.gone")),
            Some(_) => Some(t("inventory.error.not-saved")),
        }
    });

    view! {
        <Dialog
            open=true
            title=t("checks.apply")
            text=t("checks.apply.text")
            confirm_label=t("inventory.save")
            cancel_label=t("inventory.cancel")
            on_confirm=save
            on_cancel=on_close
            loading=saving
            error=error
        >
            {move || match choices.get() {
                None => view! { <PageStates state=State::Loading/> }.into_any(),
                Some(Err(_)) => {
                    view! {
                        <Banner
                            text=t("checks.choices-failed")
                            kind=MessageKind::Error
                            close_label=t("state.retry")
                            on_close=retry.run
                            loading=retry.busy
                        />
                    }
                        .into_any()
                }
                Some(Ok(offered)) => choose(offered, safeguard, place).into_any(),
            }}
        </Dialog>
    }
}

/// The two choices of the form that applies a safeguard.
fn choose(offered: Choices, safeguard: RwSignal<usize>, place: RwSignal<usize>) -> impl IntoView {
    let safeguards = options(offered.safeguards.iter().map(|named| named.title.as_str()));
    let organisation = t("checks.place.organisation");
    let places = options(
        std::iter::once(organisation.as_str())
            .chain(offered.places.iter().map(|named| named.title.as_str())),
    );
    view! {
        {pick("safeguards.column.title", safeguards, safeguard)}
        {pick("checks.form.place", places, place)}
    }
}

/// A select that keeps the place of the chosen option in `chosen`.
fn pick(label: &str, options: Vec<String>, chosen: RwSignal<usize>) -> impl IntoView {
    let texts = options.clone();
    let shown = options.clone();
    let value = Signal::derive(move || shown.get(chosen.get()).cloned());
    let on_change = move |text: String| {
        if let Some(at) = texts.iter().position(|option| *option == text) {
            chosen.set(at);
        }
    };
    view! { <Select label=t(label) options=options value=value on_change=on_change/> }
}
