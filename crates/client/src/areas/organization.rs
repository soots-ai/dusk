//! The organization: the page at `/setup`, where an administrator sets up its name and email
//! domains and can pause, and what the overview says about that. The server decides and stores:
//! this asks and shows. See `docs/organization.md`.

use std::{cell::Cell, future::Future, pin::pin};

use futures::future::{select, Either};
use gloo_net::http::{Request, RequestBuilder, Response};
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use leptos_router::{hooks::use_navigate, path};
use serde::{Deserialize, Serialize};

use super::{route, Area};
use crate::{
    capability::{Capabilities, Capability},
    components::{
        badge::{Badge, BadgeKind},
        banner::MessageKind,
        button::{Button, ButtonKind},
        card::Card,
        empty_state::EmptyState,
        person::Person,
        text_field::TextField,
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    page_states::{self, PageStates, Retry, State},
    sign_in::{self, Unreachable},
    Page,
};

const PATH: &str = "/setup";
const API: &str = "/api/organization";
const SETUP_API: &str = "/api/organization/setup";
/// How long a toast that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 5_000;

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/organization/en.json"),
        include_str!("../../locales/organization/nl.json"),
    ],
    pages: || vec![route(path!("/setup"), || view! { <SetupPage/> })],
    ..Area::EMPTY
};

