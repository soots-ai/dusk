//! The limit of invitations to the organization's email domains: the domains and the switch in
//! Settings, Organization, and the warning of the overview while the limit is off. A person with
//! `manage_security` changes them; anyone else who opens the section reads them. The server
//! decides and stores: this asks and shows. See `docs/invitations.md`.

use std::pin::pin;

use futures::future::{select, Either};
use gloo_net::http::{Request, Response};
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use serde::{Deserialize, Serialize};

use crate::{
    capability::{self, Capability},
    components::{
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        dialog::Dialog,
        loading::Loading,
        text_field::TextField,
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    page_states::Retry,
    sign_in,
};

const API: &str = "/api/organization/domains";
const LIMIT_API: &str = "/api/organization/domain-limit";
/// How long a toast that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 5_000;

/// What the server says.
#[derive(Clone, Deserialize)]
struct Limit {
    /// Whether the organization is set up. There are no domains before that.
    set_up: bool,
    domains: Vec<String>,
    limited: bool,
}

#[derive(Serialize)]
struct Typed {
    domains: String,
}

#[derive(Serialize)]
struct Switched {
    limited: bool,
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

/// Why the server did not do what was asked.
#[derive(Clone, Copy)]
enum Trouble {
    Domains,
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
            "domains_invalid" => Trouble::Domains,
            _ => Trouble::Failed,
        })
    });
    match select(answer, TimeoutFuture::new(sign_in::LIMIT_MS)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Err(Trouble::Failed),
    }
}

async fn fetch() -> Option<Limit> {
    let response = send(Request::get(API).build()).await.ok()?;
    response.json().await.ok()
}

/// What the overview has to say about the limit.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Warning {
    /// Nothing: invitations are limited, it is not this person's to change, or the server has not
    /// answered yet.
    #[default]
    Nothing,
    /// It is this person's to change, and the server has not answered yet.
    Asking,
    Unlimited,
    /// The server did not say.
    Unknown,
}

