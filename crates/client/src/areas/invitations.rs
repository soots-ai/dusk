//! The invitations of the settings: who is invited, and the dialogs to invite a person, to get
//! the command that gives a link and to remove one. The server decides and stores: this asks and
//! shows. See `docs/invitations.md`.

use std::pin::pin;

use futures::future::{select, Either};
use gloo_net::http::{Request, Response};
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use leptos_router::{
    hooks::{use_navigate, use_query_map},
    NavigateOptions,
};
use serde::{Deserialize, Serialize};
use wasm_bindgen::JsValue;

use super::Area;
use crate::{
    capability::Capability,
    components::{
        badge::{Badge, BadgeKind},
        banner::{Banner, MessageKind, Notice},
        button::{Button, ButtonKind},
        card::Card,
        dialog::Dialog,
        select::Select,
        table::Table,
        text_field::TextField,
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    recent_sign_in::SignInPrompt,
    sign_in,
};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/invitations/en.json"),
        include_str!("../../locales/invitations/nl.json"),
    ],
    ..Area::EMPTY
};

const API: &str = "/api/invitations";
/// How long a toast that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 5_000;

/// What the server lists.
#[derive(Clone, Default, Deserialize)]
struct Listed {
    /// Whether the identity provider mails the link.
    mail: bool,
    /// The roles that the person may invite with.
    roles: Vec<String>,
    /// The role that the dialog starts with.
    default_role: String,
    invitations: Vec<Open>,
}

#[derive(Clone, Deserialize)]
struct Open {
    id: String,
    email: String,
    name: Option<String>,
    role: String,
    invited_at: f64,
    expires_at: f64,
    invited_by: Option<String>,
    joined: bool,
    expired: bool,
    resend: bool,
    command: Option<String>,
}

impl Open {
    /// What the person is called: by name, when one was given.
    fn called(&self) -> String {
        self.name.clone().unwrap_or_else(|| self.email.clone())
    }
}

#[derive(Serialize)]
struct Typed {
    email: String,
    name: String,
    role: String,
}

#[derive(Deserialize)]
struct Sent {
    command: Option<String>,
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
    /// The domains that invitations are limited to, when the address is outside them.
    #[serde(default)]
    domains: Vec<String>,
}

/// Why the server did not do what was asked.
#[derive(Clone, PartialEq)]
enum Trouble {
    Email,
    /// The address is at none of these domains.
    Outside(Vec<String>),
    Taken,
    Name,
    /// Refused until the person signs in again.
    SignInAgain,
    /// The list is not as it is any more.
    Changed,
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
        let (reason, domains) = refusal
            .map(|refusal| (refusal.reason, refusal.domains))
            .unwrap_or_default();
        if let Some(address) = sign_in::destination(response.status(), &reason) {
            // Fails only for an address that is none, which these are not.
            let _ = window().location().replace(address);
        }
        Err(match reason.as_str() {
            "email_invalid" => Trouble::Email,
            "email_outside_domains" => Trouble::Outside(domains),
            "address_taken" => Trouble::Taken,
            "name_too_long" => Trouble::Name,
            "sign_in_not_recent" => Trouble::SignInAgain,
            "not_expired" => Trouble::Changed,
            _ if response.status() == 404 => Trouble::Changed,
            _ => Trouble::Failed,
        })
    });
    match select(answer, TimeoutFuture::new(sign_in::LIMIT_MS)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Err(Trouble::Failed),
    }
}

async fn fetch() -> Result<Listed, Trouble> {
    let response = send(Request::get(API).build()).await?;
    response.json().await.map_err(|_| Trouble::Failed)
}

