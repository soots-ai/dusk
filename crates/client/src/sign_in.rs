//! The sign in page, the page after a session ended, and who is sent to them. The server decides:
//! the client holds no token and only asks. See `docs/sign-in.md`.

use leptos::{prelude::*, task::spawn_local};
use serde::Deserialize;

use crate::{components::button::Button, i18n::t};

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

/// Why the server gives no access.
#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

/// Where the server's answer sends the browser. Only a clear "no" does: when the server cannot
/// check, the workspace stays, without data.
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

/// Asks the server about the session and leaves the workspace when there is none.
pub fn require_session() {
    spawn_local(async {
        let Ok(response) = gloo_net::http::Request::get("/api/session").send().await else {
            return;
        };
        let Ok(refusal) = response.json::<Refusal>().await else {
            return;
        };
        if let Some(address) = destination(response.status(), &refusal.reason) {
            // Back does not return to a workspace that would only send the person here again.
            // Fails only for an address that is none, which these are not.
            let _ = window().location().replace(address);
        }
    });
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

#[cfg(test)]
mod tests {
    use super::{destination, screen, Screen};

    #[test]
    fn only_a_clear_refusal_leaves_the_workspace() {
        assert_eq!(destination(401, "none"), Some("/signin"));
        assert_eq!(
            destination(403, "suspended"),
            Some("/signed-out?reason=suspended")
        );
        for (status, reason) in [(200, "none"), (503, "none"), (401, ""), (403, "else")] {
            assert_eq!(destination(status, reason), None, "{status} {reason}");
        }
    }

    #[test]
    fn each_address_has_its_screen() {
        for (path, search, expected) in [
            ("/", "", None),
            ("/tasks", "?reason=revoked", None),
            ("/signin", "", Some(Screen::SignIn)),
            ("/signed-out", "?reason=revoked", Some(Screen::Revoked)),
            ("/signed-out", "?reason=suspended", Some(Screen::Suspended)),
            ("/signed-out", "?reason=expired", Some(Screen::Expired)),
            ("/signed-out", "", Some(Screen::Expired)),
        ] {
            assert_eq!(screen(path, search), expected, "{path}{search}");
        }
    }
}
