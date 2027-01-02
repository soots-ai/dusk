//! The two steps that start a procedure: the questions of the pack, then the review. What the
//! person fills in is saved on the server as they go.

use std::collections::BTreeMap;

use gloo_net::http::Request;
use leptos::{prelude::*, task::spawn_local};
use leptos_router::hooks::{use_navigate, use_params_map};
use serde::{Deserialize, Serialize};

use super::{
    super::packs::{described, number},
    fetch, send, Trouble, API, SAID, STEPS,
};
use crate::{
    capability::{Capabilities, Capability},
    components::{
        badge::{Badge, BadgeKind},
        banner::MessageKind,
        button::{Button, ButtonKind},
        card::Card,
        empty_state::EmptyState,
        select::Select,
        text_field::TextField,
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    page_states::{load, PageStates, State},
    Page,
};

/// The texts of the pack, by the code of their language.
type Words = BTreeMap<String, String>;

#[derive(Clone, Deserialize)]
struct Question {
    id: String,
    text: Words,
    help: Words,
    /// A short name for the review.
    label: Words,
    options: Vec<Choice>,
}

impl Question {
    /// The answers to choose from, each with its text.
    fn choices(&self) -> Vec<(String, String)> {
        let options = self.options.iter();
        options
            .map(|option| (option.id.clone(), described(&option.text)))
            .collect()
    }
}

#[derive(Clone, Deserialize)]
struct Choice {
    id: String,
    text: Words,
}

#[derive(Clone, Deserialize)]
struct Person {
    id: String,
    email: String,
}

#[derive(Clone, Deserialize)]
struct Draft {
    step: u8,
    answers: BTreeMap<String, String>,
    name: String,
    sponsor: Option<String>,
}

/// What the server says about the start.
#[derive(Clone, Deserialize)]
struct Asked {
    questions: Vec<Question>,
    phases: usize,
    work_packages: usize,
    organization: Option<String>,
    me: String,
    /// Who can be the sponsor.
    people: Vec<Person>,
    draft: Option<Draft>,
}

impl Asked {
    /// The sponsors to choose from, by their id, with the person who asks first.
    fn sponsors(&self) -> Vec<(Option<String>, String)> {
        let mine = |person: &&Person| person.email == self.me;
        let nobody = (None, t("procedures.sponsor.none"));
        let me = self.people.iter().find(mine).map(|person| {
            let label = t_with("procedures.sponsor.me", &[("name", &person.email)]);
            (Some(person.id.clone()), label)
        });
        let others = self.people.iter().filter(|person| !mine(person));
        std::iter::once(nobody)
            .chain(me)
            .chain(others.map(|person| (Some(person.id.clone()), person.email.clone())))
            .collect()
    }
}

/// What is sent to save.
#[derive(Serialize)]
struct Saving {
    step: u8,
    answers: BTreeMap<String, String>,
    name: String,
    sponsor: Option<String>,
}

/// What is sent to create.
#[derive(Serialize)]
struct Creating {
    pack: String,
    answers: BTreeMap<String, String>,
    name: String,
    sponsor: Option<String>,
}

#[derive(Deserialize)]
struct Made {
    id: String,
}

/// What follows once what is on screen has been saved.
#[derive(Clone, Copy, PartialEq)]
enum Then {
    Stay,
    Leave,
    Create,
}

/// What is on screen.
#[derive(Clone, Copy)]
struct Form {
    pack: StoredValue<String>,
    asked: RwSignal<Option<Result<Asked, Trouble>>>,
    answers: RwSignal<BTreeMap<String, String>>,
    step: RwSignal<u8>,
    name: RwSignal<String>,
    sponsor: RwSignal<Option<String>>,
    /// The key of what is wrong with the name.
    name_wrong: RwSignal<Option<&'static str>>,
    /// What just went wrong.
    said: RwSignal<Option<(MessageKind, String)>>,
    /// A save is under way.
    saving: StoredValue<bool>,
    /// Something changed after the save that is under way was sent.
    unsaved: StoredValue<bool>,
    then: StoredValue<Then>,
    /// The person leaves or creates.
    busy: RwSignal<bool>,
    go: Callback<String>,
}

impl Form {
    fn new(pack: String, go: Callback<String>) -> Self {
        Self {
            pack: StoredValue::new(pack),
            asked: RwSignal::new(None),
            answers: RwSignal::new(BTreeMap::new()),
            step: RwSignal::new(1),
            name: RwSignal::new(String::new()),
            sponsor: RwSignal::new(None),
            name_wrong: RwSignal::new(None),
            said: RwSignal::new(None),
            saving: StoredValue::new(false),
            unsaved: StoredValue::new(false),
            then: StoredValue::new(Then::Stay),
            busy: RwSignal::new(false),
            go,
        }
    }

    /// Puts back what the person saved.
    fn restore(self, asked: &Asked) {
        let draft = asked.draft.clone();
        let default = t("procedures.start.default-name");
        let Some(draft) = draft else {
            let _ = self.name.try_set(default);
            return;
        };
        let complete = asked
            .questions
            .iter()
            .all(|question| draft.answers.contains_key(&question.id));
        let sponsor = draft
            .sponsor
            .filter(|id| asked.people.iter().any(|person| person.id == *id));
        let _ = self.answers.try_set(draft.answers);
        let _ = self.step.try_set(if complete { draft.step } else { 1 });
        let _ = self.name.try_set(match draft.name.is_empty() {
            true => default,
            false => draft.name,
        });
        let _ = self.sponsor.try_set(sponsor);
    }

    fn questions(self) -> Vec<Question> {
        self.asked.with_untracked(|asked| match asked {
            Some(Ok(asked)) => asked.questions.clone(),
            _ => Vec::new(),
        })
    }

    /// How many questions have an answer.
    fn answered(self) -> usize {
        let questions = self.questions();
        self.answers.with(|answers| {
            questions
                .iter()
                .filter(|question| answers.contains_key(&question.id))
                .count()
        })
    }

    fn answer(self, question: &str, answer: String) {
        if self.busy.get_untracked() {
            return;
        }
        let question = question.to_string();
        self.answers.update(|answers| {
            answers.insert(question, answer);
        });
        self.said.set(None);
        self.save();
    }

    /// Saves a change the person made to the review. Once they create, nothing more is saved.
    fn edited(self) {
        self.said.set(None);
        if !self.busy.get_untracked() {
            self.save();
        }
    }

    /// Saves what is on screen. One save runs at a time, and the next one takes all that changed
    /// in between.
    fn save(self) {
        if self.saving.get_value() {
            self.unsaved.set_value(true);
            return;
        }
        self.saving.set_value(true);
        spawn_local(async move {
            let address = format!("/api/procedures/start/{}", self.pack.get_value());
            loop {
                // The page may be gone by now.
                let (Some(step), Some(answers), Some(name), Some(sponsor)) = (
                    self.step.try_get_untracked(),
                    self.answers.try_get_untracked(),
                    self.name.try_get_untracked(),
                    self.sponsor.try_get_untracked(),
                ) else {
                    return;
                };
                self.unsaved.set_value(false);
                let saving = Saving {
                    step,
                    answers,
                    name,
                    sponsor,
                };
                let sent = send(Request::put(&address).json(&saving)).await;
                if self.busy.try_get_untracked().is_none() {
                    return;
                }
                if let Err(trouble) = sent {
                    self.saving.set_value(false);
                    self.failed(trouble, "procedures.start.error.not-saved");
                    return;
                }
                if !self.unsaved.get_value() {
                    break;
                }
            }
            self.saving.set_value(false);
            match self.then.get_value() {
                Then::Stay => {}
                Then::Leave => {
                    SAID.set(Some("procedures.saved"));
                    self.go.run("/".to_string());
                }
                Then::Create => self.send_creation(),
            }
        });
    }

    /// Says what went wrong, and leaves the person where they are.
    fn failed(self, trouble: Trouble, otherwise: &'static str) {
        self.then.set_value(Then::Stay);
        self.busy.set(false);
        let key = match trouble {
            Trouble::AlreadyActive => "procedures.start.error.active",
            Trouble::NotAllowed => "procedures.start.error.not-allowed",
            Trouble::NameTooLong => {
                self.name_wrong
                    .set(Some("procedures.start.error.name-too-long"));
                "procedures.start.error.name-too-long"
            }
            Trouble::NotFound | Trouble::Failed => otherwise,
        };
        self.said.set(Some((MessageKind::Error, t(key))));
    }

    fn next(self) {
        let questions = self.questions().len();
        if self.answered() < questions {
            let count = questions.to_string();
            let text = t_with("procedures.start.answer-all", &[("count", &count)]);
            self.said.set(Some((MessageKind::Info, text)));
            return;
        }
        self.said.set(None);
        self.step.set(2);
        self.save();
    }

    fn back(self) {
        self.said.set(None);
        self.step.set(1);
        self.save();
    }

    fn leave(self) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.said.set(None);
        self.then.set_value(Then::Leave);
        self.save();
    }

    fn create(self) {
        if self.busy.get_untracked() {
            return;
        }
        self.said.set(None);
        if self.name.with_untracked(|name| name.trim().is_empty()) {
            self.name_wrong
                .set(Some("procedures.start.error.name-required"));
            return;
        }
        self.busy.set(true);
        // A save that is under way goes first, so that it cannot arrive after.
        if self.saving.get_value() {
            self.then.set_value(Then::Create);
        } else {
            self.send_creation();
        }
    }

    fn send_creation(self) {
        let creating = Creating {
            pack: self.pack.get_value(),
            answers: self.answers.get_untracked(),
            name: self.name.get_untracked(),
            sponsor: self.sponsor.get_untracked(),
        };
        spawn_local(async move {
            let sent = send(Request::post(API).json(&creating)).await;
            if self.busy.try_get_untracked().is_none() {
                return;
            }
            match sent {
                Ok(response) => {
                    SAID.set(Some("procedures.created"));
                    let made = response.json::<Made>().await.ok();
                    let address = match made {
                        Some(made) => format!("/procedures/{}", made.id),
                        None => "/procedures".to_string(),
                    };
                    self.go.run(address);
                }
                Err(trouble) => self.failed(trouble, "procedures.start.error.not-created"),
            }
        });
    }
}