/// What is on screen. Every field is a signal, so the dialogs' contents can all hold it.
#[derive(Clone, Copy)]
struct Page {
    /// `None`: on its way. `Some(None)`: the server did not say.
    listed: RwSignal<Option<Option<Listed>>>,
    /// The list is asked for again after a failure.
    retrying: RwSignal<bool>,
    inviting: RwSignal<bool>,
    email: RwSignal<String>,
    name: RwSignal<String>,
    /// Empty until the person chooses one.
    role: RwSignal<String>,
    email_wrong: RwSignal<Option<&'static str>>,
    /// The domains that refused the address.
    outside: RwSignal<Option<Vec<String>>>,
    name_wrong: RwSignal<Option<&'static str>>,
    failed: RwSignal<bool>,
    /// A request is under way.
    busy: RwSignal<bool>,
    /// The command that the command dialog shows.
    command: RwSignal<Option<String>>,
    /// Whether the command was copied, once that was asked. The command dialog says it.
    copied: RwSignal<Option<bool>>,
    /// The id of the invitation that the remove dialog asks about, and what the person is called.
    removing: RwSignal<Option<(String, String)>>,
    sign_in_again: RwSignal<bool>,
    /// What just happened.
    said: RwSignal<Option<(MessageKind, String)>>,
    /// Counts what was said, so that an older timer leaves a newer text.
    saying: StoredValue<u32>,
}

impl Page {
    fn new() -> Self {
        Self {
            listed: RwSignal::new(None),
            retrying: RwSignal::new(false),
            inviting: RwSignal::new(false),
            email: RwSignal::new(String::new()),
            name: RwSignal::new(String::new()),
            role: RwSignal::new(String::new()),
            email_wrong: RwSignal::new(None),
            outside: RwSignal::new(None),
            name_wrong: RwSignal::new(None),
            failed: RwSignal::new(false),
            busy: RwSignal::new(false),
            command: RwSignal::new(None),
            copied: RwSignal::new(None),
            removing: RwSignal::new(None),
            sign_in_again: RwSignal::new(false),
            said: RwSignal::new(None),
            saying: StoredValue::new(0),
        }
    }

    fn mail(self) -> bool {
        self.listed.with(|listed| {
            listed
                .as_ref()
                .and_then(Option::as_ref)
                .is_some_and(|listed| listed.mail)
        })
    }

    /// The role of the dialog: what the person chose, or the one it starts with.
    fn role_now(self) -> String {
        let chosen = self.role.get();
        if !chosen.is_empty() {
            return chosen;
        }
        self.listed.with(|listed| {
            listed
                .as_ref()
                .and_then(Option::as_ref)
                .map(|listed| listed.default_role.clone())
                .unwrap_or_default()
        })
    }

    fn load(self) {
        spawn_local(async move {
            let answer = fetch().await;
            // The page may be gone by now.
            let _ = self.retrying.try_set(false);
            let _ = self.listed.try_set(Some(answer.ok()));
        });
    }

    fn retry(self) {
        if !self.retrying.get_untracked() {
            self.retrying.set(true);
            self.load();
        }
    }

    fn say(self, kind: MessageKind, text: String) {
        self.saying.update_value(|saying| *saying += 1);
        let saying = self.saying.get_value();
        self.said.set(Some((kind, text)));
        // An error stays until the person closes it.
        if !matches!(kind, MessageKind::Error) {
            spawn_local(async move {
                TimeoutFuture::new(CONFIRMED_MS).await;
                if self.saying.try_get_value() == Some(saying) {
                    let _ = self.said.try_set(None);
                }
            });
        }
    }

    fn start_inviting(self) {
        self.email.set(String::new());
        self.name.set(String::new());
        self.role.set(String::new());
        self.clear_messages();
        self.inviting.set(true);
    }

    /// Opens the dialog for a link that asks for it with `?invite=<role>`, once the list is in,
    /// and takes that from the address. It only fills the role in: one that the person may not
    /// invite with is left out.
    fn invite_as_asked(self) {
        let query = use_query_map().get_untracked();
        let mut asked = query
            .into_iter()
            .find_map(|(name, role)| (name == "invite").then_some(role));
        let navigate = use_navigate();
        Effect::new(move |_| {
            let roles = self.listed.with(|listed| {
                let listed = listed.as_ref().and_then(Option::as_ref);
                listed.map(|listed| listed.roles.clone())
            });
            let Some((roles, role)) = roles.and_then(|roles| Some((roles, asked.take()?))) else {
                return;
            };
            self.start_inviting();
            if roles.contains(&role) {
                self.role.set(role);
            }
            let options = NavigateOptions {
                replace: true,
                ..Default::default()
            };
            navigate("/settings/invites", options);
        });
    }

