//! The people of the organization, in the settings: who has which role, the dialog to change one,
//! who is suspended and who is enrolling again. The server decides and stores: this asks and
//! shows. See `docs/sign-in.md`.

mod passkey_reset;

use std::pin::pin;

use futures::future::{select, Either};
use gloo_net::http::{Request, Response};
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use serde::{Deserialize, Serialize};

use super::{role_name, role_texts, Area};
use crate::{
    capability::Capability,
    components::{
        badge::{Badge, BadgeKind},
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        card::Card,
        dialog::Dialog,
        person::Person,
        select::Select,
        table::Table,
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    recent_sign_in::SignInPrompt,
    sign_in,
};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/people/en.json"),
        include_str!("../../locales/people/nl.json"),
    ],
    ..Area::EMPTY
};

const API: &str = "/api/people";
/// How long a toast that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 5_000;

/// What the server lists.
#[derive(Clone, Deserialize)]
struct Listed {
    /// Whether the identity provider mails the link of a passkey reset.
    mail: bool,
    /// The roles that a person can be given.
    roles: Vec<String>,
    /// The role that the dialog starts with for a person who has none.
    default_role: String,
    people: Vec<Member>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Active,
    Suspended,
    Removed,
}

#[derive(Clone, Deserialize)]
struct Member {
    id: String,
    email: String,
    name: Option<String>,
    role: Option<String>,
    status: Status,
    may_change: bool,
    /// Whether the person may be suspended or restored.
    may_suspend: bool,
    /// Whether their passkeys may be reset, or the link sent again.
    may_reset: bool,
    /// A reset of the passkeys after which the person has not enrolled yet.
    reset: Option<passkey_reset::Open>,
}

impl Member {
    /// What the person is called: by name, when one was given.
    fn called(&self) -> String {
        self.name.clone().unwrap_or_else(|| self.email.clone())
    }

    /// The first letters of the first two words of a name, else the first two of the name or of
    /// the address before its `@`.
    fn initials(&self) -> String {
        let called = self.called();
        let called = called.split('@').next().unwrap_or_default();
        let words: Vec<&str> = called.split_whitespace().collect();
        let letters: String = match words.as_slice() {
            [first, second, ..] => first
                .chars()
                .take(1)
                .chain(second.chars().take(1))
                .collect(),
            _ => called.chars().take(2).collect(),
        };
        letters.to_uppercase()
    }
}

/// The person of the open dialog.
#[derive(Clone)]
struct Chosen {
    id: String,
    name: String,
    /// The roles to choose from: the dialog keeps them when the list behind it changes.
    roles: Vec<String>,
}

/// The person of the dialog that suspends.
#[derive(Clone)]
struct Suspending {
    id: String,
    name: String,
}

/// What is asked about the access of a person.
#[derive(Clone, Copy, PartialEq)]
enum Access {
    Suspend,
    Restore,
}

#[derive(Serialize)]
struct Typed {
    role: String,
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

/// Why the server did not do what was asked.
#[derive(Clone, Copy)]
enum Trouble {
    LastAdministrator,
    OwnRole,
    NotAllowed,
    /// Refused until the person signs in again.
    SignInAgain,
    /// A passkey reset that stopped half way: the person is signed out.
    Unfinished,
    /// The list is not as it is any more.
    Changed,
    Failed,
}

impl Trouble {
    /// The key of the text that says it.
    fn text(self) -> &'static str {
        match self {
            Self::LastAdministrator => "people.error.last-administrator",
            Self::OwnRole => "people.error.own-role",
            Self::NotAllowed => "people.error.not-allowed",
            Self::Unfinished => "people.reset.unfinished",
            _ => "people.error.failed",
        }
    }

    /// The key of the text that says why nobody was suspended or restored.
    fn access_text(self) -> &'static str {
        match self {
            Self::NotAllowed => "people.error.not-allowed-person",
            _ => self.text(),
        }
    }
}

/// Sends `request`. A person whose session has ended leaves the workspace.
async fn send(request: Result<Request, gloo_net::Error>) -> Result<Response, Trouble> {
    send_within(request, sign_in::LIMIT_MS).await
}

/// [`send`], with `limit` milliseconds for the answer.
async fn send_within(
    request: Result<Request, gloo_net::Error>,
    limit: u32,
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
            "last_administrator" => Trouble::LastAdministrator,
            "own_role" => Trouble::OwnRole,
            "not_allowed" => Trouble::NotAllowed,
            "sign_in_not_recent" => Trouble::SignInAgain,
            "reset_unfinished" => Trouble::Unfinished,
            "person_not_active" => Trouble::Changed,
            _ if response.status() == 404 => Trouble::Changed,
            _ => Trouble::Failed,
        })
    });
    match select(answer, TimeoutFuture::new(limit)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Err(Trouble::Failed),
    }
}

