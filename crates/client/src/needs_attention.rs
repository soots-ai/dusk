//! The entries of the overview about who runs the organization and about its invitations: no
//! second administrator, and invitations that have expired. The server counts and decides which
//! of them are for this person: this asks and shows. See `docs/invitations.md`.

use std::pin::pin;

use futures::future::{select, Either};
use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use serde::Deserialize;

use crate::{
    capability::{self, Capability},
    components::button::{Button, ButtonKind},
    i18n::{t, t_with},
    icons::Icon,
    page_states::Retry,
    sign_in,
};

const API: &str = "/api/needs-attention";
const INVITATIONS: &str = "/settings/invites";
/// Invitations with the dialog of a new one open for an administrator.
const INVITE_ADMINISTRATOR: &str = "/settings/invites?invite=administrator";

/// What the server says.
#[derive(Clone, Copy, Default, Deserialize, PartialEq)]
pub struct Found {
    pub second_administrator: Option<Second>,
    pub expired_invitations: u64,
}

impl Found {
    /// How many entries it makes.
    pub fn entries(self) -> usize {
        usize::from(self.second_administrator.is_some()) + usize::from(self.expired_invitations > 0)
    }
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Second {
    Missing,
    /// One is invited and has not joined.
    Invited,
}

/// What the overview has to say.
#[derive(Clone, Copy, PartialEq)]
pub enum Answer {
    /// The server has not answered yet, and it is this person's to ask.
    Asking,
    /// Also nothing for a person who may not invite.
    Known(Found),
    /// The server did not say.
    Unknown,
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

/// Asks the server. A person whose session has ended leaves the workspace.
async fn fetch() -> Answer {
    let answer = pin!(async {
        let Ok(response) = Request::get(API).send().await else {
            return Answer::Unknown;
        };
        if response.ok() {
            return response.json().await.map_or(Answer::Unknown, Answer::Known);
        }
        let refusal = response.json::<Refusal>().await;
        let reason = refusal.map(|refusal| refusal.reason).unwrap_or_default();
        if let Some(address) = sign_in::destination(response.status(), &reason) {
            // Fails only for an address that is none, which these are not.
            let _ = window().location().replace(address);
        }
        // Refused is an answer too: there is nothing for this person.
        match reason.as_str() {
            "not_allowed" => Answer::Known(Found::default()),
            _ => Answer::Unknown,
        }
    });
    match select(answer, TimeoutFuture::new(sign_in::LIMIT_MS)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Answer::Unknown,
    }
}

/// Only who can invite asks the server, and can ask again with the returned [`Retry`].
pub fn ask() -> (Signal<Answer>, Retry) {
    let allowed = capability::permitted(Some(Capability::InvitePerson));
    let answer = RwSignal::new(None::<Answer>);
    let busy = RwSignal::new(false);
    let run = Callback::new(move |()| {
        busy.set(true);
        spawn_local(async move {
            let found = fetch().await;
            // The page may be gone by now.
            let _ = busy.try_set(false);
            let _ = answer.try_set(Some(found));
        });
    });
    Effect::new(move |_| {
        if allowed.get() {
            answer.set(None);
            run.run(());
        }
    });
    let shown = Signal::derive(move || {
        answer.get().unwrap_or(match allowed.get() {
            true => Answer::Asking,
            false => Answer::Known(Found::default()),
        })
    });
    (shown, Retry { run, busy })
}

/// The item of the overview's list while there is one administrator. `open` is given the path
/// that deals with it.
pub fn second_item(second: Second, open: Callback<&'static str>) -> impl IntoView {
    let (title, description, button, kind, path) = match second {
        Second::Missing => (
            "overview.second.title",
            "overview.second.description",
            "overview.attention.open",
            ButtonKind::Outlined,
            INVITE_ADMINISTRATOR,
        ),
        Second::Invited => (
            "overview.second-invited.title",
            "overview.second-invited.description",
            "overview.second-invited.pending",
            ButtonKind::Quiet,
            INVITATIONS,
        ),
    };
    item(t(title), t(description), t(button), kind, path, open)
}

/// The item of the overview's list while `count` invitations have expired.
pub fn expired_item(count: u64, open: Callback<&'static str>) -> impl IntoView {
    let title = match count {
        1 => t("overview.expired.one"),
        count => t_with("overview.expired.many", &[("count", &count.to_string())]),
    };
    item(
        title,
        t("overview.expired.description"),
        t("overview.attention.open"),
        ButtonKind::Outlined,
        INVITATIONS,
        open,
    )
}

fn item(
    title: String,
    description: String,
    button: String,
    kind: ButtonKind,
    path: &'static str,
    open: Callback<&'static str>,
) -> impl IntoView {
    view! {
        <li>
            <div class="attention-text">
                {title}
                <span class="task-note">{description}</span>
            </div>
            <Button
                label=button
                icon=Icon::ArrowRight
                kind=kind
                small=true
                on_press=move |()| open.run(path)
            />
        </li>
    }
}