    fn clear_messages(self) {
        self.email_wrong.set(None);
        self.outside.set(None);
        self.name_wrong.set(None);
        self.failed.set(false);
    }

    /// Runs `work` while nothing else is under way.
    fn run<Doing>(self, work: Doing)
    where
        Doing: std::future::Future<Output = ()> + 'static,
    {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.said.set(None);
        spawn_local(async move {
            work.await;
            let _ = self.busy.try_set(false);
        });
    }

    /// Shows the command, or else says that the link is on its way to `name`.
    fn sent(self, command: Option<String>, said: &str, name: &str) {
        match command {
            Some(command) => self.command.set(Some(command)),
            None => self.say(MessageKind::Info, t_with(said, &[("name", name)])),
        }
        self.load();
    }

    fn invite(self) {
        let typed = Typed {
            email: self.email.get_untracked(),
            name: self.name.get_untracked(),
            role: untrack(|| self.role_now()),
        };
        self.run(async move {
            self.clear_messages();
            let name = match typed.name.trim() {
                "" => typed.email.trim().to_string(),
                name => name.to_string(),
            };
            let request = Request::post(API).json(&typed);
            let answer = match send(request).await {
                Ok(response) => response.json::<Sent>().await.map_err(|_| Trouble::Failed),
                Err(trouble) => Err(trouble),
            };
            // The page may be gone by now.
            if self.busy.try_get_untracked().is_none() {
                return;
            }
            match answer {
                Ok(sent) => {
                    self.inviting.set(false);
                    self.sent(sent.command, "invitations.sent", &name);
                }
                Err(Trouble::Email) => self.email_wrong.set(Some("invitations.error.email")),
                Err(Trouble::Outside(domains)) => self.outside.set(Some(domains)),
                Err(Trouble::Taken) => self.email_wrong.set(Some("invitations.error.taken")),
                Err(Trouble::Name) => self.name_wrong.set(Some("invitations.error.name")),
                Err(Trouble::SignInAgain) => {
                    self.inviting.set(false);
                    self.sign_in_again.set(true);
                }
                Err(Trouble::Changed | Trouble::Failed) => self.failed.set(true),
            }
        });
    }

    /// What the server's refusal of a button in a row leads to.
    fn refused(self, trouble: Trouble) {
        match trouble {
            Trouble::SignInAgain => self.sign_in_again.set(true),
            Trouble::Changed => self.load(),
            Trouble::Taken => {
                self.say(MessageKind::Error, t("invitations.error.taken"));
            }
            Trouble::Outside(domains) => self.say(MessageKind::Error, outside_text(&domains)),
            _ => self.say(MessageKind::Error, t("invitations.error.failed")),
        }
    }

    fn resend(self, id: String, name: String) {
        self.run(async move {
            let request = Request::post(&format!("/api/invitations/{id}/resend")).build();
            let answer = match send(request).await {
                Ok(response) => response.json::<Sent>().await.map_err(|_| Trouble::Failed),
                Err(trouble) => Err(trouble),
            };
            if self.busy.try_get_untracked().is_none() {
                return;
            }
            match answer {
                Ok(sent) => self.sent(sent.command, "invitations.resent", &name),
                Err(trouble) => self.refused(trouble),
            }
        });
    }

    fn remove(self) {
        let Some((id, _)) = self.removing.get_untracked() else {
            return;
        };
        self.run(async move {
            let answer = send(Request::delete(&format!("{API}/{id}")).build()).await;
            if self.busy.try_get_untracked().is_none() {
                return;
            }
            self.removing.set(None);
            match answer {
                Ok(_) => {
                    self.say(MessageKind::Info, t("invitations.removed"));
                    self.load();
                }
                Err(trouble) => self.refused(trouble),
            }
        });
    }

