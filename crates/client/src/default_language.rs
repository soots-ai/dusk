//! The organization's default language, in Settings, Organization, at `/settings/organization`.
//! A person with `manage_security` chooses it here; anyone else who opens the section reads it.
//! See `docs/languages.md`.

use std::pin::pin;

use futures::future::{select, Either};
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use serde::Serialize;

use crate::{
    capability::{self, Capability},
    components::{
        badge::{Badge, BadgeKind},
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        toast::{Toast, ToastStack},
    },
    i18n::{self, t, t_with, Language},
    sign_in,
};

/// What there is to choose from, in the order of the buttons, each with the key of its name.
const LANGUAGES: [(Language, &str); 2] = [
    (Language::English, "default-language.en"),
    (Language::Dutch, "default-language.nl"),
];

/// The key of the text that confirms a saved choice. The code of the choice waits under it, too,
/// for the page that the reload brings.
const SAVED: &str = "default-language.saved";
/// How long the confirmation stays, in milliseconds.
const CONFIRMED_MS: u32 = 2_600;

#[derive(Serialize)]
struct Change {
    language: &'static str,
}

/// Asks the server to make `language` the default. `false`: it did not confirm it.
async fn save(language: Language) -> bool {
    let change = Change {
        language: language.code(),
    };
    let Ok(request) = gloo_net::http::Request::post("/api/default-language").json(&change) else {
        return false;
    };
    let request = pin!(request.send());
    let answer = select(request, TimeoutFuture::new(sign_in::LIMIT_MS)).await;
    matches!(answer, Either::Left((Ok(response), _)) if response.status() == 204)
}

/// Keeps for after the reload that `language` was saved. Without storage nothing confirms it.
fn keep_confirmation(language: Language) {
    if let Ok(Some(storage)) = window().session_storage() {
        let _ = storage.set_item(SAVED, language.code());
    }
}

/// The language that was saved just before this page was loaded, asked for once.
fn take_confirmation() -> Option<Language> {
    let storage = window().session_storage().ok().flatten()?;
    let code = storage.get_item(SAVED).ok().flatten()?;
    let _ = storage.remove_item(SAVED);
    LANGUAGES
        .into_iter()
        .map(|(language, _)| language)
        .find(|language| language.code() == code)
}

/// The name of `language`, which is the same in every language.
pub fn name(language: Language) -> String {
    let named = LANGUAGES.into_iter().find(|(other, _)| *other == language);
    named.map(|(_, key)| t(key)).unwrap_or_default()
}

/// Says for a moment that the default language was saved, when it just was.
fn confirmation() -> impl IntoView {
    let saved = RwSignal::new(take_confirmation());
    if saved.get_untracked().is_some() {
        spawn_local(async move {
            TimeoutFuture::new(CONFIRMED_MS).await;
            // Nothing is there any more when the person left the page in the meantime.
            let _ = saved.try_set(None);
        });
    }
    let text = move || {
        let language = saved.get().map(name).unwrap_or_default();
        t_with(SAVED, &[("name", &language)])
    };
    let quiet = Memo::new(move |_| saved.get().is_none());

    view! {
        <ToastStack>
            <Toast
                text=text
                close_label=t("default-language.close")
                on_close=move |()| saved.set(None)
                hidden=quiet
            />
        </ToastStack>
    }
}

#[component]
pub fn DefaultLanguage() -> impl IntoView {
    let current = i18n::default_language();
    let may_change = capability::permitted(Some(Capability::ManageSecurity));
    let saving = RwSignal::new(false);
    // The choice that the server did not confirm.
    let failed = RwSignal::new(None::<Language>);
    let choose = move |language: Language| {
        if saving.get_untracked() {
            return;
        }
        saving.set(true);
        spawn_local(async move {
            if save(language).await {
                keep_confirmation(language);
                // The server now serves the page in the new default, which can change every
                // text on it. Fails only outside a page, where nothing runs this.
                let _ = window().location().reload();
            } else {
                saving.set(false);
                failed.set(Some(language));
            }
        });
    };

    let button = move |language: Language| {
        let marked = language == current;
        let kind = if marked {
            ButtonKind::Filled
        } else {
            ButtonKind::Quiet
        };
        view! {
            <Button
                label=name(language)
                attr:aria-pressed=marked.to_string()
                kind=kind
                small=true
                loading=saving
                on_press=move |()| choose(language)
            />
        }
    };
    // For a person who may only read: the same two, as text.
    let badge = move |language: Language| {
        let marked = language == current;
        let kind = if marked {
            BadgeKind::Accent
        } else {
            BadgeKind::Outlined
        };
        view! { <Badge text=name(language) kind=kind attr:aria-current=marked.then_some("true")/> }
    };
    let choices = move || {
        let languages = LANGUAGES.into_iter().map(|(language, _)| language);
        if may_change.get() {
            languages.map(button).collect_view().into_any()
        } else {
            languages.map(badge).collect_view().into_any()
        }
    };
    let hidden = Memo::new(move |_| failed.get().is_none());

    view! {
        <div class="setting">
            <div class="setting-text">
                <b>{t("default-language.title")}</b>
                <span>{t("default-language.description")}</span>
            </div>
            <div class="choices" role="group" aria-label=t("default-language.title")>
                {choices}
            </div>
        </div>
        <Banner
            text=t("default-language.failed")
            kind=MessageKind::Error
            close_label=t("default-language.retry")
            on_close=move |()| {
                if let Some(language) = failed.get_untracked() {
                    choose(language);
                }
            }
            loading=saving
            hidden=hidden
        />
        {confirmation()}
    }
}
