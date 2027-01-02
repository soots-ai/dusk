//! Management decisions on an open risk: its treatment, the dialog that asks management to decide,
//! and the request, in which the decision is recorded. The server decides what a person may do;
//! see docs/risks.md.

use std::pin::pin;

use futures::future::{select, Either};
use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local, text_prop::TextProp};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use super::{
    records,
    registers::{day, history},
    Area, OpenRecord,
};
use crate::{
    capability::{self, Capability},
    components::{
        badge::{Badge, BadgeKind},
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        dialog::Dialog,
        select::Select,
        side_panel::{Back, SidePanel},
        text_area::TextArea,
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    page_states::{self, PageData, PageStates, Retry, State},
    sign_in,
};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/decisions/en.json"),
        include_str!("../../locales/decisions/nl.json"),
    ],
    record_section: section,
    ..Area::EMPTY
};

/// How long a message that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 2_600;
/// How much of a question names its request: on the risk, and at the head of the request.
const LINK_LENGTH: usize = 70;
const TITLE_LENGTH: usize = 80;
/// The longest name the back button shows.
const BACK_LENGTH: usize = 46;

/// How management treats a risk.
#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Treatment {
    Reduce,
    Accept,
    Share,
    Avoid,
}

impl Treatment {
    /// In the order in which the request offers them.
    const ALL: [Self; 4] = [Self::Reduce, Self::Accept, Self::Share, Self::Avoid];

    fn key(self) -> &'static str {
        match self {
            Self::Reduce => "decisions.treatment.reduce",
            Self::Accept => "decisions.treatment.accept",
            Self::Share => "decisions.treatment.share",
            Self::Avoid => "decisions.treatment.avoid",
        }
    }
}

/// A request to management as the server gives it.
#[derive(Clone, Deserialize)]
struct Asked {
    id: String,
    question: String,
    asked_of: String,
    asked_by: String,
    asked_on: String,
    /// This and what follows are missing until the decision is recorded.
    outcome: Option<Treatment>,
    why: Option<String>,
    decided_by: Option<String>,
    decided_on: Option<String>,
}

/// Where the treatment of a risk stands.
#[derive(Clone, Deserialize)]
struct Standing {
    request: Option<Asked>,
}

/// Somebody who can be asked.
#[derive(Clone, Deserialize)]
struct Person {
    id: String,
    email: String,
}

#[derive(Serialize)]
struct Question {
    question: String,
    to: String,
}

#[derive(Serialize)]
struct Decision {
    outcome: Treatment,
    why: String,
}

/// Why the server did not give what was asked.
#[derive(Clone, Copy, PartialEq)]
enum Failure {
    QuestionRequired,
    QuestionTooLong,
    PersonUnknown,
    AlreadyAsked,
    WhyRequired,
    WhyTooLong,
    AlreadyDecided,
    NotAllowed,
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
        let reason = refusal.map(|refusal| refusal.reason).unwrap_or_default();
        if let Some(address) = sign_in::destination(status, &reason) {
            // Fails only for an address that is none, which these are not.
            let _ = window().location().replace(address);
        }
        Err(match reason.as_str() {
            "question_required" => Failure::QuestionRequired,
            "question_too_long" => Failure::QuestionTooLong,
            "person_unknown" => Failure::PersonUnknown,
            "already_asked" => Failure::AlreadyAsked,
            "why_required" => Failure::WhyRequired,
            "why_too_long" => Failure::WhyTooLong,
            "already_decided" => Failure::AlreadyDecided,
            "not_allowed" => Failure::NotAllowed,
            _ => Failure::Unusable,
        })
    });
    match select(answer, TimeoutFuture::new(sign_in::LIMIT_MS)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Err(Failure::Unusable),
    }
}

/// What the decisions add to an open record: the treatment of a risk.
fn section(record: &OpenRecord) -> Option<AnyView> {
    (record.register == "/registers/risks").then(|| {
        let (risk, name) = (record.id.clone(), record.name.clone());
        view! { <OfRisk risk=risk name=name/> }.into_any()
    })
}

/// What a message says after something was asked or recorded, or when that did not work.
#[derive(Clone, PartialEq)]
enum Said {
    Asked(String),
    Recorded,
    AlreadyAsked,
    AlreadyDecided,
    WhyRequired,
    WhyTooLong,
    NotAllowed,
    NotSaved,
}