#[component]
pub fn Start() -> impl IntoView {
    let params = use_params_map();
    let pack = Memo::new(move |_| params.with(|params| params.get("name").unwrap_or_default()));
    let navigate = use_navigate();
    let go = Callback::new(move |address: String| navigate(&address, Default::default()));
    // A form of its own for each pack that the address names.
    move || {
        let pack = pack.get();
        view! { <Steps pack=pack go=go/> }
    }
}

#[component]
fn Steps(pack: String, go: Callback<String>) -> impl IntoView {
    let person: Capabilities = expect_context();
    let form = Form::new(pack, go);
    let retry = load(
        move || async move {
            // Who may not start a procedure asks for nothing.
            if person.allows(Some(Capability::EditRecords)) == Some(false) {
                return Err(Trouble::NotAllowed);
            }
            let address = format!("/api/procedures/start/{}", form.pack.get_value());
            let asked = fetch::<Asked>(address).await;
            if let Ok(asked) = &asked {
                form.restore(asked);
            }
            asked
        },
        form.asked,
    );
    let state = Signal::derive(move || {
        form.asked.with(|asked| match asked {
            None => State::Loading,
            Some(Ok(_)) => State::Ready,
            Some(Err(Trouble::Failed)) => State::Failed,
            Some(Err(_)) => State::Empty,
        })
    });
    let ready = Memo::new(move |_| state.get() == State::Ready);

    view! {
        {move || {
            if ready.get() {
                // Drawn again for each step, with the heading taking the focus.
                let step = form.step.get();
                untrack(|| steps(form, step)).into_any()
            } else {
                view! {
                    <Page title=t("procedures.start.title")/>
                    <PageStates
                        state=state
                        on_retry=retry.run
                        retrying=retry.busy
                        empty=move || refused(form)
                    />
                }
                    .into_any()
            }
        }}
        <ToastStack>
            {move || {
                form.said
                    .get()
                    .map(|(kind, text)| {
                        view! {
                            <Toast
                                text=text
                                kind=kind
                                close_label=t("procedures.close")
                                on_close=move |()| form.said.set(None)
                            />
                        }
                    })
            }}
        </ToastStack>
    }
}

