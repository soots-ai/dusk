//! Settings, Organization security: the three settings and the dialogs that confirm a change, and
//! the warning of the overview while MFA is off. A person with `manage_security` changes them;
//! anyone else who opens the section reads them. The server decides and stores: this asks and
//! shows. See `docs/sign-in.md`.

use std::pin::pin;

use futures::future::{select, Either};
use gloo_net::http::{Request, Response};
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use serde::{Deserialize, Serialize};

use super::Area;
use crate::{
    capability::{self, Capability},
    components::{
        badge::{Badge, BadgeKind},
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        card::Card,
        dialog::Dialog,
        loading::Loading,
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    page_states::Retry,
    recent_sign_in::SignInPrompt,
    sign_in,
};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/security_settings/en.json"),
        include_str!("../../locales/security_settings/nl.json"),
    ],
    ..Area::EMPTY
};

const API: &str = "/api/security-settings";
/// How long a change may take, in milliseconds: longer than the server takes in all, so that the
/// page does not say that a change did not work which is then made.
const CHANGE_LIMIT_MS: u32 = 120_000;
/// How long a toast that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 5_000;
/// The maximum session lengths to choose from, in hours.
const SESSION_HOURS: [u32; 4] = [8, 12, 24, 168];
const STRENGTHS: [Strength; 2] = [Strength::Standard, Strength::Strict];

#[derive(Clone, Copy, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Strength {
    Standard,
    Strict,
}

impl Strength {
    fn name(self) -> String {
        t(match self {
            Self::Standard => "security-settings.strength.standard",
            Self::Strict => "security-settings.strength.strict",
        })
    }
}

fn length_name(hours: u32) -> String {
    t(&format!("security-settings.session.{hours}"))
}

/// What the server says.
#[derive(Clone, Copy, Deserialize)]
struct Settings {
    mfa_required: bool,
    strength: Strength,
    session_hours: u32,
}

/// One setting and its new value, as the server takes it.
#[derive(Clone, Copy, Serialize)]
#[serde(untagged)]
enum Change {
    MfaRequired { mfa_required: bool },
    Strength { strength: Strength },
    SessionHours { session_hours: u32 },
}

impl Change {
    /// What to say once it is made.
    fn said(self) -> String {
        match self {
            Self::MfaRequired { mfa_required: true } => t("security-settings.mfa.turned-on"),
            Self::MfaRequired { mfa_required: false } => t("security-settings.mfa.turned-off"),
            Self::Strength { strength } => t_with(
                "security-settings.strength.saved",
                &[("value", &strength.name())],
            ),
            Self::SessionHours { session_hours } => t_with(
                "security-settings.session.saved",
                &[("value", &length_name(session_hours))],
            ),
        }
    }

    /// The title, the text and the button of the dialog that asks before a change that lowers the
    /// protection.
    fn question(self) -> [String; 3] {
        let (keys, value) = match self {
            Self::MfaRequired { .. } => (
                [
                    "security-settings.confirm.mfa.title",
                    "security-settings.confirm.mfa.text",
                    "security-settings.confirm.mfa.action",
                ],
                String::new(),
            ),
            Self::Strength { .. } => (
                [
                    "security-settings.confirm.strength.title",
                    "security-settings.confirm.strength.text",
                    "security-settings.confirm.strength.action",
                ],
                String::new(),
            ),
            Self::SessionHours { session_hours } => (
                [
                    "security-settings.confirm.session.title",
                    "security-settings.confirm.session.text",
                    "security-settings.confirm.session.action",
                ],
                length_name(session_hours),
            ),
        };
        keys.map(|key| t_with(key, &[("value", &value)]))
    }
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

/// Why the server did not do what was asked.
#[derive(Clone, Copy)]
enum Trouble {
    SignInAgain,
    Failed,
}

/// Sends `request` and waits `limit_ms` for the answer. A person whose session has ended leaves
/// the workspace.
async fn send(
    request: Result<Request, gloo_net::Error>,
    limit_ms: u32,
) -> Result<Response, Trouble> {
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
            "sign_in_not_recent" => Trouble::SignInAgain,
            _ => Trouble::Failed,
        })
    });
    match select(answer, TimeoutFuture::new(limit_ms)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Err(Trouble::Failed),
    }
}

async fn fetch() -> Option<Settings> {
    let request = Request::get(API).build();
    let response = send(request, sign_in::LIMIT_MS).await.ok()?;
    response.json().await.ok()
}

/// What the overview has to say about MFA.
#[derive(Clone, Copy, PartialEq)]
pub enum Warning {
    /// Nothing: MFA is required, or it is not this person's to change.
    Nothing,
    /// It is this person's to change, and the server has not answered yet.
    Asking,
    Off,
    /// The server did not say.
    Unknown,
}

