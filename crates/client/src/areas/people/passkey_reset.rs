//! The reset of a person's lost passkeys, on the list of people: the button and its dialog, what
//! the row of a person who is enrolling again says, and the command for whoever runs the server
//! when there is no mail server. See `docs/sign-in.md`.

use gloo_net::http::Request;
use leptos::{prelude::*, task::spawn_local};
use serde::Deserialize;

use super::{
    super::invitations::{day_and_time, write_to_clipboard},
    send_within, Member, Page, Status, Trouble,
};
use crate::{
    capability::Capability,
    components::{
        badge::{Badge, BadgeKind},
        banner::{MessageKind, Notice},
        button::{Button, ButtonKind},
        dialog::Dialog,
    },
    i18n::{t, t_with},
    icons::Icon,
};

/// How long the page waits for a reset, in milliseconds: longer than the server takes at most.
const LIMIT_MS: u32 = 90_000;
/// How long a mailed link lasts, in milliseconds.
const LINK_MS: f64 = 30.0 * 60.0 * 1000.0;

/// A reset after which the person has not enrolled yet, as the server lists it.
#[derive(Clone, Deserialize)]
pub(super) struct Open {
    /// Until when the link is valid, in milliseconds since 1970. `None`: there is none.
    until: Option<f64>,
    expired: bool,
    /// What whoever runs the server does for the link.
    command: Option<String>,
}

#[derive(Deserialize)]
struct Done {
    command: Option<String>,
}

/// The person of the dialog that asks to confirm a reset.
#[derive(Clone)]
pub(super) struct Asking {
    id: String,
    name: String,
    email: String,
}