/// Why no procedure can be started here.
fn refused(form: Form) -> impl IntoView {
    let (icon, title, text) = match form.asked.get_untracked() {
        Some(Err(Trouble::AlreadyActive)) => (
            Icon::ListChecks,
            "procedures.refused.active.title",
            "procedures.refused.active.text",
        ),
        Some(Err(Trouble::NotAllowed)) => (
            Icon::Shield,
            "procedures.refused.not-allowed.title",
            "no-baseline.ask",
        ),
        _ => (
            Icon::Package,
            "procedures.refused.unknown.title",
            "procedures.refused.unknown.text",
        ),
    };
    view! { <EmptyState icon=icon title=t(title) text=t(text)/> }
}

/// The page of one step.
fn steps(form: Form, step: u8) -> impl IntoView {
    let description = t_with(
        "procedures.start.step",
        &[("value", &step.to_string()), ("total", &STEPS.to_string())],
    );
    let leave = move || {
        view! {
            <Button
                label=t("procedures.start.leave")
                icon=Icon::X
                kind=ButtonKind::Quiet
                on_press=move |()| form.leave()
            />
        }
    };
    let body = match step {
        1 => questions(form).into_any(),
        _ => review(form).into_any(),
    };
    let back = (step > 1).then(|| {
        view! {
            <Button
                label=t("procedures.start.back")
                icon=Icon::ArrowLeft
                kind=ButtonKind::Outlined
                on_press=move |()| form.back()
                disabled=form.busy
            />
        }
    });
    let forward = if step < STEPS {
        view! {
            <Button label=t("procedures.start.next") icon=Icon::ArrowRight on_press=move |()| form.next()/>
        }
        .into_any()
    } else {
        view! {
            <Button
                label=t("procedures.start.create")
                icon=Icon::Check
                loading=form.busy
                on_press=move |()| form.create()
            />
        }
        .into_any()
    };
    view! {
        <Page title=t("procedures.start.title") description=description actions=leave/>
        <div class="start">
            {dots(step)}
            {body}
            <div class="start-foot">
                <div>{back}</div>
                <div>{forward}</div>
            </div>
        </div>
    }
}

