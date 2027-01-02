//! An action that needs a recent sign in: what the server answers to it, and the prompt to sign in
//! again. See `docs/sign-in.md`.

use leptos::prelude::*;

use crate::{components::dialog::Dialog, i18n::t};

/// What became of an action of [`act`].
#[cfg(feature = "test-action")]
pub enum Outcome {
    Done,
    /// Refused until the person signs in again: show [`SignInPrompt`].
    SignInAgain,
    Failed,
}

/// Asks the server for the test action at `address`, which sends no body and gets none back.
/// Without a session, the browser leaves for the page that says so.
#[cfg(feature = "test-action")]
pub async fn act(address: &str) -> Outcome {
    use std::pin::pin;

    use futures::future::{select, Either};
    use gloo_timers::future::TimeoutFuture;

    use crate::sign_in;

    #[derive(serde::Deserialize)]
    struct Refused {
        reason: String,
    }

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