impl Said {
    fn text(&self) -> String {
        t(match self {
            Self::Asked(person) => return t_with("decisions.asked", &[("name", person)]),
            Self::Recorded => "decisions.recorded",
            Self::AlreadyAsked => "decisions.error.already-asked",
            Self::AlreadyDecided => "decisions.error.already-decided",
            Self::WhyRequired => "decisions.error.why-required",
            Self::WhyTooLong => "decisions.error.why-too-long",
            Self::NotAllowed => "decisions.error.decide-not-allowed",
            Self::NotSaved => "decisions.error.not-saved",
        })
    }

    fn failed(&self) -> bool {
        !matches!(self, Self::Asked(_) | Self::Recorded)
    }
}

#[derive(Clone, Copy)]
struct Messages {
    said: RwSignal<Option<Said>>,
    /// The number of the newest message: only its own time takes it away.
    newest: StoredValue<u64>,
}

impl Messages {
    fn new() -> Self {
        Self {
            said: RwSignal::new(None),
            newest: StoredValue::new(0),
        }
    }

    fn say(self, message: Said) {
        let Some(number) = self.newest.try_get_value().map(|number| number + 1) else {
            return;
        };
        self.newest.set_value(number);
        let failed = message.failed();
        self.said.set(Some(message));
        // A failure stays until the person closes it.
        if !failed {
            spawn_local(async move {
                TimeoutFuture::new(CONFIRMED_MS).await;
                if self.newest.try_get_value() == Some(number) {
                    self.said.set(None);
                }
            });
        }
    }

    fn view(self) -> impl IntoView {
        let said = self.said;
        view! {
            <ToastStack>
                <Toast
                    text=move || said.get().map(|said| said.text()).unwrap_or_default()
                    kind=Signal::derive(move || {
                        if said.get().is_some_and(|said| said.failed()) {
                            MessageKind::Error
                        } else {
                            MessageKind::Info
                        }
                    })
                    close_label=t("inventory.toast.close")
                    on_close=move |()| said.set(None)
                    hidden=Signal::derive(move || said.get().is_none())
                />
            </ToastStack>
        }
    }
}

/// What a person has filled in of a decision that is not recorded yet.
#[derive(Clone, Copy)]
struct Draft {
    outcome: RwSignal<Treatment>,
    why: RwSignal<String>,
    saving: RwSignal<bool>,
}

/// The parts of an open risk that the request and its form share.
#[derive(Clone, Copy)]
struct Shared {
    standing: RwSignal<Option<Result<Standing, Failure>>>,
    retry: Retry,
    draft: Draft,
    messages: Messages,
    /// Whether the request is open.
    reading: RwSignal<bool>,
}

impl Shared {
    fn asked(self) -> Option<Asked> {
        self.standing
            .with(|standing| standing.as_ref()?.as_ref().ok()?.request.clone())
    }

    /// Records the decision on the request with this id.
    fn record(self, id: &str) {
        let Draft {
            outcome,
            why,
            saving,
        } = self.draft;
        if saving.get_untracked() {
            return;
        }
        self.messages.said.set(None);
        let decision = Decision {
            outcome: outcome.get_untracked(),
            why: why.get_untracked().trim().to_string(),
        };
        if decision.why.is_empty() {
            self.messages.say(Said::WhyRequired);
            return;
        }
        saving.set(true);
        let address = format!("/api/decisions/{id}");
        spawn_local(async move {
            let request = Request::post(&address).json(&decision);
            let answer = ask::<Standing>(request).await;
            // The risk may be closed by the time the answer is here.
            if saving.try_set(false).is_some() {
                return;
            }
            let failure = match answer {
                Ok(standing) => {
                    self.standing.set(Some(Ok(standing)));
                    why.set(String::new());
                    return self.messages.say(Said::Recorded);
                }
                Err(failure) => failure,
            };
            self.messages.say(match failure {
                Failure::WhyRequired => Said::WhyRequired,
                Failure::WhyTooLong => Said::WhyTooLong,
                Failure::AlreadyDecided => Said::AlreadyDecided,
                Failure::NotAllowed => Said::NotAllowed,
                _ => Said::NotSaved,
            });
            // What stands on the page is no longer so.
            if failure == Failure::AlreadyDecided {
                self.retry.run.run(());
            }
        });
    }
}

