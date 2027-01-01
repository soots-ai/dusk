//! An action that needs a recent sign in: what the server answers to it, and the prompt to sign in
//! again. Only the test action asks for one so far, so this is built with it. See
//! `docs/sign-in.md`.

use std::pin::pin;

use futures::future::{select, Either};
use gloo_timers::future::TimeoutFuture;
use leptos::prelude::*;
use serde::Deserialize;

use crate::{components::dialog::Dialog, i18n::t, sign_in};

/// What became of an action.
pub enum Outcome {
    Done,
    /// Refused until the person signs in again: show [`SignInPrompt`].
    SignInAgain,
    Failed,
}

#[derive(Deserialize)]
struct Refused {
    reason: String,
}

/// Asks the server for the action at `address`. Without a session, the browser leaves for the
/// page that says so.
pub async fn act(address: &str) -> Outcome {
    let request = pin!(gloo_net::http::Request::post(address).send());
    let limit = TimeoutFuture::new(sign_in::LIMIT_MS);
    let Either::Left((Ok(response), _)) = select(request, limit).await else {
        return Outcome::Failed;
    };
    let status = response.status();
    if status == 200 {
        return Outcome::Done;
    }
    let Ok(refused) = response.json::<Refused>().await else {
        return Outcome::Failed;
    };
    if status == 403 && refused.reason == "sign_in_not_recent" {
        return Outcome::SignInAgain;
    }
    if let Some(address) = sign_in::destination(status, &refused.reason) {
        // Fails only for an address that is none, which these are not.
        let _ = window().location().replace(address);
    }
    Outcome::Failed
}

/// Sends the browser to the identity provider, which brings it back to the page on screen.
fn sign_in_again() {
    let location = window().location();
    // Fails only outside a page, where nothing runs this.
    let path = location.pathname().unwrap_or_default();
    let page = path + &location.search().unwrap_or_default();
    let page = String::from(js_sys::encode_uri_component(&page));
    // Fails only for an address that is none, which this is not.
    let _ = location.assign(&format!("/api/sign-in?again={page}"));
}

/// Asks the person to sign in again, while `open` holds.
#[component]
pub fn SignInPrompt(open: RwSignal<bool>) -> impl IntoView {
    view! {
        <Dialog
            open=open
            title=t("recent-sign-in.title")
            text=t("recent-sign-in.text")
            confirm_label=t("recent-sign-in.action")
            cancel_label=t("recent-sign-in.cancel")
            on_confirm=move |()| sign_in_again()
            on_cancel=move |()| open.set(false)
        />
    }
}