    fn copy(self, command: String) {
        // Said anew each time.
        self.copied.set(None);
        spawn_local(async move {
            let copied = write_to_clipboard(&command).await;
            // The dialog may be closed by now.
            let open = self.command.try_get_untracked().flatten();
            if open.is_some_and(|open| open == command) {
                self.copied.set(Some(copied));
            }
        });
    }
}

/// What says that an address is at none of `domains`.
fn outside_text(domains: &[String]) -> String {
    let domains = domains.join(&format!(" {} ", t("invitations.error.or")));
    t_with("invitations.error.outside", &[("value", &domains)])
}

/// `false`: the browser did not take the text.
pub(super) async fn write_to_clipboard(text: &str) -> bool {
    let written = window().navigator().clipboard().write_text(text);
    wasm_bindgen_futures::JsFuture::from(written).await.is_ok()
}

/// The day of `milliseconds` since 1970 on this device's clock, such as `3 Jan`.
fn day(milliseconds: f64) -> String {
    let at = js_sys::Date::new(&JsValue::from_f64(milliseconds));
    let months = t("invitations.months");
    let month = months
        .split(' ')
        .nth(at.get_month() as usize)
        .unwrap_or_default();
    let day = at.get_date().to_string();
    t_with("invitations.date", &[("day", &day), ("month", month)])
}

/// The day and the time of `milliseconds` since 1970 on this device's clock.
pub(super) fn day_and_time(milliseconds: f64) -> String {
    let at = js_sys::Date::new(&JsValue::from_f64(milliseconds));
    format!(
        "{}, {:02}:{:02}",
        day(milliseconds),
        at.get_hours(),
        at.get_minutes()
    )
}

/// The language keys of the role with `key`: its name, and what it can do.
pub(super) fn role_texts(key: &str) -> (&'static str, &'static str) {
    match key {
        "administrator" => (
            "invitations.role.administrator",
            "invitations.can.administrator",
        ),
        "owner" => ("invitations.role.owner", "invitations.can.owner"),
        "viewer" => ("invitations.role.viewer", "invitations.can.viewer"),
        _ => ("invitations.role.member", "invitations.can.member"),
    }
}

/// The name of the role with `key`.
pub(super) fn role_name(key: &str) -> String {
    t(role_texts(key).0)
}

/// The card with the invitations, and its dialogs.
#[component]
pub fn Invitations() -> impl IntoView {
    let page = Page::new();
    page.load();
    page.invite_as_asked();

    let loading = Memo::new(move |_| {
        page.listed
            .with(Option::is_none)
            .then(|| t("invitations.loading"))
    });
    // A memo: another failed try leaves the button, and the focus on it, where they are.
    let failed = Memo::new(move |_| page.listed.with(|listed| matches!(listed, Some(None))));
    let empty = Memo::new(move |_| {
        page.listed
            .with(|listed| matches!(listed, Some(Some(listed)) if listed.invitations.is_empty()))
            .then(|| t("invitations.empty"))
    });
    let action = ViewFn::from(move || {
        view! {
            <Button
                label=t("invitations.invite")
                icon=Icon::UserPlus
                capability=Capability::InvitePerson
                disabled=Signal::derive(move || {
                    !page.listed.with(|listed| matches!(listed, Some(Some(_))))
                })
                on_press=move |()| page.start_inviting()
            />
        }
    });
    let rows = Signal::derive(move || {
        page.listed.with(|listed| {
            listed
                .as_ref()
                .and_then(Option::as_ref)
                .map(|listed| {
                    listed
                        .invitations
                        .iter()
                        .map(|open| row(page, open.clone()))
                        .collect()
                })
                .unwrap_or_default()
        })
    });

    view! {
        <Card
            title=t("invitations.title")
            description=Some(t("invitations.description"))
            action=action
            loading=loading
            empty=empty
        >
            {move || {
                if failed.get() {
                    view! {
                        <Banner
                            text=t("invitations.load-failed")
                            kind=MessageKind::Error
                            close_label=t("state.retry")
                            on_close=move |()| page.retry()
                            loading=page.retrying
                        />
                    }
                        .into_any()
                } else {
                    view! {
                        <Table
                            name=t("invitations.title")
                            columns=[
                                "invitations.column.person",
                                "invitations.column.role",
                                "invitations.column.status",
                                "invitations.column.invited",
                            ]
                                .into_iter()
                                .map(|key| t(key).into())
                                // The buttons need no heading.
                                .chain([String::new().into()])
                                .collect()
                            rows=rows
                            empty_text=t("invitations.empty")
                        />
                    }
                        .into_any()
                }
            }}
        </Card>
        {invite_dialog(page)}
        {command_dialog(page)}
        {remove_dialog(page)}
        <SignInPrompt open=page.sign_in_again/>
        {toast(page)}
    }
}