/// The section "Treatment" of an open risk.
#[component]
fn OfRisk(risk: String, name: String) -> impl IntoView {
    let address = StoredValue::new(format!("/api/risks/{risk}/decision"));
    let standing = RwSignal::new(None);
    let retry = page_states::load(
        move || ask::<Standing>(Request::get(&address.get_value()).build()),
        standing,
    );
    let shared = Shared {
        standing,
        retry,
        draft: Draft {
            outcome: RwSignal::new(Treatment::Reduce),
            why: RwSignal::new(String::new()),
            saving: RwSignal::new(false),
        },
        messages: Messages::new(),
        reading: RwSignal::new(false),
    };
    let asking = RwSignal::new(false);
    let risk_name = StoredValue::new(name);

    let treatment = move || {
        let body = match standing.get() {
            None => view! { <PageStates state=State::Loading/> }.into_any(),
            Some(Err(_)) => failed(retry),
            Some(Ok(Standing { request: None })) => not_decided(asking),
            Some(Ok(Standing {
                request: Some(request),
            })) => match request.outcome {
                None => waiting(&request, shared.reading),
                Some(outcome) => decided(outcome, &request),
            },
        };
        records::section(t("decisions.section"), body)
    };
    let on_asked = Callback::new(move |(answer, person): (Standing, String)| {
        asking.set(false);
        standing.set(Some(Ok(answer)));
        shared.messages.say(Said::Asked(person));
    });
    let on_already = Callback::new(move |()| {
        asking.set(false);
        shared.messages.say(Said::AlreadyAsked);
        retry.run.run(());
    });

    view! {
        {treatment}
        {move || {
            asking
                .get()
                .then(|| {
                    view! {
                        <AskForm
                            address=address.get_value()
                            risk=risk_name.get_value()
                            on_close=Callback::new(move |()| asking.set(false))
                            on_asked=on_asked
                            on_already=on_already
                        />
                    }
                })
        }}
        {request_panel(shared, risk_name)}
        // Under the open request a message would be out of reach.
        {move || (!shared.reading.get()).then(|| shared.messages.view())}
    }
}

fn failed(retry: Retry) -> AnyView {
    view! {
        <Banner
            text=t("records.load-failed")
            kind=MessageKind::Error
            close_label=t("state.retry")
            on_close=retry.run
            loading=retry.busy
        />
    }
    .into_any()
}

/// A risk that nobody has asked about.
fn not_decided(asking: RwSignal<bool>) -> AnyView {
    view! {
        <p class="record-hint muted">{t("decisions.not-decided")}</p>
        <div class="record-action">
            <Button
                label=t("decisions.ask")
                icon=Icon::Stamp
                kind=ButtonKind::Outlined
                small=true
                capability=Capability::AskManagement
                on_press=move |()| asking.set(true)
            />
        </div>
    }
    .into_any()
}

/// A risk with a request that waits, which opens it.
fn waiting(request: &Asked, reading: RwSignal<bool>) -> AnyView {
    let question = cut(&request.question, LINK_LENGTH);
    view! {
        <p class="record-treatment">{t("decisions.waiting-management")}</p>
        <ul class="record-links">
            <li>
                <span class="record-link">
                    <Button
                        label=question
                        kind=ButtonKind::Quiet
                        attr:data-kind-name=t("decisions.kind")
                        on_press=move |()| reading.set(true)
                    />
                </span>
            </li>
        </ul>
    }
    .into_any()
}

/// A risk that management has decided about.
fn decided(outcome: Treatment, request: &Asked) -> AnyView {
    let by = request.decided_by.clone().unwrap_or_default();
    let on = day(request.decided_on.as_deref().unwrap_or_default());
    let why = request.why.clone().unwrap_or_default();
    view! {
        <p class="record-treatment">
            <b>{t(outcome.key())}</b>
            {t_with("decisions.decided-by", &[("name", &by), ("date", &on)])}
            <br/>
            <span class="record-description muted">{why}</span>
        </p>
    }
    .into_any()
}

