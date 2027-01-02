//! The sign in page, the page after a session ended, and who is sent to them. The server decides:
//! the client holds no token and only asks. See `docs/sign-in.md`.

use std::pin::pin;

use futures::future::{select, Either};
use gloo_timers::future::TimeoutFuture;
use leptos::{ev, prelude::*, task::spawn_local};
use serde::Deserialize;

use crate::{
    capability::Capabilities,
    components::{
        banner::{Banner, MessageKind, Notice},
        button::Button,
        loading::Loading,
    },
    i18n::{self, t, Language},
};

/// Where the sign in starts: the server sends the browser on to the identity provider.
const START: &str = "/api/sign-in";
/// The sign in page as a person sees it who just signed out.
const SIGNED_OUT: &str = "/signin?signed-out";

/// A page for a person who is not signed in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Screen {
    SignIn,
    /// The sign in page, saying that the person signed out.
    SignedOut,
    Revoked,
    Expired,
    Suspended,
}

/// The screen at the address `path` with the query `search`. `None`: a page of the workspace.
pub fn screen(path: &str, search: &str) -> Option<Screen> {
    match path {
        "/signin" => Some(
            if search
                .trim_start_matches('?')
                .split('&')
                .any(|part| part == "signed-out")
            {
                Screen::SignedOut
            } else {
                Screen::SignIn
            },
        ),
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
    id: Option<String>,
    email: Option<String>,
    reason: Option<String>,
    /// The language the signed in person chose, if any.
    language: Option<String>,
    /// What the signed in person may do.
    #[serde(default)]
    capabilities: Vec<String>,
}

/// Where a refusal sends the browser. Only a clear "no" does.
pub fn destination(status: u16, reason: &str) -> Option<&'static str> {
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
pub const LIMIT_MS: u32 = 15_000;

/// What the question about the session led to.
enum Answer {
    /// The person with this id is signed in, has these capabilities and chose this language.
    SignedIn(Option<String>, Vec<String>, Option<Language>),
    /// Nobody is: the browser belongs at this address.
    Leave(&'static str),
    /// Nothing that says either.
    Unusable,
}

async fn ask_server() -> Answer {
    // The limit cancels the request. The browser holds the next request for this address behind
    // one that is left open, so that asking again would not get through.
    let limit = web_sys::AbortSignal::timeout_with_u32(LIMIT_MS);
    let request = gloo_net::http::Request::get("/api/session").abort_signal(Some(&limit));
    let Ok(response) = request.send().await else {
        return Answer::Unusable;
    };
    let Ok(body) = response.json::<Reply>().await else {
        return Answer::Unusable;
    };
    if response.status() == 200 && body.email.is_some() {
        let language = body.language.as_deref().and_then(Language::from_code);
        return Answer::SignedIn(body.id, body.capabilities, language);
    }
    body.reason
        .and_then(|reason| destination(response.status(), &reason))
        .map_or(Answer::Unusable, Answer::Leave)
}

/// The question about the session, as the pages see it.
#[derive(Clone, Copy)]
pub struct SessionCheck {
    /// The server has said who the person is, or could not: the workspace may be drawn. It stays
    /// so when a later question goes otherwise.
    open: RwSignal<bool>,
    /// The last question got no usable answer.
    unreachable: RwSignal<bool>,
    asking: RwSignal<bool>,
    /// Without an answer until the server has said what the person may do.
    capabilities: Capabilities,
    /// The id of the signed in person, once the server has said it.
    person: RwSignal<Option<String>>,
    /// The language of the page.
    language: RwSignal<Language>,
    /// The person's own choice of language, which may be none. `None`: the server has not said.
    choice: RwSignal<Option<Option<Language>>>,
}

impl SessionCheck {
    /// What the server says the person may do.
    pub fn capabilities(self) -> Capabilities {
        self.capabilities
    }

    /// Whether the last question got no usable answer.
    pub fn unreachable(self) -> ReadSignal<bool> {
        self.unreachable.read_only()
    }

    pub fn person(self) -> Signal<Option<String>> {
        self.person.into()
    }

    /// The language of the page: what is drawn is drawn again when it changes.
    pub fn language(self) -> ReadSignal<Language> {
        self.language.read_only()
    }

    /// The person's own choice of language, once the server has said it.
    pub fn choice(self) -> Signal<Option<Option<Language>>> {
        self.choice.into()
    }

    /// Takes the person's choice: the page is in it, or else in the default.
    pub fn chose(self, choice: Option<Language>) {
        self.choice.set(Some(choice));
        i18n::remember(choice);
        let language = choice.unwrap_or_else(i18n::default_language);
        if language != self.language.get_untracked() {
            i18n::show(language);
            self.language.set(language);
        }
    }

    /// Asks the server about the session and leaves for another page when there is none. When the
    /// server cannot say, the workspace shows, without data.
    fn ask(self) {
        self.asking.set(true);
        spawn_local(async move {
            let answer = ask_server().await;
            self.asking.set(false);
            match answer {
                Answer::SignedIn(person, held, language) => {
                    self.person.set(person);
                    self.capabilities.answered(Some(&held));
                    self.unreachable.set(false);
                    self.chose(language);
                    // Last: the workspace is drawn once, with all of the answer.
                    self.open.set(true);
                }
                // What the person may do is not known any more: only what takes nothing shows.
                Answer::Unusable => {
                    self.capabilities.answered(None);
                    self.unreachable.set(true);
                    self.open.set(true);
                }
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
        open: RwSignal::new(false),
        unreachable: RwSignal::new(false),
        asking: RwSignal::new(false),
        capabilities: Capabilities::new(),
        person: RwSignal::new(None),
        language: RwSignal::new(i18n::current()),
        choice: RwSignal::new(None),
    };
    check.ask();
    // A page that the browser kept for Back shows what it showed then: ask again.
    window_event_listener(ev::pageshow, move |event| {
        if event.persisted() {
            check.ask();
        }
    });
    check
}

/// Asks the server to end the session, and then leaves for the sign in page, which says so.
/// `false`: the server did not confirm it, so the person may still be signed in.
pub async fn sign_out() -> bool {
    let request = pin!(gloo_net::http::Request::post("/api/sign-out").send());
    let confirmed = matches!(
        select(request, TimeoutFuture::new(LIMIT_MS)).await,
        Either::Left((Ok(response), _)) if response.status() == 204
    );
    if confirmed {
        // Back does not return to the page that was signed out. Fails only for an address that
        // is none, which this is not.
        let _ = window().location().replace(SIGNED_OUT);
    }
    confirmed
}

/// The workspace, once the server has said who the person is or could not say. Until then, and
/// for a person who is sent elsewhere, the page only says that it is loading.
#[component]
pub fn WhenAnswered(children: ChildrenFn) -> impl IntoView {
    let check: SessionCheck = expect_context();

    view! {
        <Show when=move || check.open.get() fallback=|| view! { <Loading text=t("state.loading")/> }>
            {children()}
        </Show>
    }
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

#[component]
pub fn AuthScreen(screen: Screen) -> impl IntoView {
    // Nobody is known here, so no person's language counts.
    i18n::forget();
    let (title, text) = match screen {
        Screen::SignIn | Screen::SignedOut => ("sign-in.title", "sign-in.description"),
        Screen::Revoked => ("signed-out.revoked.title", "signed-out.revoked.description"),
        Screen::Expired => ("signed-out.expired.title", "signed-out.expired.description"),
        Screen::Suspended => (
            "signed-out.suspended.title",
            "signed-out.suspended.description",
        ),
    };
    let title = t(title);
    document().set_title(&title);
    // The text of the button, which starts the sign in.
    let action = match screen {
        Screen::SignIn | Screen::SignedOut => Some(t("sign-in.action")),
        Screen::Revoked | Screen::Expired => Some(t("signed-out.action")),
        Screen::Suspended => None,
    };
    let sign_in = matches!(screen, Screen::SignIn | Screen::SignedOut);

    view! {
        <div class="auth">
            <div class="auth-column">
                <div class="auth-logo" role="img" aria-label=t("app.name") data-test="auth-logo"></div>
                <div class="auth-card">
                    {(screen == Screen::SignedOut)
                        .then(|| {
                            view! {
                                <Notice text=t("sign-in.signed-out")/>
                            }
                        })}
                    <h1 class="auth-title" data-test="auth-title">
                        {title}
                    </h1>
                    <p class="auth-text" data-mask=sign_in.then_some("")>
                        {t(text)}
                    </p>
                    {action
                        .map(|label| {
                            view! {
                                <Button
                                    label=label
                                    attr:data-test="auth-action"
                                    on_press=|()| {
                                        // Fails only for an address that is none, which this is not.
                                        let _ = window().location().assign(START);
                                    }
                                />
                            }
                        })}
                    {sign_in.then(|| view! { <p class="auth-note">{t("sign-in.note")}</p> })}
                </div>
            </div>
        </div>
    }
}
