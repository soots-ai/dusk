//! The page at `/test-action`, whose action asks for a recent sign in. There only with the Cargo
//! feature `test-action`.

use leptos::prelude::IntoView;
use leptos_router::path;

use super::{route, Area};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/test_action/en.json"),
        include_str!("../../locales/test_action/nl.json"),
    ],
    pages: || vec![route(path!("/test-action"), page)],
    ..Area::EMPTY
};

#[cfg(feature = "test-action")]
fn page() -> impl IntoView {
    use leptos::prelude::view;

    view! {
        <crate::Page title=crate::i18n::t("test-action.title")/>
        <TestAction/>
    }
}

/// Without the feature the address is like any other unknown one.
#[cfg(not(feature = "test-action"))]
fn page() -> impl IntoView {
    crate::not_found()
}

#[cfg(feature = "test-action")]
#[leptos::component]
fn TestAction() -> impl IntoView {
    use leptos::{prelude::*, task::spawn_local};

    use crate::{
        components::{banner::Notice, button::Button, card::Card},
        i18n::t,
        recent_sign_in::{self, Outcome, SignInPrompt},
    };

    let running = RwSignal::new(false);
    let prompt = RwSignal::new(false);
    // The key of the text that says how the last run ended.
    let ended = RwSignal::new(None);
    let run = move || {
        running.set(true);
        ended.set(None);
        prompt.set(false);
        spawn_local(async move {
            match recent_sign_in::act("/api/test-action").await {
                Outcome::Done => ended.set(Some("test-action.accepted")),
                Outcome::SignInAgain => prompt.set(true),
                Outcome::Failed => ended.set(Some("test-action.failed")),
            }
            running.set(false);
        });
    };

    view! {
        <Card title=t("test-action.title")>
            <Button
                label=t("test-action.run")
                loading=running
                on_press=move |()| run()
                attr:data-test="test-action-run"
            />
            {move || ended.get().map(|key| view! { <Notice text=t(key)/> })}
        </Card>
        <SignInPrompt open=prompt/>
    }
}