fn dots(step: u8) -> impl IntoView {
    let dot = move |number: u8, title: &str| {
        let (mark, kind) = match number.cmp(&step) {
            std::cmp::Ordering::Less => ("✓".to_string(), BadgeKind::Good),
            std::cmp::Ordering::Equal => (number.to_string(), BadgeKind::Accent),
            std::cmp::Ordering::Greater => (number.to_string(), BadgeKind::Outlined),
        };
        let text = t_with("procedures.dot", &[("status", &mark), ("title", &t(title))]);
        view! { <Badge text=text kind=kind/> }
    };
    view! {
        <div class="setup-dots">
            {dot(1, "procedures.dot.answers")} {dot(2, "procedures.dot.review")}
        </div>
    }
}

/// The questions of the pack.
fn questions(form: Form) -> impl IntoView {
    let progress = move || {
        view! {
            <span class="start-progress">
                {move || {
                    t_with(
                        "procedures.start.answered",
                        &[
                            ("count", &form.answered().to_string()),
                            ("total", &form.questions().len().to_string()),
                        ],
                    )
                }}
            </span>
        }
    };
    view! {
        <Card
            title=t("procedures.start.questions.title")
            description=Some(t("procedures.start.questions.description"))
            action=progress
        >
            {move || {
                form.questions()
                    .into_iter()
                    .enumerate()
                    .map(|(at, question)| one(form, at + 1, question))
                    .collect_view()
            }}
        </Card>
    }
}

