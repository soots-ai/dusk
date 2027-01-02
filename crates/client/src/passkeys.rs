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
    page_states::{PageStates, Retry, State},
    sign_in::{self, SessionCheck, LIMIT_MS},
};

/// The identity provider's page of the person's own account, on this server.
const ACCOUNT_PAGE: &str = "/auth/v1/account";

/// How many passkeys the person has, as far as the client knows.
#[derive(Clone, Copy, PartialEq)]
pub enum Count {
    /// No answer yet.
    Asking,
    /// The server could not say.
    Unknown,
    /// The server did not answer.
    Failed,
    Known(u32),
}

#[derive(Deserialize)]
struct Reply {
    count: Option<u32>,
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

async fn ask_server() -> Count {
    let Ok(response) = gloo_net::http::Request::get("/api/passkeys").send().await else {
        return Count::Failed;
    };
    if response.status() != 200 {
        let refusal = response.json::<Refusal>().await;
        let reason = refusal.map(|refusal| refusal.reason).unwrap_or_default();
        if let Some(address) = sign_in::destination(response.status(), &reason) {
            // Fails only for an address that is none, which these are not.
            let _ = window().location().replace(address);
        }
        // Refused is an answer too: asking again would not change it.
        return match reason.as_str() {
            "not_allowed" => Count::Unknown,
            _ => Count::Failed,
        };
    }
    match response.json::<Reply>().await {
        Ok(reply) => reply.count.map_or(Count::Unknown, Count::Known),
        Err(_) => Count::Failed,
    }
}

/// The number of passkeys, asked now and again each time the person returns to the page, and with
/// the returned [`Retry`].
pub fn count() -> (ReadSignal<Count>, Retry) {
    let (count, set_count) = signal(Count::Asking);
    let busy = RwSignal::new(false);
    // Only the answer to the newest question counts.
    let newest = StoredValue::new(0_u32);
    let ask = move || {
        let Some(question) = newest.try_update_value(|newest| {
            *newest = newest.wrapping_add(1);
            *newest
        }) else {
            return;
        };
        let _ = busy.try_set(true);
        spawn_local(async move {
            let answer = match select(pin!(ask_server()), TimeoutFuture::new(LIMIT_MS)).await {
                Either::Left((answer, _)) => answer,
                Either::Right(_) => Count::Failed,
            };
            // Nothing happens when what asked has left the screen.
            if newest.try_get_value() == Some(question) {
                let _ = busy.try_set(false);
                set_count.try_set(answer);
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
            // What failed then is on its way again.
            if count.get_untracked() == Count::Failed {
                set_count.set(Count::Asking);
            }
            ask();
        }
        now
    });

    let run = Callback::new(move |()| ask());
    (count, Retry { run, busy })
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
    let (count, retry) = count();
    let state = Signal::derive(move || match count.get() {
        Count::Asking => State::Loading,
        Count::Failed => State::Failed,
        Count::Unknown | Count::Known(_) => State::Ready,
    });
    let value = move || match count.get() {
        Count::Known(count) => count.to_string(),
        _ => t("passkeys.unknown"),
    };

    view! {
        <div class="account-row">
            <b>{t("passkeys.label")}</b>
            <div>
                <PageStates
                    state=state
                    on_retry=retry.run
                    retrying=retry.busy
                    children=ChildrenFn::to_children(move || {
                        view! { <span data-test="passkey-count">{value}</span> }
                    })
                />
                <AddPasskey kind=ButtonKind::Quiet/>
            </div>
        </div>
    }
}