/// Only who can change the setting asks the server, and can ask again with the returned
/// [`Retry`].
pub fn warning() -> (Signal<Warning>, Retry) {
    let allowed = capability::permitted(Some(Capability::ManageSecurity));
    let warning = RwSignal::new(None::<Warning>);
    let busy = RwSignal::new(false);
    let run = Callback::new(move |()| {
        busy.set(true);
        spawn_local(async move {
            let answer = match fetch().await {
                Some(settings) if !settings.mfa_required => Warning::Off,
                Some(_) => Warning::Nothing,
                None => Warning::Unknown,
            };
            // The page may be gone by now.
            let _ = busy.try_set(false);
            let _ = warning.try_set(Some(answer));
        });
    });
    Effect::new(move |_| {
        if allowed.get() {
            warning.set(None);
            run.run(());
        }
    });
    let shown = Signal::derive(move || {
        warning.get().unwrap_or(match allowed.get() {
            true => Warning::Asking,
            false => Warning::Nothing,
        })
    });
    (shown, Retry { run, busy })
}

/// The item of the overview's list while MFA is off. `open` is given the path of the settings that
/// hold the switch.
pub fn warning_item(open: Callback<&'static str>) -> impl IntoView {
    view! {
        <li>
            <div class="attention-text">
                {t("overview.mfa-off.title")}
                <span class="task-note">{t("overview.mfa-off.description")}</span>
            </div>
            <Button
                label=t("overview.attention.open")
                icon=Icon::ArrowRight
                kind=ButtonKind::Outlined
                small=true
                on_press=move |()| open.run("/settings/security")
            />
        </li>
    }
}

/// What is on screen.
#[derive(Clone, Copy)]
struct Page {
    /// `None`: on its way. `Some(None)`: the server did not say.
    shown: RwSignal<Option<Option<Settings>>>,
    /// The change that a dialog asks about.
    asking: RwSignal<Option<Change>>,
    /// The person is asked to sign in again.
    sign_in_again: RwSignal<bool>,
    /// The last change did not work.
    failed: RwSignal<bool>,
    /// A request is under way.
    busy: RwSignal<bool>,
    /// What just happened.
    said: RwSignal<Option<String>>,
    /// Counts what was said, so that an older timer leaves a newer text.
    saying: StoredValue<u32>,
}

impl Page {
    fn new() -> Self {
        Self {
            shown: RwSignal::new(None),
            asking: RwSignal::new(None),
            sign_in_again: RwSignal::new(false),
            failed: RwSignal::new(false),
            busy: RwSignal::new(false),
            said: RwSignal::new(None),
            saying: StoredValue::new(0),
        }
    }

    async fn load(self) {
        let answer = fetch().await;
        // The page may be gone by now.
        let _ = self.shown.try_set(Some(answer));
    }

    fn say(self, text: String) {
        self.saying.update_value(|saying| *saying += 1);
        let saying = self.saying.get_value();
        self.said.set(Some(text));
        spawn_local(async move {
            TimeoutFuture::new(CONFIRMED_MS).await;
            if self.saying.try_get_value() == Some(saying) {
                let _ = self.said.try_set(None);
            }
        });
    }

    /// Sends the change, then shows what the server has now.
    fn change(self, change: Change) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.failed.set(false);
        self.said.set(None);
        spawn_local(async move {
            let answer = send(Request::post(API).json(&change), CHANGE_LIMIT_MS).await;
            // Also after a failure: what the server has now is shown.
            self.load().await;
            // The page may be gone by now.
            if self.busy.try_set(false).is_some() {
                return;
            }
            match answer {
                Ok(_) => {
                    self.asking.set(None);
                    self.say(change.said());
                }
                Err(Trouble::SignInAgain) => {
                    self.asking.set(None);
                    self.sign_in_again.set(true);
                }
                Err(Trouble::Failed) => self.failed.set(true),
            }
        });
    }

    /// Asks before `change` is made.
    fn ask(self, change: Change) {
        self.failed.set(false);
        self.asking.set(Some(change));
    }

    fn cancel(self) {
        self.asking.set(None);
        self.failed.set(false);
    }
}

/// The few values of one setting: buttons to choose one for a person who may, else badges.
fn choices<T>(
    page: Page,
    label: String,
    values: &'static [T],
    chosen: T,
    may_change: bool,
    name: impl Fn(T) -> String + 'static,
    choose: impl Fn(T) + Copy + Send + Sync + 'static,
) -> impl IntoView
where
    T: Copy + PartialEq + Send + Sync + 'static,
{
    let one = move |value: T| {
        let marked = value == chosen;
        if !may_change {
            let kind = match marked {
                true => BadgeKind::Accent,
                false => BadgeKind::Outlined,
            };
            let current = marked.then_some("true");
            return view! { <Badge text=name(value) kind=kind attr:aria-current=current/> }
                .into_any();
        }
        let kind = match marked {
            true => ButtonKind::Filled,
            false => ButtonKind::Quiet,
        };
        view! {
            <Button
                label=name(value)
                attr:aria-pressed=marked.to_string()
                kind=kind
                small=true
                loading=page.busy
                on_press=move |()| {
                    if !marked {
                        choose(value);
                    }
                }
            />
        }
        .into_any()
    };
    view! {
        <div class="choices" role="group" aria-label=label>
            {values.iter().copied().map(one).collect_view()}
        </div>
    }
}