thread_local! {
    /// The key of what the overview is to say, after the setup page sent the person there.
    static SAID: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// How far the setup is, as the server says it.
#[derive(Deserialize)]
struct Setup {
    complete: bool,
    name: String,
    domains: Vec<String>,
    step: u8,
    email: String,
}

/// What is sent to pause or finish.
#[derive(Serialize)]
struct Typed {
    name: String,
    domains: String,
    step: Option<u8>,
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

/// Why the server did not do what was asked. A key says what is wrong with a field.
#[derive(Clone, Copy)]
enum Trouble {
    Name(&'static str),
    Domains(&'static str),
    NotAllowed,
    Failed,
}

/// Sends `request`. A person whose session has ended leaves the workspace.
async fn send(request: Result<Request, gloo_net::Error>) -> Result<Response, Trouble> {
    let request = request.map_err(|_| Trouble::Failed)?;
    let answer = pin!(async {
        let response = request.send().await.map_err(|_| Trouble::Failed)?;
        if response.ok() {
            return Ok(response);
        }
        let refusal = response.json::<Refusal>().await;
        let reason = refusal.map(|refusal| refusal.reason).unwrap_or_default();
        if let Some(address) = sign_in::destination(response.status(), &reason) {
            // Fails only for an address that is none, which these are not.
            let _ = window().location().replace(address);
        }
        Err(match reason.as_str() {
            "name_required" => Trouble::Name("organization.error.name-required"),
            "name_too_long" => Trouble::Name("organization.error.name-too-long"),
            "domains_invalid" => Trouble::Domains("organization.error.domains-invalid"),
            "not_allowed" => Trouble::NotAllowed,
            _ => Trouble::Failed,
        })
    });
    match select(answer, TimeoutFuture::new(sign_in::LIMIT_MS)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Err(Trouble::Failed),
    }
}

async fn fetch() -> Result<Setup, Trouble> {
    let response = send(Request::get(API).build()).await?;
    response.json().await.map_err(|_| Trouble::Failed)
}

/// Whether the person may set up the organization. `None`: the server has not said. What it
/// said stays while it cannot be reached.
fn may_set_up() -> Memo<Option<bool>> {
    let person: Capabilities = expect_context();
    Memo::new(move |before: Option<&Option<bool>>| {
        let allowed = person.allows(Some(Capability::ManageSecurity));
        allowed.or(before.copied().flatten())
    })
}

/// What the overview has to say about the setup.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum OverviewSetup {
    /// Nothing: it is done, it is not this person's to do, or the server has not answered yet.
    #[default]
    Nothing,
    /// It is this person's to do, and the server has not answered yet.
    Asking,
    Due,
    /// The server did not say.
    Unknown,
}

/// Only who may set up asks the server, and can ask again with the returned [`Retry`].
pub fn overview_setup() -> (Signal<OverviewSetup>, Retry) {
    let allowed = may_set_up();
    let setup = RwSignal::new(None::<OverviewSetup>);
    let busy = RwSignal::new(false);
    let run = Callback::new(move |()| {
        busy.set(true);
        spawn_local(async move {
            let answer = match fetch().await {
                Ok(found) if !found.complete => OverviewSetup::Due,
                Ok(_) | Err(Trouble::NotAllowed) => OverviewSetup::Nothing,
                Err(_) => OverviewSetup::Unknown,
            };
            // The page may be gone by now.
            let _ = busy.try_set(false);
            let _ = setup.try_set(Some(answer));
        });
    });
    Effect::new(move |_| {
        if allowed.get() == Some(true) {
            setup.set(None);
            run.run(());
        }
    });
    let shown = Signal::derive(move || {
        setup.get().unwrap_or(match allowed.get() {
            Some(true) => OverviewSetup::Asking,
            _ => OverviewSetup::Nothing,
        })
    });
    (shown, Retry { run, busy })
}

/// The item of the overview's list while the setup is due. `open` is given the setup page's path.
pub fn setup_item(open: Callback<&'static str>) -> impl IntoView {
    view! {
        <li>
            <div class="attention-text">
                {t("organization.due.title")}
                <span class="task-note">{t("organization.due.description")}</span>
            </div>
            <Button
                label=t("organization.due.open")
                icon=Icon::ArrowRight
                kind=ButtonKind::Outlined
                small=true
                on_press=move |()| open.run(PATH)
            />
        </li>
    }
}

/// What the overview says once after the setup page sent the person there.
pub fn confirmation() -> impl IntoView {
    let said = RwSignal::new(SAID.take());
    if said.get_untracked().is_some() {
        spawn_local(async move {
            TimeoutFuture::new(CONFIRMED_MS).await;
            let _ = said.try_set(None);
        });
    }
    move || {
        said.get().map(|key| {
            view! {
                <ToastStack>
                    <Toast
                        text=t(key)
                        close_label=t("organization.close")
                        on_close=move |()| said.set(None)
                    />
                </ToastStack>
            }
        })
    }
}

fn heading() -> impl IntoView {
    view! { <Page title=t("organization.title")/> }
}

#[component]
fn SetupPage() -> impl IntoView {
    let allowed = may_set_up();
    // Set when the server refuses what this page asks, whatever the client thought.
    let refused = RwSignal::new(false);
    move || match allowed.get() {
        _ if refused.get() => only_administrators().into_any(),
        Some(false) => only_administrators().into_any(),
        Some(true) => view! { <Steps refused=refused/> }.into_any(),
        // No heading yet: which one it is depends on what the server says.
        None => view! {
            <Unreachable/>
            <PageStates/>
        }
        .into_any(),
    }
}

fn only_administrators() -> impl IntoView {
    view! {
        {heading()}
        <EmptyState
            icon=Icon::Shield
            title=t("organization.only-administrators")
            text=t("organization.ask-administrator")
        />
    }
}

/// What the person has typed, and where they are.
#[derive(Clone, Copy)]
struct Form {
    name: RwSignal<String>,
    domains: RwSignal<String>,
    step: RwSignal<u8>,
    /// Whether the name is a field.
    editing: RwSignal<bool>,
    email: StoredValue<String>,
    name_wrong: RwSignal<Option<&'static str>>,
    domains_wrong: RwSignal<Option<&'static str>>,
    failed: RwSignal<bool>,
    /// A request is under way.
    busy: RwSignal<bool>,
    refused: RwSignal<bool>,
}

impl Form {
    fn new(refused: RwSignal<bool>) -> Self {
        Self {
            name: RwSignal::new(String::new()),
            domains: RwSignal::new(String::new()),
            step: RwSignal::new(1),
            editing: RwSignal::new(false),
            email: StoredValue::new(String::new()),
            name_wrong: RwSignal::new(None),
            domains_wrong: RwSignal::new(None),
            failed: RwSignal::new(false),
            busy: RwSignal::new(false),
            refused,
        }
    }

    /// Takes what the server says.
    fn show(self, setup: Setup) {
        self.editing.set(setup.name.is_empty());
        self.name.set(setup.name);
        self.domains.set(setup.domains.join(", "));
        self.email.set_value(setup.email);
        self.step.set(setup.step);
    }

    /// Sends what is typed with `method`, and gives the answer to `done` when the server did it.
    fn send<Done, Doing>(
        self,
        method: fn(&str) -> RequestBuilder,
        address: &'static str,
        step: Option<u8>,
        done: Done,
    ) where
        Done: FnOnce(Response) -> Doing + 'static,
        Doing: Future<Output = Result<(), Trouble>>,
    {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.name_wrong.set(None);
        self.domains_wrong.set(None);
        self.failed.set(false);
        let request = method(address).json(&Typed {
            name: self.name.get_untracked(),
            domains: self.domains.get_untracked(),
            step,
        });
        spawn_local(async move {
            let answer = send(request).await;
            // The page may be gone by now.
            if self.busy.try_get_untracked().is_none() {
                return;
            }
            let answer = match answer {
                Ok(response) => done(response).await,
                Err(trouble) => Err(trouble),
            };
            if self.busy.try_set(false).is_some() {
                return;
            }
            match answer {
                Ok(()) => {}
                Err(Trouble::Name(key)) => {
                    self.editing.set(true);
                    self.step.set(1);
                    self.name_wrong.set(Some(key));
                }
                Err(Trouble::Domains(key)) => {
                    self.step.set(1);
                    self.domains_wrong.set(Some(key));
                }
                Err(Trouble::NotAllowed) => self.refused.set(true),
                Err(Trouble::Failed) => self.failed.set(true),
            }
        });
    }

    /// Goes to the second step, which keeps what is typed.
    fn next(self) {
        self.send(
            Request::put,
            SETUP_API,
            Some(2),
            move |response| async move {
                let setup: Setup = response.json().await.map_err(|_| Trouble::Failed)?;
                // A change of a finished setup is given as step 1.
                self.show(Setup { step: 2, ..setup });
                Ok(())
            },
        );
    }
}

/// The two steps, once the server has said how far the setup is.
#[component]
fn Steps(refused: RwSignal<bool>) -> impl IntoView {
    let form = Form::new(refused);
    // `Err`: the server did not say.
    let loaded = RwSignal::new(None::<Result<(), ()>>);
    let retry = page_states::load(
        move || async move {
            match fetch().await {
                // Unless the page is gone by now.
                Ok(setup) if loaded.try_get_untracked().is_some() => {
                    form.show(setup);
                    Ok(())
                }
                Err(Trouble::NotAllowed) => {
                    let _ = refused.try_set(true);
                    Ok(())
                }
                _ => Err(()),
            }
        },
        loaded,
    );
    let navigate = use_navigate();
    let leave = StoredValue::new_local(move |said: &'static str| {
        SAID.set(Some(said));
        navigate("/", Default::default());
    });
    let step = Memo::new(move |_| form.step.get());

    // A memo: another failed try leaves the button, and the focus on it, where they are.
    let state = Memo::new(move |_| loaded.with(|loaded| State::of(loaded.as_ref(), |()| false)));

    move || match state.get() {
        State::Failed => view! {
            {heading()}
            <PageStates state=State::Failed on_retry=retry.run retrying=retry.busy/>
        }
        .into_any(),
        State::Loading => view! { <PageStates state=State::Loading/> }.into_any(),
        State::Empty | State::Ready => {
            let step = step.get();
            let description = t_with("organization.step", &[("count", &step.to_string())]);
            let save = move || {
                form.send(Request::put, SETUP_API, Some(step), move |_| async move {
                    leave.with_value(|leave| leave("organization.saved"));
                    Ok(())
                });
            };
            let finish = move || {
                form.send(Request::post, API, None, move |_| async move {
                    leave.with_value(|leave| leave("organization.set-up-done"));
                    Ok(())
                });
            };
            let actions = ViewFn::from(move || {
                view! {
                    <Button
                        label=t("organization.save-and-leave")
                        icon=Icon::X
                        kind=ButtonKind::Quiet
                        small=true
                        loading=form.busy
                        on_press=move |()| save()
                    />
                }
            });
            view! {
                <Page title=t("organization.title") description=description actions=actions/>
                <div class="setup">
                    {dots(step)}
                    {if step == 1 {
                        first_step(form).into_any()
                    } else {
                        second_step(form).into_any()
                    }}
                    <ToastStack>
                        <Toast
                            text=t("organization.error.not-saved")
                            kind=MessageKind::Error
                            close_label=t("organization.close")
                            on_close=move |()| form.failed.set(false)
                            hidden=Signal::derive(move || !form.failed.get())
                        />
                    </ToastStack>
                    <div class="setup-forward">
                        {if step == 1 {
                            view! {
                                <Button
                                    label=t("organization.next")
                                    icon=Icon::ArrowRight
                                    loading=form.busy
                                    on_press=move |()| form.next()
                                />
                            }
                                .into_any()
                        } else {
                            view! {
                                <Button
                                    label=t("organization.finish")
                                    icon=Icon::Check
                                    loading=form.busy
                                    on_press=move |()| finish()
                                />
                            }
                                .into_any()
                        }}
                    </div>
                </div>
            }
            .into_any()
        }
    }
}

/// The steps by name, with the one on screen marked.
fn dots(step: u8) -> impl IntoView {
    let dot = move |number: u8, title: &str| {
        let (mark, kind) = match number.cmp(&step) {
            std::cmp::Ordering::Less => ("✓".to_string(), BadgeKind::Good),
            std::cmp::Ordering::Equal => (number.to_string(), BadgeKind::Neutral),
            std::cmp::Ordering::Greater => (number.to_string(), BadgeKind::Outlined),
        };
        let text = t_with(
            "organization.dot",
            &[("status", &mark), ("title", &t(title))],
        );
        view! { <Badge text=text kind=kind/> }
    };
    view! {
        <div class="setup-dots">
            {dot(1, "organization.your-organization")} {dot(2, "organization.your-team")}
        </div>
    }
}

/// The name and the email domains.
fn first_step(form: Form) -> impl IntoView {
    let name_wrong = Signal::derive(move || form.name_wrong.get().map(t));
    let domains_wrong = Signal::derive(move || form.domains_wrong.get().map(t));
    let name_label = move || {
        if form.editing.get() {
            t("organization.done")
        } else {
            t("organization.change-name")
        }
    };
    let toggle = move || {
        // Without a name there is nothing to show in place of the field.
        let named = !form.name.get_untracked().trim().is_empty();
        form.editing
            .update(|editing| *editing = !*editing || !named);
    };

    view! {
        <Card
            title=t("organization.name.title")
            description=Some(t("organization.name.description"))
        >
            <div class="setup-name">
                {move || {
                    if form.editing.get() {
                        view! {
                            <TextField
                                label=t("organization.name.title")
                                value=form.name
                                on_input=move |name| {
                                    form.name_wrong.set(None);
                                    form.name.set(name);
                                }
                                message=name_wrong
                            />
                        }
                            .into_any()
                    } else {
                        view! { <b class="setup-value">{move || form.name.get()}</b> }.into_any()
                    }
                }}
                <Button
                    label=name_label
                    icon=Icon::Pencil
                    kind=ButtonKind::Quiet
                    small=true
                    on_press=move |()| toggle()
                />
            </div>
        </Card>
        <Card
            title=t("organization.domains.title")
            description=Some(t("organization.domains.description"))
        >
            <TextField
                label=t("organization.domains.title")
                placeholder=t("organization.domains.example")
                value=form.domains
                on_input=move |domains| {
                    form.domains_wrong.set(None);
                    form.domains.set(domains);
                }
                message=domains_wrong
            />
        </Card>
    }
}

/// The team, which is so far the person who sets up.
fn second_step(form: Form) -> impl IntoView {
    let email = form.email.get_value();
    let initials: String = email.chars().take(1).flat_map(char::to_uppercase).collect();
    let you = t_with("organization.team.you", &[("name", &email)]);
    view! {
        <Card title=t("organization.name.title")>
            <b class="setup-value">{move || form.name.get()}</b>
        </Card>
        <Card
            title=t("organization.team.title")
            description=Some(t("organization.team.description"))
        >
            <div class="setup-person">
                <Person name=you.clone() initials=initials.clone()/>
                <span class="task-note">{t("organization.team.administrator")}</span>
            </div>
        </Card>
    }
}
