//! The person's own language, in Settings, Language. It is stored with the person. See
//! `docs/languages.md`.

use std::pin::pin;

use futures::future::{select, Either};
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use serde::Serialize;

use crate::{
    components::{
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        card::Card,
    },
    default_language,
    i18n::{self, t, t_with, Language},
    icons::Icon,
    sign_in::{self, SessionCheck},
};

#[derive(Serialize)]
struct Change {
    /// `None`: the organization's default.
    language: Option<&'static str>,
}

/// Asks the server to keep `choice`. `false`: it did not confirm it.
async fn save(choice: Option<Language>) -> bool {
    let change = Change {
        language: choice.map(Language::code),
    };
    let Ok(request) = gloo_net::http::Request::post("/api/account/language").json(&change) else {
        return false;
    };
    let request = pin!(request.send());
    let answer = select(request, TimeoutFuture::new(sign_in::LIMIT_MS)).await;
    matches!(answer, Either::Left((Ok(response), _)) if response.status() == 204)
}

#[component]
pub fn OwnLanguage() -> impl IntoView {
    let session: SessionCheck = expect_context();
    let saving = RwSignal::new(false);
    // The choice that the server did not confirm.
    let failed = RwSignal::new(None::<Option<Language>>);
    let choose = move |choice: Option<Language>| {
        if saving.get_untracked() {
            return;
        }
        saving.set(true);
        failed.set(None);
        spawn_local(async move {
            let saved = save(choice).await;
            // A new language draws the page again, so nothing of this card may be left.
            saving.try_set(false);
            if saved {
                session.chose(choice);
            } else {
                failed.try_set(Some(choice));
            }
        });
    };

    let button = move |choice: Option<Language>| {
        let marked = Memo::new(move |_| session.choice().get() == Some(choice));
        let (label, icon) = match choice {
            Some(language) => (default_language::name(language), None),
            None => {
                let default = default_language::name(i18n::default_language());
                let label = t_with("settings.language.default", &[("name", &default)]);
                (label, Some(Icon::Building))
            }
        };
        let kind = Signal::derive(move || {
            if marked.get() {
                ButtonKind::Filled
            } else {
                ButtonKind::Quiet
            }
        });
        // Made once, so that it keeps the focus when it is chosen.
        view! {
            <Button
                label=label
                icon=icon
                kind=kind
                attr:aria-pressed=move || marked.get().to_string()
                loading=saving
                on_press=move |()| choose(choice)
            />
        }
    };
    let hidden = Memo::new(move |_| failed.get().is_none());

    view! {
        <Card
            title=t("settings.language.title")
            description=Some(t("settings.language.description"))
        >
            <div class="choices" role="group" aria-label=t("settings.language.title")>
                {button(None)}
                {button(Some(Language::English))}
                {button(Some(Language::Dutch))}
            </div>
            <Banner
                text=t("settings.language.failed")
                kind=MessageKind::Error
                close_label=t("settings.language.retry")
                on_close=move |()| {
                    if let Some(choice) = failed.get_untracked() {
                        choose(choice);
                    }
                }
                loading=saving
                hidden=hidden
            />
        </Card>
    }
}