async fn fetch() -> Result<Listed, Trouble> {
    let response = send(Request::get(API).build()).await?;
    response.json().await.map_err(|_| Trouble::Failed)
}

/// What is on screen. Every field is a signal, so the dialog's contents can all hold it.
#[derive(Clone, Copy)]
struct Page {
    /// `None`: on its way. `Some(None)`: the server did not say.
    listed: RwSignal<Option<Option<Listed>>>,
    /// The list is asked for again after a failure.
    retrying: RwSignal<bool>,
    /// The person whose role the dialog changes.
    changing: RwSignal<Option<Chosen>>,
    /// The role chosen in the dialog.
    role: RwSignal<String>,
    /// The person whom the other dialog suspends.
    suspending: RwSignal<Option<Suspending>>,
    /// The id of the person being restored.
    restoring: RwSignal<Option<String>>,
    /// What went wrong with the last change: the key of its text.
    wrong: RwSignal<Option<&'static str>>,
    /// A request is under way.
    busy: RwSignal<bool>,
    sign_in_again: RwSignal<bool>,
    /// What just happened.
    said: RwSignal<Option<(MessageKind, String)>>,
    /// Counts what was said, so that an older timer leaves a newer text.
    saying: StoredValue<u32>,
    /// The passkey reset and its dialogs.
    reset: passkey_reset::State,
}

impl Page {
    fn new() -> Self {
        Self {
            listed: RwSignal::new(None),
            retrying: RwSignal::new(false),
            changing: RwSignal::new(None),
            role: RwSignal::new(String::new()),
            suspending: RwSignal::new(None),
            restoring: RwSignal::new(None),
            wrong: RwSignal::new(None),
            busy: RwSignal::new(false),
            sign_in_again: RwSignal::new(false),
            said: RwSignal::new(None),
            saying: StoredValue::new(0),
            reset: passkey_reset::State::new(),
        }
    }

    fn load(self) {
        spawn_local(async move {
            let answer = fetch().await;
            // The page may be gone by now.
            let _ = self.retrying.try_set(false);
            let _ = self.listed.try_set(Some(answer.ok()));
        });
    }

