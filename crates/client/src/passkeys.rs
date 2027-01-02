//! The person's passkeys: the entry on the overview to add a backup, and the row in the
//! account. The identity provider says how many there are, and new ones are added on its account
//! page: Dusk registers none itself. See `docs/sign-in.md`.

use std::pin::pin;

use futures::future::{select, Either};
use gloo_timers::future::TimeoutFuture;
use leptos::{ev, prelude::*, task::spawn_local};
use serde::Deserialize;

use crate::{
    components::button::{Button, ButtonKind},
    i18n::t,
    icons::Icon,
    sign_in::{SessionCheck, LIMIT_MS},
};

/// The identity provider's page of the person's own account, on this server.
const ACCOUNT_PAGE: &str = "/auth/v1/account";

/// How many passkeys the person has, as far as the client knows.
#[derive(Clone, Copy, PartialEq)]
enum Count {
    /// No answer yet.
    Asking,
    /// The server could not say.
    Unknown,
    Known(u32),
}

#[derive(Deserialize)]
struct Reply {
    count: Option<u32>,
}

async fn ask_server() -> Option<u32> {
    let response = gloo_net::http::Request::get("/api/passkeys")
        .send()
        .await
        .ok()?;
    if response.status() != 200 {
        return None;
    }
    response.json::<Reply>().await.ok()?.count
}

/// The number of passkeys, asked now and again each time the person returns to the page.
fn count() -> ReadSignal<Count> {
    let (count, set_count) = signal(Count::Asking);
    // Only the answer to the newest question counts.
    let newest = StoredValue::new(0_u32);
    let ask = move || {
        let Some(question) = newest.try_update_value(|newest| {
            *newest = newest.wrapping_add(1);
            *newest
        }) else {
            return;
        };
        spawn_local(async move {
            let answer = match select(pin!(ask_server()), TimeoutFuture::new(LIMIT_MS)).await {
                Either::Left((answer, _)) => answer,
                Either::Right(_) => None,
            };
            // Nothing happens when what asked has left the screen.
            if newest.try_get_value() == Some(question) {
                set_count.try_set(answer.map_or(Count::Unknown, Count::Known));
            }
        });
    };
    ask();

    // A page that the browser kept for Back gets no new load.
    let restored = window_event_listener(ev::pageshow, move |event| {
        if event.persisted() {
            ask();
        }
    });
    // Neither does a tab that the person comes back to.
    let shown = window_event_listener(ev::visibilitychange, move |_| {
        if !document().hidden() {
            ask();
        }
    });
    on_cleanup(move || {
        restored.remove();
        shown.remove();
    });

    // Once the server can be reached again.
    let unreachable = expect_context::<SessionCheck>().unreachable();
    Effect::new(move |before: Option<bool>| {
        let now = unreachable.get();
        if before == Some(true) && !now {
            ask();
        }
        now
    });

    count
}

/// The way to the page where a passkey is added. Back returns from there.
#[component]
fn AddPasskey(kind: ButtonKind) -> impl IntoView {
    view! {
        <Button
            label=t("passkeys.add")
            icon=Icon::KeyRound
            kind=kind
            small=true
            on_press=move |()| {
                // Fails only for an address that is none, which this is not.
                let _ = window().location().assign(ACCOUNT_PAGE);
            }
        />
    }
}

/// Whether the person has one passkey, which the overview asks them to change.
pub fn needs_backup() -> Memo<bool> {
    let count = count();
    Memo::new(move |_| count.get() == Count::Known(1))
}

/// The entry of the overview's card that asks for a second passkey. It cannot be dismissed.
#[component]
pub fn BackupEntry() -> impl IntoView {
    view! {
        <li>
            <div class="attention-text">
                {t("passkeys.backup.title")}
                <span class="task-note">{t("passkeys.backup.text")}</span>
            </div>
            <AddPasskey kind=ButtonKind::Outlined/>
        </li>
    }
}

/// How many passkeys the person has, with the way to add one.
#[component]
pub fn Passkeys() -> impl IntoView {
    let count = count();
    let value = move || match count.get() {
        Count::Asking => String::new(),
        Count::Unknown => t("passkeys.unknown"),
        Count::Known(count) => count.to_string(),
    };

    view! {
        <div class="passkeys">
            <b>{t("passkeys.label")}</b>
            <div>
                <span data-test="passkey-count">{value}</span>
                <AddPasskey kind=ButtonKind::Quiet/>
            </div>
        </div>
    }
}