/// The cells of one invitation.
fn row(page: Page, open: Open) -> Vec<ViewFn> {
    let person = {
        let (called, email) = (
            open.called(),
            open.name.is_some().then(|| open.email.clone()),
        );
        ViewFn::from(move || {
            view! {
                <b>{called.clone()}</b>
                {email.clone().map(|email| view! { <div class="invitation-sub">{email}</div> })}
            }
        })
    };
    let role = {
        let role = role_name(&open.role);
        ViewFn::from(move || role.clone())
    };
    let status = {
        let (joined, expired) = (open.joined, open.expired);
        ViewFn::from(move || {
            let (text, kind) = match (joined, expired) {
                (true, _) => (t("invitations.status.joined"), BadgeKind::Good),
                (false, true) => (t("invitations.status.expired"), BadgeKind::Bad),
                (false, false) => (t("invitations.status.invited"), BadgeKind::Info),
            };
            view! { <Badge text=text kind=kind/> }
        })
    };
    let invited = {
        let on = day(open.invited_at);
        let on = match &open.invited_by {
            Some(who) => t_with("invitations.invited-by", &[("date", &on), ("name", who)]),
            None => on,
        };
        let key = match open.expired {
            true => "invitations.expired-at",
            false => "invitations.valid-until",
        };
        // A link that was used is no longer valid until any time.
        let until =
            (!open.joined).then(|| t_with(key, &[("date", &day_and_time(open.expires_at))]));
        ViewFn::from(move || {
            view! {
                {on.clone()}
                {until.clone().map(|until| view! { <div class="invitation-sub">{until}</div> })}
            }
        })
    };
    let actions = ViewFn::from(move || {
        // Nothing is left to do with an invitation that was accepted.
        if open.joined {
            return ().into_any();
        }
        let resend = open.resend.then(|| {
            let (id, name) = (open.id.clone(), open.called());
            view! {
                <Button
                    label=t("invitations.resend")
                    icon=Icon::Send
                    kind=ButtonKind::Outlined
                    small=true
                    capability=Capability::InvitePerson
                    on_press=move |()| page.resend(id.clone(), name.clone())
                />
            }
        });
        let show = open.command.clone().map(|command| {
            view! {
                <Button
                    label=t("invitations.show-command")
                    icon=Icon::Terminal
                    kind=ButtonKind::Outlined
                    small=true
                    capability=Capability::InvitePerson
                    on_press=move |()| page.command.set(Some(command.clone()))
                />
            }
        });
        let (id, name) = (open.id.clone(), open.called());
        view! {
            <div class="invitation-actions">
                {resend}
                {show}
                <Button
                    label=t("invitations.remove")
                    icon=Icon::UserX
                    kind=ButtonKind::Quiet
                    small=true
                    capability=Capability::InvitePerson
                    on_press=move |()| page.removing.set(Some((id.clone(), name.clone())))
                />
            </div>
        }
        .into_any()
    });
    vec![person, role, status, invited, actions]
}