/// Only who can change the limit asks the server, and can ask again with the returned [`Retry`].
pub fn warning() -> (Signal<Warning>, Retry) {
    let allowed = capability::permitted(Some(Capability::ManageSecurity));
    let warning = RwSignal::new(None::<Warning>);
    let busy = RwSignal::new(false);
    let run = Callback::new(move |()| {
        busy.set(true);
        spawn_local(async move {
            let answer = match fetch().await {
                Some(limit) if limit.set_up && !limit.limited => Warning::Unlimited,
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

/// The item of the overview's list while the limit is off. `open` is given the path of the
/// settings that hold the switch.
pub fn warning_item(open: Callback<&'static str>) -> impl IntoView {
    view! {
        <li>
            <div class="attention-text">
                {t("overview.unlimited.title")}
                <span class="task-note">{t("overview.unlimited.description")}</span>
            </div>
            <Button
                label=t("overview.attention.open")
                icon=Icon::ArrowRight
                kind=ButtonKind::Outlined
                small=true
                on_press=move |()| open.run("/settings/organization")
            />
        </li>
    }
}

/// What is on screen. Every field is a signal, so the dialogs' contents can all hold it.
#[derive(Clone, Copy)]
struct Page {
    /// `None`: on its way. `Some(None)`: the server did not say.
    shown: RwSignal<Option<Option<Limit>>>,
    /// The dialog of the domains is open.
    editing: RwSignal<bool>,
    typed: RwSignal<String>,
    /// The dialog that asks before the limit is turned off is open.
    confirming: RwSignal<bool>,
    /// The key of what went wrong with the last change.
    wrong: RwSignal<Option<&'static str>>,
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
            editing: RwSignal::new(false),
            typed: RwSignal::new(String::new()),
            confirming: RwSignal::new(false),
            wrong: RwSignal::new(None),
            busy: RwSignal::new(false),
            said: RwSignal::new(None),
            saying: StoredValue::new(0),
        }
    }

    fn domains(self) -> Vec<String> {
        self.shown.with(|shown| {
            shown
                .as_ref()
                .and_then(Option::as_ref)
                .map(|limit| limit.domains.clone())
                .unwrap_or_default()
        })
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

    /// Sends the change, then shows what the server has now. `done` runs when it was made.
    fn change(self, request: Result<Request, gloo_net::Error>, done: impl FnOnce(Self) + 'static) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.wrong.set(None);
        self.said.set(None);
        spawn_local(async move {
            let answer = send(request).await;
            if answer.is_ok() {
                self.load().await;
            }
            // The page may be gone by now.
            if self.busy.try_set(false).is_some() {
                return;
            }
            match answer {
                Ok(_) => done(self),
                Err(Trouble::Domains) => self.wrong.set(Some("invitation-domains.invalid")),
                Err(Trouble::Failed) => self.wrong.set(Some("invitation-domains.failed")),
            }
        });
    }

    fn edit(self) {
        self.typed.set(untrack(|| self.domains()).join(", "));
        self.wrong.set(None);
        self.editing.set(true);
    }

    /// Closes the dialogs without a change. What a dialog said goes with it.
    fn cancel(self) {
        self.editing.set(false);
        self.confirming.set(false);
        self.wrong.set(None);
    }

    fn save(self) {
        let typed = Typed {
            domains: self.typed.get_untracked(),
        };
        self.change(Request::put(API).json(&typed), |page| {
            page.editing.set(false);
            let domains = untrack(|| page.domains()).join(", ");
            // Empty when they could not be read back, which the card then says.
            if !domains.is_empty() {
                page.say(t_with("invitation-domains.saved", &[("value", &domains)]));
            }
        });
    }

    fn switch(self, limited: bool) {
        let request = Request::put(LIMIT_API).json(&Switched { limited });
        self.change(request, move |page| {
            page.confirming.set(false);
            page.say(t(match limited {
                true => "invitation-domains.limit.turned-on",
                false => "invitation-domains.limit.turned-off",
            }));
        });
    }
}

/// The two settings: the domains, and the switch of the limit.
#[component]
pub fn InvitationDomains() -> impl IntoView {
    let page = Page::new();
    spawn_local(page.load());
    let may_change = capability::permitted(Some(Capability::ManageSecurity));
    let limit = Memo::new(move |_| {
        page.shown.with(|shown| {
            shown
                .as_ref()
                .and_then(Option::as_ref)
                .map(|limit| (limit.set_up, limit.limited))
        })
    });
    let set_up = Memo::new(move |_| limit.get().is_some_and(|(set_up, _)| set_up));
    let limited = Memo::new(move |_| limit.get().is_none_or(|(_, limited)| limited));
    let loaded = Memo::new(move |_| limit.get().is_some());
    let failed_to_load = Memo::new(move |_| page.shown.with(|shown| matches!(shown, Some(None))));
    let domains = move || match page.domains() {
        domains if domains.is_empty() => t("invitation-domains.not-set"),
        domains => domains.join(", "),
    };
    // A failure that no dialog is open to show.
    let unsaid = Signal::derive(move || {
        page.editing.get() || page.confirming.get() || page.wrong.get().is_none()
    });

    let rows = move || {
        view! {
            <div class="setting">
                <div class="setting-text">
                    <b>{t("invitation-domains.title")}</b>
                    <span>{t("invitation-domains.description")}</span>
                </div>
                <div class="setting-value">
                    <b>{domains}</b>
                    <Button
                        label=t("invitation-domains.change")
                        icon=Icon::Pencil
                        kind=ButtonKind::Quiet
                        small=true
                        hidden=Signal::derive(move || !set_up.get())
                        capability=Capability::ManageSecurity
                        on_press=move |()| page.edit()
                    />
                </div>
            </div>
            <div class="setting">
                <div class="setting-text">
                    <b>{t("invitation-domains.limit.title")}</b>
                    <span>
                        {move || {
                            t(
                                match limited.get() {
                                    true => "invitation-domains.limit.on-description",
                                    false => "invitation-domains.limit.off-description",
                                },
                            )
                        }}
                    </span>
                </div>
                <div class="setting-value">
                    <span
                        class="switch-state"
                        data-off=move || (!limited.get()).then_some("true")
                    >
                        {move || {
                            t(
                                match limited.get() {
                                    true => "invitation-domains.limit.on",
                                    false => "invitation-domains.limit.off",
                                },
                            )
                        }}
                    </span>
                    // Drawn as a switch: its name is not shown.
                    <Button
                        label=t("invitation-domains.limit.title")
                        icon_only=true
                        kind=ButtonKind::Quiet
                        attr:role="switch"
                        attr:aria-checked=move || limited.get().to_string()
                        loading=page.busy
                        disabled=Signal::derive(move || !may_change.get() || !set_up.get())
                        on_press=move |()| {
                            if limited.get_untracked() {
                                page.wrong.set(None);
                                page.confirming.set(true);
                            } else {
                                page.switch(true);
                            }
                        }
                    />
                </div>
            </div>
        }
    };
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
    let content = move || {
        if failed_to_load.get() {
            view! {
                <Banner
                    text=t("invitation-domains.load-failed")
                    kind=MessageKind::Error
                    close_label=t("state.retry")
                    on_close=retry
                    loading=retrying
                />
            }
            .into_any()
        } else if loaded.get() {
            rows().into_any()
        } else {
            view! { <Loading text=t("state.loading")/> }.into_any()
        }
    };
    let error = Signal::derive(move || page.wrong.get().map(t));

    view! {
        {content}
        <Dialog
            open=page.editing
            title=t("invitation-domains.title")
            text=t("invitation-domains.form.text")
            confirm_label=t("invitation-domains.form.save")
            cancel_label=t("invitation-domains.cancel")
            on_confirm=move |()| page.save()
            on_cancel=move |()| page.cancel()
            loading=page.busy
            error=error
        >
            <TextField
                label=t("invitation-domains.form.domains")
                placeholder=t("invitation-domains.form.example")
                value=page.typed
                on_input=move |domains| page.typed.set(domains)
            />
        </Dialog>
        <Dialog
            open=page.confirming
            title=t("invitation-domains.confirm.title")
            text=t("invitation-domains.confirm.text")
            confirm_label=t("invitation-domains.confirm.turn-off")
            cancel_label=t("invitation-domains.cancel")
            on_confirm=move |()| page.switch(false)
            on_cancel=move |()| page.cancel()
            loading=page.busy
            error=error
        />
        <ToastStack>
            <Toast
                text=move || page.said.get().unwrap_or_default()
                close_label=t("invitation-domains.close")
                on_close=move |()| page.said.set(None)
                hidden=Signal::derive(move || page.said.with(Option::is_none))
            />
            <Toast
                text=move || page.wrong.get().map(t).unwrap_or_default()
                kind=MessageKind::Error
                close_label=t("invitation-domains.close")
                on_close=move |()| page.wrong.set(None)
                hidden=unsaid
            />
        </ToastStack>
    }
}