/// The three settings as rows.
fn rows(page: Page, settings: Settings, may_change: bool) -> impl IntoView {
    let on = settings.mfa_required;
    let mfa_description = t(match on {
        true => "security-settings.mfa.on-description",
        false => "security-settings.mfa.off-description",
    });
    let mfa_state = t(match on {
        true => "security-settings.mfa.on",
        false => "security-settings.mfa.off",
    });
    let strength = choices(
        page,
        t("security-settings.strength.title"),
        &STRENGTHS,
        settings.strength,
        may_change,
        Strength::name,
        move |strength| match strength {
            Strength::Standard => page.ask(Change::Strength { strength }),
            Strength::Strict => page.change(Change::Strength { strength }),
        },
    );
    let current = settings.session_hours;
    let length = choices(
        page,
        t("security-settings.session.title"),
        &SESSION_HOURS,
        current,
        may_change,
        length_name,
        // Only the longest one asks first.
        move |hours| match hours == SESSION_HOURS[3] && hours > current {
            true => page.ask(Change::SessionHours {
                session_hours: hours,
            }),
            false => page.change(Change::SessionHours {
                session_hours: hours,
            }),
        },
    );

    view! {
        <div class="setting">
            <div class="setting-text">
                <b>{t("security-settings.mfa.title")}</b>
                <span>{mfa_description}</span>
            </div>
            <div class="setting-value">
                <span class="switch-state" data-off=(!on).then_some("true")>
                    {mfa_state}
                </span>
                // Drawn as a switch: its name is not shown.
                <Button
                    label=t("security-settings.mfa.title")
                    icon_only=true
                    kind=ButtonKind::Quiet
                    attr:role="switch"
                    attr:aria-checked=on.to_string()
                    loading=page.busy
                    capability=Capability::ManageSecurity
                    on_press=move |()| {
                        match on {
                            true => page.ask(Change::MfaRequired {
                                mfa_required: false,
                            }),
                            false => page.change(Change::MfaRequired { mfa_required: true }),
                        }
                    }
                />
            </div>
        </div>
        <div class="setting">
            <div class="setting-text">
                <b>{t("security-settings.strength.title")}</b>
                <span>{t("security-settings.strength.description")}</span>
            </div>
            {strength}
        </div>
        <div class="setting">
            <div class="setting-text">
                <b>{t("security-settings.session.title")}</b>
                <span>{t("security-settings.session.description")}</span>
            </div>
            {length}
        </div>
    }
}

/// The card of the section.
#[component]
pub fn SecuritySettings() -> impl IntoView {
    let page = Page::new();
    spawn_local(page.load());
    let may_change = capability::permitted(Some(Capability::ManageSecurity));
    let description = Signal::derive(move || {
        Some(t(match may_change.get() {
            true => "security-settings.description.change",
            false => "security-settings.description.read",
        }))
    });
    let retrying = RwSignal::new(false);
    let retry = move |()| {
        if retrying.get_untracked() {
            return;
        }
        retrying.set(true);
        spawn_local(async move {
            page.load().await;
            let _ = retrying.try_set(false);
        });
    };
    let content = move || match page.shown.get() {
        Some(Some(settings)) => rows(page, settings, may_change.get()).into_any(),
        Some(None) => view! {
            <Banner
                text=t("security-settings.load-failed")
                kind=MessageKind::Error
                close_label=t("state.retry")
                on_close=retry
                loading=retrying
            />
        }
        .into_any(),
        None => view! { <Loading text=t("state.loading")/> }.into_any(),
    };
    let open = Signal::derive(move || page.asking.with(Option::is_some));
    let question = move |part: usize| {
        page.asking
            .get()
            .map(|change| change.question()[part].clone())
            .unwrap_or_default()
    };
    let error = Signal::derive(move || page.failed.get().then(|| t("security-settings.failed")));
    // A failure that no dialog is open to show.
    let unsaid = Signal::derive(move || open.get() || !page.failed.get());

    view! {
        <Card title=t("settings.security.title") description=description>
            {content}
        </Card>
        <Dialog
            open=open
            title=move || question(0)
            text=move || question(1)
            confirm_label=move || question(2)
            cancel_label=t("security-settings.cancel")
            on_confirm=move |()| {
                if let Some(change) = page.asking.get_untracked() {
                    page.change(change);
                }
            }
            on_cancel=move |()| page.cancel()
            loading=page.busy
            error=error
        />
        <SignInPrompt open=page.sign_in_again/>
        <ToastStack>
            <Toast
                text=move || page.said.get().unwrap_or_default()
                close_label=t("security-settings.close")
                on_close=move |()| page.said.set(None)
                hidden=Signal::derive(move || page.said.with(Option::is_none))
            />
            <Toast
                text=t("security-settings.failed")
                kind=MessageKind::Error
                close_label=t("security-settings.close")
                on_close=move |()| page.failed.set(false)
                hidden=unsaid
            />
        </ToastStack>
    }
}