fn invite_dialog(page: Page) -> impl IntoView {
    let text = move || match page.mail() {
        true => t("invitations.form.text-mail"),
        false => t("invitations.form.text-command"),
    };
    let send = move || match page.mail() {
        true => t("invitations.form.send"),
        false => t("invitations.form.create"),
    };
    let error = Signal::derive(move || page.failed.get().then(|| t("invitations.error.failed")));

    view! {
        <Dialog
            open=page.inviting
            title=t("invitations.form.title")
            text=text
            confirm_label=send
            cancel_label=t("invitations.cancel")
            on_confirm=move |()| page.invite()
            on_cancel=move |()| page.inviting.set(false)
            loading=page.busy
            error=error
        >
            <TextField
                label=t("invitations.form.email")
                placeholder=t("invitations.form.email-placeholder")
                value=page.email
                on_input=move |email| page.email.set(email)
                message=Signal::derive(move || {
                    let outside = page.outside.with(|outside| outside.as_deref().map(outside_text));
                    outside.or_else(|| page.email_wrong.get().map(t))
                })
            />
            <TextField
                label=t("invitations.form.name")
                placeholder=t("invitations.form.name-placeholder")
                value=page.name
                on_input=move |name| page.name.set(name)
                message=Signal::derive(move || page.name_wrong.get().map(t))
            />
            {role_field(page)}
        </Dialog>
    }
}

/// The choice of a role, with what that role can do.
fn role_field(page: Page) -> impl IntoView {
    let roles = move || {
        page.listed.with(|listed| {
            listed
                .as_ref()
                .and_then(Option::as_ref)
                .map(|listed| listed.roles.clone())
                .unwrap_or_default()
        })
    };
    let options = Signal::derive(move || roles().iter().map(|key| role_name(key)).collect());
    let chosen = Signal::derive(move || Some(role_name(&page.role_now())));
    let choose = move |name: String| {
        if let Some(key) = roles().into_iter().find(|key| role_name(key) == name) {
            page.role.set(key);
        }
    };

    view! {
        <div class="invitation-role">
            <Select
                label=t("invitations.form.role")
                options=options
                value=chosen
                on_change=choose
            />
            <p class="invitation-sub">
                {move || t(role_texts(&page.role_now()).1)}
            </p>
        </div>
    }
}

fn command_dialog(page: Page) -> impl IntoView {
    let close = move |()| {
        page.command.set(None);
        page.copied.set(None);
    };
    let copied = move || match page.copied.get() {
        Some(true) => t("invitations.command.copied"),
        Some(false) => t("invitations.command.not-copied"),
        None => String::new(),
    };

    view! {
        <Dialog
            open=Signal::derive(move || page.command.with(Option::is_some))
            title=t("invitations.command.title")
            text=t("invitations.command.text")
            confirm_label=t("invitations.command.done")
            cancel_label=t("invitations.close")
            confirm_only=true
            on_confirm=close
            on_cancel=close
        >
            <div class="invitation-command">
                <code>{move || page.command.get()}</code>
                <Button
                    label=t("invitations.command.copy")
                    icon=Icon::Copy
                    kind=ButtonKind::Outlined
                    small=true
                    on_press=move |()| {
                        if let Some(command) = page.command.get_untracked() {
                            page.copy(command);
                        }
                    }
                />
            </div>
            // Here and not in a toast: the page behind an open dialog cannot be reached.
            <Notice text=copied/>
        </Dialog>
    }
}

fn remove_dialog(page: Page) -> impl IntoView {
    let title = move || {
        let name = page
            .removing
            .with(|removing| removing.as_ref().map(|(_, name)| name.clone()));
        t_with(
            "invitations.remove-title",
            &[("name", &name.unwrap_or_default())],
        )
    };

    view! {
        <Dialog
            open=Signal::derive(move || page.removing.with(Option::is_some))
            title=title
            text=t("invitations.remove-text")
            confirm_label=t("invitations.remove")
            cancel_label=t("invitations.cancel")
            on_confirm=move |()| page.remove()
            on_cancel=move |()| page.removing.set(None)
            loading=page.busy
        />
    }
}

fn toast(page: Page) -> impl IntoView {
    view! {
        <ToastStack>
            {move || {
                page.said
                    .get()
                    .map(|(kind, text)| {
                        view! {
                            <Toast
                                text=text
                                kind=kind
                                close_label=t("invitations.close")
                                on_close=move |()| page.said.set(None)
                            />
                        }
                    })
            }}
        </ToastStack>
    }
}
