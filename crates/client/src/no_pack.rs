//! What the pages say while no procedure pack is installed.

use leptos::prelude::*;

use crate::{
    capability::{self, Capability},
    components::empty_state::EmptyState,
    i18n::t,
    icons::Icon,
};

/// Who may manage packs is asked to install one; everyone else waits for that person.
#[component]
pub fn NoPack() -> impl IntoView {
    let installs = capability::permitted(Some(Capability::ManagePacks));
    let text = move |for_installer: &'static str, otherwise: &'static str| {
        move || {
            t(if installs.get() {
                for_installer
            } else {
                otherwise
            })
        }
    };

    view! {
        <EmptyState
            icon=Icon::Package
            title=text("no-pack.install.title", "no-pack.waiting.title")
            text=text("no-pack.install.text", "no-pack.waiting.text")
        />
    }
}