    /// Asks for the list after a change that was saved. Without an answer the list stays, which
    /// has the change already.
    fn reload(self) {
        spawn_local(async move {
            if let Ok(listed) = fetch().await {
                let _ = self.listed.try_set(Some(Some(listed)));
            }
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

    fn start_changing(self, member: &Member) {
        let listed = self.listed.get_untracked().flatten();
        let Some(listed) = listed else {
            return;
        };
        self.role
            .set(member.role.clone().unwrap_or(listed.default_role));
        self.wrong.set(None);
        self.changing.set(Some(Chosen {
            id: member.id.clone(),
            name: member.called(),
            roles: listed.roles,
        }));
    }

    /// Whether the dialog of the person `id` is still open.
    fn is_changing(self, id: &str) -> bool {
        self.changing
            .with_untracked(|chosen| chosen.as_ref().is_some_and(|chosen| chosen.id == id))
    }

    fn save(self) {
        let Some(Chosen { id, .. }) = self.changing.get_untracked() else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.wrong.set(None);
        self.said.set(None);
        let role = self.role.get_untracked();
        spawn_local(async move {
            let typed = Typed { role: role.clone() };
            let request = Request::post(&format!("/api/people/{id}/role")).json(&typed);
            let answer = send(request).await;
            // The page may be gone by now.
            if self.busy.try_get_untracked().is_none() {
                return;
            }
            self.busy.set(false);
            match answer {
                Ok(_) => self.saved(&id, role),
                Err(trouble) => self.refused(self.is_changing(&id), trouble.text(), trouble),
            }
        });
    }

    /// Changes the person `id` in the list on screen.
    fn update(self, id: &str, change: impl FnOnce(&mut Member)) {
        self.listed.update(|listed| {
            let people = listed.iter_mut().flatten();
            let mut people = people.flat_map(|listed| &mut listed.people);
            if let Some(member) = people.find(|member| member.id == id) {
                change(member);
            }
        });
    }

    fn saved(self, id: &str, role: String) {
        if self.is_changing(id) {
            self.changing.set(None);
        }
        self.update(id, |member| member.role = Some(role));
        self.say(MessageKind::Info, t("people.changed"));
        self.reload();
    }

    fn start_suspending(self, member: &Member) {
        self.wrong.set(None);
        self.suspending.set(Some(Suspending {
            id: member.id.clone(),
            name: member.called(),
        }));
    }

    /// Whether the dialog that suspends the person `id` is still open.
    fn is_suspending(self, id: &str) -> bool {
        self.suspending
            .with_untracked(|chosen| chosen.as_ref().is_some_and(|chosen| chosen.id == id))
    }

    fn suspend(self) {
        if let Some(Suspending { id, name }) = self.suspending.get_untracked() {
            self.set_access(id, name, Access::Suspend);
        }
    }

    fn set_access(self, id: String, name: String, access: Access) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.wrong.set(None);
        self.said.set(None);
        if access == Access::Restore {
            self.restoring.set(Some(id.clone()));
        }
        spawn_local(async move {
            let address = match access {
                Access::Suspend => format!("/api/people/{id}/suspend"),
                Access::Restore => format!("/api/people/{id}/restore"),
            };
            let answer = send(Request::post(&address).build()).await;
            // The page may be gone by now.
            if self.busy.try_get_untracked().is_none() {
                return;
            }
            self.busy.set(false);
            self.restoring.set(None);
            match answer {
                Ok(_) => self.access_set(&id, &name, access),
                Err(trouble) => {
                    self.refused(self.is_suspending(&id), trouble.access_text(), trouble)
                }
            }
        });
    }

    fn access_set(self, id: &str, name: &str, access: Access) {
        if self.is_suspending(id) {
            self.suspending.set(None);
        }
        let (status, said) = match access {
            Access::Suspend => (Status::Suspended, "people.suspended"),
            Access::Restore => (Status::Active, "people.restored"),
        };
        self.update(id, |member| {
            member.status = status;
            member.may_change = access == Access::Restore && member.may_suspend;
        });
        self.say(MessageKind::Info, t_with(said, &[("name", name)]));
        self.reload();
    }

    /// Says the text `text` for a change that was refused or failed.
    fn refused(self, in_dialog: bool, text: &'static str, trouble: Trouble) {
        if matches!(trouble, Trouble::SignInAgain) {
            self.changing.set(None);
            self.reset.asking.set(None);
            self.sign_in_again.set(true);
            return;
        }
        // The dialog says it, or a toast when there is none.
        if in_dialog {
            self.wrong.set(Some(text));
        } else {
            self.say(MessageKind::Error, t(text));
        }
        // What was refused says that the list may be out of date.
        if !matches!(trouble, Trouble::Failed) {
            self.load();
        }
    }
}

/// The card with the people and their roles, and its dialogs.
#[component]
pub fn People() -> impl IntoView {
    let page = Page::new();
    page.load();

    let loading = Memo::new(move |_| {
        page.listed
            .with(Option::is_none)
            .then(|| t("people.loading"))
    });
    // A memo: another failed try leaves the button, and the focus on it, where they are.
    let failed = Memo::new(move |_| page.listed.with(|listed| matches!(listed, Some(None))));
    let rows = Signal::derive(move || {
        page.listed.with(|listed| {
            let listed = listed.as_ref().and_then(Option::as_ref);
            listed
                .map(|listed| {
                    listed
                        .people
                        .iter()
                        .map(|member| row(page, member.clone()))
                        .collect()
                })
                .unwrap_or_default()
        })
    });

    view! {
        <Card
            title=t("people.title")
            description=Some(t("people.description"))
            loading=loading
        >
            {move || {
                if failed.get() {
                    view! {
                        <Banner
                            text=t("people.load-failed")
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
                            name=t("people.title")
                            columns=[
                                "people.column.person",
                                "people.column.role",
                                "people.column.status",
                            ]
                                .into_iter()
                                .map(|key| t(key).into())
                                // The buttons need no heading.
                                .chain([String::new().into()])
                                .collect()
                            rows=rows
                            empty_text=t("people.empty")
                        />
                    }
                        .into_any()
                }
            }}
        </Card>
        {change_dialog(page)}
        {suspend_dialog(page)}
        {passkey_reset::reset_dialog(page)}
        {passkey_reset::command_dialog(page)}
        <SignInPrompt open=page.sign_in_again/>
        {toast(page)}
    }
}

/// The cells of one person.
fn row(page: Page, member: Member) -> Vec<ViewFn> {
    let person = {
        let (called, initials) = (member.called(), member.initials());
        let email = member.name.is_some().then(|| member.email.clone());
        ViewFn::from(move || {
            view! {
                <Person name=called.clone() initials=initials.clone()/>
                {email.clone().map(|email| view! { <div class="people-sub">{email}</div> })}
            }
        })
    };
    let role = {
        let role = match &member.role {
            Some(key) => role_name(key),
            None => t("people.role.none"),
        };
        ViewFn::from(move || role.clone())
    };
    let status = {
        let status = member.status;
        let open = member.reset.clone();
        let mail = page.mail();
        ViewFn::from(move || {
            if let (Status::Active, Some(open)) = (status, &open) {
                return passkey_reset::status(open, mail);
            }
            let (text, kind) = match status {
                Status::Active => (t("people.status.active"), BadgeKind::Good),
                Status::Suspended => (t("people.status.suspended"), BadgeKind::Warning),
                Status::Removed => (t("people.status.removed"), BadgeKind::Outlined),
            };
            view! { <Badge text=text kind=kind/> }.into_any()
        })
    };
    let actions = ViewFn::from(move || {
        let member = member.clone();
        member.may_suspend.then(|| {
            let change = member.may_change.then(|| {
                let member = member.clone();
                view! {
                    <Button
                        label=t("people.change")
                        icon=Icon::UserCog
                        kind=ButtonKind::Quiet
                        small=true
                        capability=Capability::ManagePeople
                        on_press=move |()| page.start_changing(&member)
                    />
                }
            });
            view! {
                <div class="people-actions">
                    {change} {access_button(page, &member)} {passkey_reset::buttons(page, &member)}
                </div>
            }
        })
    });
    vec![person, role, status, actions]
}

/// The button that suspends an active person, or restores a suspended one.
fn access_button(page: Page, member: &Member) -> AnyView {
    let member = member.clone();
    match member.status {
        Status::Active => view! {
            <Button
                label=t("people.suspend")
                icon=Icon::Pause
                kind=ButtonKind::Quiet
                small=true
                capability=Capability::ManagePeople
                on_press=move |()| page.start_suspending(&member)
            />
        }
        .into_any(),
        Status::Suspended => {
            let id = member.id.clone();
            view! {
                <Button
                    label=t("people.restore")
                    icon=Icon::RotateCcw
                    kind=ButtonKind::Quiet
                    small=true
                    capability=Capability::ManagePeople
                    loading=Signal::derive(move || {
                        page.restoring.with(|restoring| restoring.as_ref() == Some(&id))
                    })
                    on_press=move |()| {
                        page.set_access(member.id.clone(), member.called(), Access::Restore)
                    }
                />
            }
            .into_any()
        }
        Status::Removed => ().into_any(),
    }
}

/// The dialog that asks to confirm a suspension.
fn suspend_dialog(page: Page) -> impl IntoView {
    let title = move || {
        let name = page
            .suspending
            .with(|chosen| chosen.as_ref().map(|chosen| chosen.name.clone()));
        t_with(
            "people.suspend.title",
            &[("name", &name.unwrap_or_default())],
        )
    };

    view! {
        <Dialog
            open=Signal::derive(move || page.suspending.with(Option::is_some))
            title=title
            text=t("people.suspend.text")
            confirm_label=t("people.suspend")
            cancel_label=t("people.cancel")
            on_confirm=move |()| page.suspend()
            on_cancel=move |()| page.suspending.set(None)
            loading=page.busy
            error=Signal::derive(move || page.wrong.get().map(t))
        />
    }
}

/// The dialog that changes a role, with what the chosen role can do.
fn change_dialog(page: Page) -> impl IntoView {
    let title = move || {
        let name = page
            .changing
            .with(|chosen| chosen.as_ref().map(|chosen| chosen.name.clone()));
        t_with(
            "people.change.title",
            &[("name", &name.unwrap_or_default())],
        )
    };
    let roles = move || {
        page.changing.with(|chosen| {
            chosen
                .as_ref()
                .map(|chosen| chosen.roles.clone())
                .unwrap_or_default()
        })
    };

    view! {
        <Dialog
            open=Signal::derive(move || page.changing.with(Option::is_some))
            title=title
            text=t("people.change.text")
            confirm_label=t("people.change.save")
            cancel_label=t("people.cancel")
            on_confirm=move |()| page.save()
            on_cancel=move |()| page.changing.set(None)
            loading=page.busy
            error=Signal::derive(move || page.wrong.get().map(t))
        >
            <div class="people-role">
                <Select
                    label=t("people.change.role")
                    options=Signal::derive(move || {
                        roles().iter().map(|key| role_name(key)).collect()
                    })
                    value=Signal::derive(move || Some(page.role.with(|key| role_name(key))))
                    on_change=move |name: String| {
                        if let Some(key) = roles().into_iter().find(|key| role_name(key) == name) {
                            page.role.set(key);
                        }
                    }
                />
                <p class="people-sub">{move || page.role.with(|key| t(role_texts(key).1))}</p>
            </div>
        </Dialog>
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
                                close_label=t("people.close")
                                on_close=move |()| page.said.set(None)
                            />
                        }
                    })
            }}
        </ToastStack>
    }
}