/// One question with its answers.
fn one(form: Form, number: usize, question: Question) -> impl IntoView {
    let text = described(&question.text);
    let help = described(&question.help);
    let id = StoredValue::new(question.id.clone());
    let chosen = Memo::new(move |_| {
        form.answers
            .with(|answers| id.with_value(|id| answers.get(id).cloned()))
    });
    let done = move || chosen.with(Option::is_some);
    let choices = question
        .choices()
        .into_iter()
        .map(|(value, label)| {
            let value = StoredValue::new(value);
            let checked =
                Memo::new(move |_| value.with_value(|value| chosen.get().as_ref() == Some(value)));
            view! {
                <Button
                    label=label
                    kind=Signal::derive(move || match checked.get() {
                        true => ButtonKind::Filled,
                        false => ButtonKind::Outlined,
                    })
                    attr:role="radio"
                    attr:aria-checked=move || checked.get().to_string()
                    on_press=move |()| form.answer(&id.get_value(), value.get_value())
                />
            }
        })
        .collect_view();
    view! {
        <div class="question" data-done=move || done().then_some("")>
            <span class="question-mark" aria-hidden="true">
                {move || {
                    if done() {
                        Icon::Check.draw("question-tick").into_any()
                    } else {
                        number.to_string().into_any()
                    }
                }}
            </span>
            <div class="question-body">
                <p class="question-text">{text.clone()}</p>
                <p class="question-help">{help}</p>
                <div class="choice-list" role="radiogroup" aria-label=text.clone()>
                    {choices}
                </div>
            </div>
        </div>
    }
}

/// The second step: the name, the sponsor and the answers, before anything is created.
fn review(form: Form) -> impl IntoView {
    view! {
        <Card
            title=t("procedures.review.title")
            description=Some(t("procedures.review.description"))
        >
            {reviewed(form)}
        </Card>
    }
}

/// What the review holds.
fn reviewed(form: Form) -> impl IntoView {
    let Some(Ok(asked)) = form.asked.get_untracked() else {
        return ().into_any();
    };
    let asked = StoredValue::new(asked);
    let sponsors = move || asked.with_value(Asked::sponsors);
    let options = Signal::derive(move || {
        sponsors()
            .into_iter()
            .map(|(_, label)| label)
            .collect::<Vec<_>>()
    });
    let sponsor = Signal::derive(move || {
        let chosen = form.sponsor.get();
        let mut sponsors = sponsors().into_iter();
        sponsors
            .find(|(id, _)| *id == chosen)
            .map(|(_, label)| label)
    });
    let choose = move |label: String| {
        let mut sponsors = sponsors().into_iter();
        if let Some((id, _)) = sponsors.find(|(_, other)| *other == label) {
            form.sponsor.set(id);
            form.edited();
        }
    };
    let row = |name: String, value: String| {
        view! {
            <div>
                <dt>{name}</dt>
                <dd>{value}</dd>
            </div>
        }
    };
    let organization = asked
        .with_value(|asked| asked.organization.clone())
        .map(|name| row(t("procedures.review.organization"), name));
    let answers = asked.with_value(|asked| {
        let answers = form.answers.get_untracked();
        asked
            .questions
            .iter()
            .map(|question| {
                let answer = answers.get(&question.id).cloned().unwrap_or_default();
                let mut choices = question.choices().into_iter();
                let words = choices
                    .find(|(value, _)| *value == answer)
                    .map_or(answer, |(_, words)| words);
                let mut label = described(&question.label);
                if label.is_empty() {
                    label = described(&question.text);
                }
                row(label, words)
            })
            .collect_view()
    });
    let (packages, phases) =
        asked.with_value(|asked| (number(asked.work_packages), number(asked.phases)));
    let what = t_with(
        "procedures.review.what",
        &[("count", &packages), ("total", &phases)],
    );

    view! {
        <TextField
            label=t("procedures.review.name")
            value=form.name
            placeholder=t("procedures.review.name.placeholder")
            message=Signal::derive(move || form.name_wrong.get().map(t))
            on_input=move |name| {
                form.name_wrong.set(None);
                form.name.set(name);
                form.edited();
            }
        />
        <p class="start-hint">{t("procedures.review.name.hint")}</p>
        <Select
            label=t("procedures.review.sponsor")
            options=options
            value=sponsor
            on_change=choose
        />
        <p class="start-hint">{t("procedures.review.sponsor.hint")}</p>
        <dl class="start-review">
            {organization}
            <div>
                <dt>{t("procedures.review.sponsor-row")}</dt>
                <dd>{move || sponsor.get()}</dd>
            </div>
            {answers}
        </dl>
        <p class="start-note">
            {t("procedures.review.will-create")} " " <b>{what}</b>
            {t("procedures.review.with-you")}
        </p>
    }
    .into_any()
}