impl Asking {
    fn of(member: &Member) -> Self {
        Self {
            id: member.id.clone(),
            name: member.called(),
            email: member.email.clone(),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct State {
    pub(super) asking: RwSignal<Option<Asking>>,
    /// The id of the person whose link is being sent again.
    resending: RwSignal<Option<String>>,
    /// The command that the command dialog shows.
    command: RwSignal<Option<String>>,
    /// Whether the command was copied, once that was asked. The command dialog says it.
    copied: RwSignal<Option<bool>>,
}

impl State {
    pub(super) fn new() -> Self {
        Self {
            asking: RwSignal::new(None),
            resending: RwSignal::new(None),
            command: RwSignal::new(None),
            copied: RwSignal::new(None),
        }
    }
}

impl Page {
    /// Whether the link of a reset is mailed, as the list on screen says.
    pub(super) fn mail(self) -> bool {
        self.listed.with_untracked(|listed| {
            let listed = listed.as_ref().and_then(Option::as_ref);
            listed.is_some_and(|listed| listed.mail)
        })
    }

    /// Asks the server to reset the passkeys of `person`, or to send the link again.
    fn reset_passkeys(self, person: Asking, again: bool) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.wrong.set(None);
        self.said.set(None);
        if again {
            self.reset.resending.set(Some(person.id.clone()));
        }
        spawn_local(async move {
            let address = format!("/api/people/{}/passkey-reset", person.id);
            let answer = send_within(Request::post(&address).build(), LIMIT_MS).await;
            let done = match answer {
                Ok(response) => response.json::<Done>().await.map_err(|_| Trouble::Failed),
                Err(trouble) => Err(trouble),
            };
            // The page may be gone by now.
            if self.busy.try_get_untracked().is_none() {
                return;
            }
            self.busy.set(false);
            self.reset.resending.set(None);
            let in_dialog = self.reset.asking.with_untracked(|asking| {
                asking.as_ref().is_some_and(|asking| asking.id == person.id)
            });
            match done {
                Ok(done) => self.was_reset(&person, done.command, again),
                // The row now says that the person is enrolling again.
                Err(trouble @ Trouble::Unfinished) => {
                    self.reset.asking.set(None);
                    self.refused(false, trouble.text(), trouble);
                }
                Err(trouble) => self.refused(in_dialog, trouble.text(), trouble),
            }
        });
    }

    fn was_reset(self, person: &Asking, command: Option<String>, again: bool) {
        self.reset.asking.set(None);
        let open = Open {
            until: command.is_none().then(|| js_sys::Date::now() + LINK_MS),
            expired: false,
            command: command.clone(),
        };
        self.update(&person.id, |member| member.reset = Some(open));
        match command {
            Some(command) => self.reset.command.set(Some(command)),
            None if again => {
                let said = t_with("people.reset.resent", &[("name", &person.name)]);
                self.say(MessageKind::Info, said);
            }
            None => {
                let said = t_with("people.reset.done", &[("value", &person.email)]);
                self.say(MessageKind::Info, said);
            }
        }
        self.reload();
    }

    fn copy_command(self) {
        let Some(command) = self.reset.command.get_untracked() else {
            return;
        };
        // Said anew each time.
        self.reset.copied.set(None);
        spawn_local(async move {
            let copied = write_to_clipboard(&command).await;
            // The dialog may be closed by now.
            let open = self.reset.command.try_get_untracked().flatten();
            if open.is_some_and(|open| open == command) {
                self.reset.copied.set(Some(copied));
            }
        });
    }
}

/// What the status column says of a person who is enrolling again.
pub(super) fn status(open: &Open, mail: bool) -> AnyView {
    let link = match (mail, open.until) {
        (false, _) => t("people.reset.not-issued"),
        (true, None) => t("people.reset.not-sent"),
        (true, Some(until)) => {
            let key = match open.expired {
                true => "people.reset.expired",
                false => "people.reset.valid-until",
            };
            t_with(key, &[("date", &day_and_time(until))])
        }
    };
    view! {
        <Badge text=t("people.reset.status") kind=BadgeKind::Warning/>
        <div class="people-sub">{link}</div>
    }
    .into_any()
}

/// The buttons of a reset on the row of `member`.
pub(super) fn buttons(page: Page, member: &Member) -> impl IntoView {
    if !matches!(member.status, Status::Active) {
        return None;
    }
    let open = member.reset.as_ref();
    let stale = open.is_some_and(|open| open.expired || open.until.is_none());
    let resend = (member.may_reset && stale && page.mail()).then(|| {
        let person = Asking::of(member);
        let id = person.id.clone();
        view! {
            <Button
                label=t("people.reset.resend")
                icon=Icon::Send
                kind=ButtonKind::Outlined
                small=true
                capability=Capability::ManagePeople
                loading=Signal::derive(move || {
                    page.reset.resending.with(|resending| resending.as_ref() == Some(&id))
                })
                on_press=move |()| page.reset_passkeys(person.clone(), true)
            />
        }
    });
    let show = open.and_then(|open| open.command.clone()).map(|command| {
        view! {
            <Button
                label=t("people.reset.show-command")
                icon=Icon::Terminal
                kind=ButtonKind::Outlined
                small=true
                capability=Capability::ManagePeople
                on_press=move |()| page.reset.command.set(Some(command.clone()))
            />
        }
    });
    let reset = (member.may_reset && open.is_none()).then(|| {
        let person = Asking::of(member);
        view! {
            <Button
                label=t("people.reset.button")
                icon=Icon::KeyRound
                kind=ButtonKind::Quiet
                small=true
                capability=Capability::ManagePeople
                on_press=move |()| {
                    page.wrong.set(None);
                    page.reset.asking.set(Some(person.clone()));
                }
            />
        }
    });
    Some(view! { {resend} {show} {reset} })
}

/// The dialog that asks to confirm a reset.
pub(super) fn reset_dialog(page: Page) -> impl IntoView {
    let asked = move || {
        page.reset.asking.with(|asking| {
            let asking = asking.as_ref();
            asking
                .map(|asking| (asking.name.clone(), asking.email.clone()))
                .unwrap_or_default()
        })
    };
    let title = move || t_with("people.reset.title", &[("name", &asked().0)]);
    let text = move || {
        let (name, email) = asked();
        let key = match page.mail() {
            true => "people.reset.text-mail",
            false => "people.reset.text-command",
        };
        t_with(key, &[("name", &name), ("value", &email)])
    };
    let confirm = move || match page.mail() {
        true => t("people.reset.send"),
        false => t("people.reset.create"),
    };

    view! {
        <Dialog
            open=Signal::derive(move || page.reset.asking.with(Option::is_some))
            title=title
            text=text
            confirm_label=confirm
            cancel_label=t("people.cancel")
            on_confirm=move |()| {
                if let Some(person) = page.reset.asking.get_untracked() {
                    page.reset_passkeys(person, false);
                }
            }
            on_cancel=move |()| page.reset.asking.set(None)
            loading=page.busy
            error=Signal::derive(move || page.wrong.get().map(t))
        />
    }
}

/// The dialog with the command for whoever runs the server.
pub(super) fn command_dialog(page: Page) -> impl IntoView {
    let close = move |()| {
        page.reset.command.set(None);
        page.reset.copied.set(None);
    };
    let copied = move || match page.reset.copied.get() {
        Some(true) => t("people.reset.command.copied"),
        Some(false) => t("people.reset.command.not-copied"),
        None => String::new(),
    };

    view! {
        <Dialog
            open=Signal::derive(move || page.reset.command.with(Option::is_some))
            title=t("people.reset.command.title")
            text=t("people.reset.command.text")
            confirm_label=t("people.reset.command.done")
            cancel_label=t("people.close")
            confirm_only=true
            on_confirm=close
            on_cancel=close
        >
            <div class="invitation-command">
                <code>{move || page.reset.command.get()}</code>
                <Button
                    label=t("people.reset.command.copy")
                    icon=Icon::Copy
                    kind=ButtonKind::Outlined
                    small=true
                    on_press=move |()| page.copy_command()
                />
            </div>
            // Here and not in a toast: the page behind an open dialog cannot be reached.
            <Notice text=copied/>
        </Dialog>
    }
}
