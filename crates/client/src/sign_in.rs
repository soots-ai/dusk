//! The sign in page, the page after a session ended, and who is sent to them. The server decides:
//! the client holds no token and only asks. See `docs/sign-in.md`.

use std::pin::pin;

use futures::future::{select, Either};
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use serde::Deserialize;

use crate::{
    components::{
        banner::{Banner, MessageKind},
        button::Button,
    },
    i18n::t,
};

/// Where the sign in starts: the server sends the browser on to the identity provider.
const START: &str = "/api/sign-in";

/// A page for a person who is not signed in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Screen {
    SignIn,
    Revoked,
    Expired,
    Suspended,
}

/// The screen at the address `path` with the query `search`. `None`: a page of the workspace.
pub fn screen(path: &str, search: &str) -> Option<Screen> {
    match path {
        "/signin" => Some(Screen::SignIn),
        "/signed-out" => Some(
            search
                .trim_start_matches('?')
                .split('&')
                .find_map(|part| match part {
                    "reason=revoked" => Some(Screen::Revoked),
                    "reason=suspended" => Some(Screen::Suspended),
                    _ => None,
                })
                .unwrap_or(Screen::Expired),
        ),
        _ => None,
    }
}

/// The server's answer: who is signed in, or why the server gives no access.
#[derive(Deserialize)]
struct Reply {
    email: Option<String>,
    reason: Option<String>,
}

/// Where a refusal sends the browser. Only a clear "no" does.
fn destination(status: u16, reason: &str) -> Option<&'static str> {
    if status != 401 && status != 403 {
        return None;
    }
    match reason {
        "none" => Some("/signin"),
        "expired" => Some("/signed-out?reason=expired"),
        "revoked" => Some("/signed-out?reason=revoked"),
        "suspended" => Some("/signed-out?reason=suspended"),
        _ => None,
    }
}

/// How long the client waits for an answer: longer than the server takes to give up.
const LIMIT_MS: u32 = 15_000;

/// What the question about the session led to.
enum Answer {
    /// A person is signed in.
    SignedIn,
    /// Nobody is: the browser belongs at this address.
    Leave(&'static str),
    /// Nothing that says either.
    Unusable,
}

async fn ask_server() -> Answer {
    let Ok(response) = gloo_net::http::Request::get("/api/session").send().await else {
        return Answer::Unusable;
    };
    let Ok(body) = response.json::<Reply>().await else {
        return Answer::Unusable;
    };
    if response.status() == 200 && body.email.is_some() {
        return Answer::SignedIn;
    }
    body.reason
        .and_then(|reason| destination(response.status(), &reason))
        .map_or(Answer::Unusable, Answer::Leave)
}

/// The question about the session, as the pages see it.
#[derive(Clone, Copy)]
pub struct SessionCheck {
    /// The last question got no usable answer.
    unreachable: RwSignal<bool>,
    asking: RwSignal<bool>,
}

impl SessionCheck {
    /// Asks the server about the session and leaves the workspace when there is none. When the
    /// server cannot say, the workspace stays, without data.
    fn ask(self) {
        self.asking.set(true);
        spawn_local(async move {
            let answer = match select(pin!(ask_server()), TimeoutFuture::new(LIMIT_MS)).await {
                Either::Left((answer, _)) => answer,
                Either::Right(_) => Answer::Unusable,
            };
            self.asking.set(false);
            match answer {
                Answer::SignedIn => self.unreachable.set(false),
                Answer::Unusable => self.unreachable.set(true),
                // Back does not return to a workspace that would only send the person here
                // again. Fails only for an address that is none, which these are not.
                Answer::Leave(address) => {
                    let _ = window().location().replace(address);
                }
            }
        });
    }
}

/// Asks the server about the session, for the pages of the workspace.
pub fn require_session() -> SessionCheck {
    let check = SessionCheck {
        unreachable: RwSignal::new(false),
        asking: RwSignal::new(false),
    };
    check.ask();
    check
}

/// What a page says while the server cannot be reached, with the way to ask again.
#[component]
pub fn Unreachable() -> impl IntoView {
    let check: SessionCheck = expect_context();
    // A memo: another failed try leaves the button, and the focus on it, where they are.
    let hidden = Memo::new(move |_| !check.unreachable.get());

    view! {
        <Banner
            text=t("unreachable.title")
            kind=MessageKind::Error
            close_label=t("unreachable.retry")
            on_close=move |()| check.ask()
            loading=check.asking
            hidden=hidden
        />
    }
}

fn go(address: &str) {
    // Fails only for an address that is none, which these are not.
    let _ = window().location().assign(address);
}

#[component]
pub fn AuthScreen(screen: Screen) -> impl IntoView {
    let (title, text) = match screen {
        Screen::SignIn => ("sign-in.title", "sign-in.description"),
        Screen::Revoked => ("signed-out.revoked.title", "signed-out.revoked.description"),
        Screen::Expired => ("signed-out.expired.title", "signed-out.expired.description"),
        Screen::Suspended => (
            "signed-out.suspended.title",
            "signed-out.suspended.description",
        ),
    };
    let title = t(title);
    document().set_title(&title);
    let action = match screen {
        Screen::SignIn => Some((t("sign-in.action"), START)),
        Screen::Revoked | Screen::Expired => Some((t("signed-out.action"), "/signin")),
        Screen::Suspended => None,
    };
    let sign_in = screen == Screen::SignIn;

    view! {
        <div class="auth">
            <div class="auth-column">
                <div class="auth-logo" role="img" aria-label=t("app.name") data-test="auth-logo"></div>
                <div class="auth-card">
                    <h1 class="auth-title" data-test="auth-title">
                        {title}
                    </h1>
                    <p class="auth-text" data-mask=sign_in.then_some("")>
                        {t(text)}
                    </p>
                    {action
                        .map(|(label, address)| {
                            view! {
                                <Button
                                    label=label
                                    attr:data-test="auth-action"
                                    on_press=move |()| go(address)
                                />
                            }
                        })}
                    {sign_in.then(|| view! { <p class="auth-note">{t("sign-in.note")}</p> })}
                </div>
            </div>
        </div>
    }
}