/// The request in a panel over the risk: what was asked, and the decision or the way to record it.
fn request_panel(shared: Shared, risk: StoredValue<String>) -> impl IntoView {
    let reading = shared.reading;
    let close = Callback::new(move |()| reading.set(false));
    let title = move || {
        shared.asked().map_or_else(
            || t("decisions.kind"),
            |request| cut(&request.question, TITLE_LENGTH),
        )
    };
    let back = Signal::derive(move || {
        let name = cut(&risk.get_value(), BACK_LENGTH);
        Some(Back::new(t_with(
            "records.back-to",
            &[("label", &t("risks.column.title")), ("name", &name)],
        )))
    });
    let footer = ViewFn::from(move || view! { <Button label=t("records.close") on_press=close/> });
    let decider = capability::permitted(Some(Capability::AcceptRisk));

    view! {
        <SidePanel
            open=reading
            title=TextProp::from(title)
            close_label=t("records.close")
            on_close=close
            description=Signal::derive(|| Some(t("decisions.record-subtitle")))
            back=back
            on_back=close
            footer=Some(footer)
        >
            {move || match shared.standing.get() {
                None => view! { <PageStates state=State::Loading/> }.into_any(),
                Some(Err(_)) => failed(shared.retry),
                Some(Ok(standing)) => {
                    standing
                        .request
                        .map(|request| {
                            request_body(shared, request, risk.get_value(), decider.get())
                        })
                        .into_any()
                }
            }}
            {shared.messages.view()}
        </SidePanel>
    }
}

fn request_body(shared: Shared, request: Asked, risk: String, decider: bool) -> impl IntoView {
    let asked = t_with(
        "decisions.asked-by",
        &[
            ("name", &request.asked_by),
            ("value", &request.asked_of),
            ("date", &day(&request.asked_on)),
        ],
    );
    let open = request.outcome.is_none();
    let (state, kind) = if open {
        ("decisions.state.open", BadgeKind::Warning)
    } else {
        ("decisions.state.closed", BadgeKind::Neutral)
    };
    let meta = history(
        &request.asked_by,
        &request.asked_on,
        request.decided_by.as_ref().unwrap_or(&request.asked_by),
        request.decided_on.as_ref().unwrap_or(&request.asked_on),
    );
    let about = view! {
        <span class="record-link">
            <Button
                label=risk
                kind=ButtonKind::Quiet
                attr:data-kind-name=t("risks.column.title")
                on_press=move |()| shared.reading.set(false)
            />
        </span>
    };
    let decision = match request.outcome {
        Some(outcome) => view! {
            <p class="record-treatment">
                <b>{t(outcome.key())}</b>
                <br/>
                <span class="record-description muted">{request.why}</span>
            </p>
        }
        .into_any(),
        None if decider => form(shared, request.id),
        None => view! {
            <p class="record-hint muted">
                {t_with("decisions.waiting-for", &[("name", &request.asked_of)])}
            </p>
        }
        .into_any(),
    };
    view! {
        <div class="dsum">
            <p>
                <b>{request.question}</b>
            </p>
            <p>{asked} " · " <Badge text=t(state) kind=kind/></p>
        </div>
        {records::section(t("decisions.about"), about)}
        <div class="record-decision">{decision}</div>
        <p class="record-meta">{meta}</p>
    }
}

/// The form in which the decision is recorded.
fn form(shared: Shared, id: String) -> AnyView {
    let Draft {
        outcome,
        why,
        saving,
    } = shared.draft;
    let options = Treatment::ALL.map(|treatment| t(treatment.key())).to_vec();
    view! {
        <Select
            label=t("decisions.your-decision")
            options=options
            value=Signal::derive(move || Some(t(outcome.get().key())))
            on_change=move |name: String| {
                let named = Treatment::ALL.into_iter().find(|each| t(each.key()) == name);
                if let Some(named) = named {
                    outcome.set(named);
                }
            }
        />
        <TextArea
            label=t("decisions.why")
            value=why
            placeholder=t("decisions.why-hint")
            on_input=move |text: String| why.set(text)
        />
        <div class="record-action">
            <Button
                label=t("decisions.record")
                icon=Icon::Stamp
                loading=saving
                on_press=move |()| shared.record(&id)
            />
        </div>
    }
    .into_any()
}

/// The dialog that asks management to decide.
#[component]
fn AskForm(
    /// Where the question is sent.
    address: String,
    /// What the risk is called, which the question starts with.
    risk: String,
    on_close: Callback<()>,
    /// Runs with the answer and the person who was asked. The caller closes the dialog.
    on_asked: Callback<(Standing, String)>,
    /// The risk was asked about in the meantime.
    on_already: Callback<()>,
) -> impl IntoView {
    let people = PageData::<Vec<Person>>::get("/api/decisions/people");
    let retry = people.retry();
    let loaded = people.state(|_| false);
    let unloaded = Memo::new(move |_| loaded.get() == State::Failed);
    let mut letters = risk.chars();
    let first: String = letters
        .next()
        .into_iter()
        .flat_map(char::to_lowercase)
        .collect();
    let named = first + letters.as_str();
    let question = RwSignal::new(t_with("decisions.question-start", &[("title", &named)]));
    // The address of the chosen person. Until one is chosen it is the first.
    let chosen = RwSignal::new(None::<String>);
    let sending = RwSignal::new(false);
    let failure = RwSignal::new(None::<Failure>);

    let list = move || people.with(Clone::clone).unwrap_or_default();
    let person = move || {
        let people = list();
        let chosen = chosen.get();
        people
            .iter()
            .find(|person| chosen.as_ref() == Some(&person.email))
            .or_else(|| people.first())
            .cloned()
    };
    let options = Signal::derive(move || {
        list()
            .into_iter()
            .map(|person| person.email)
            .collect::<Vec<_>>()
    });

    let send = move || {
        let Some(person) = untrack(person) else {
            return;
        };
        let draft = Question {
            question: question.get_untracked().trim().to_string(),
            to: person.id,
        };
        failure.set(None);
        if draft.question.is_empty() {
            failure.set(Some(Failure::QuestionRequired));
            return;
        }
        sending.set(true);
        let address = address.clone();
        spawn_local(async move {
            let request = Request::post(&address).json(&draft);
            let answer = ask::<Standing>(request).await;
            // The dialog may be gone by the time the answer is here; the risk then still shows
            // what was sent.
            match answer {
                Ok(standing) => {
                    let _ = on_asked.try_run((standing, person.email));
                }
                Err(Failure::AlreadyAsked) => {
                    let _ = on_already.try_run(());
                }
                Err(why) => {
                    let _ = sending.try_set(false);
                    let _ = failure.try_set(Some(why));
                    if why == Failure::PersonUnknown {
                        let _ = retry.run.try_run(());
                    }
                }
            }
        });
    };
    let question_message = Signal::derive(move || match failure.get() {
        Some(Failure::QuestionRequired) => Some(t("decisions.error.question-required")),
        Some(Failure::QuestionTooLong) => Some(t("decisions.error.question-too-long")),
        _ => None,
    });
    let error = Signal::derive(move || {
        if unloaded.get() {
            return Some(t("decisions.error.people"));
        }
        match failure.get() {
            None | Some(Failure::QuestionRequired | Failure::QuestionTooLong) => None,
            Some(Failure::PersonUnknown) => Some(t("decisions.error.person-unknown")),
            Some(Failure::NotAllowed) => Some(t("decisions.error.ask-not-allowed")),
            Some(_) => Some(t("decisions.error.not-saved")),
        }
    });
    // Nothing is sent until the people are here, and when they could not be had the button asks
    // for them again.
    let busy = Signal::derive(move || {
        sending.get()
            || match loaded.get() {
                State::Loading => true,
                State::Failed => retry.busy.get(),
                State::Empty | State::Ready => false,
            }
    });
    let confirm_label = TextProp::from(move || {
        t(if unloaded.get() {
            "state.retry"
        } else {
            "decisions.send"
        })
    });
    let send = StoredValue::new(send);
    let confirm = move |()| {
        if unloaded.get_untracked() {
            retry.run.run(());
        } else {
            send.with_value(|send| send());
        }
    };

    view! {
        <Dialog
            open=true
            title=t("decisions.ask")
            text=t("decisions.ask.text")
            confirm_label=confirm_label
            cancel_label=t("decisions.cancel")
            on_confirm=confirm
            on_cancel=on_close
            loading=busy
            error=error
            children=ChildrenFn::to_children(move || {
                view! {
                    <TextArea
                        label=t("decisions.question")
                        value=question
                        on_input=move |text: String| {
                            failure.set(None);
                            question.set(text);
                        }
                        message=question_message
                    />
                    <Select
                        label=t("decisions.whom")
                        options=options
                        value=Signal::derive(move || person().map(|person| person.email))
                        on_change=move |email: String| chosen.set(Some(email))
                    />
                }
            })
        />
    }
}

/// `text`, with its end left off when it is longer than `length` characters.
fn cut(text: &str, length: usize) -> String {
    if text.chars().count() <= length {
        return text.to_string();
    }
    text.chars().take(length - 1).chain(['…']).collect()
}
