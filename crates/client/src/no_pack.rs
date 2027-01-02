//! What a page with nothing of a procedure says: that no procedure pack is installed, or else that
//! no baseline is started yet.

use leptos::prelude::*;
use leptos_router::hooks::use_navigate;

use crate::{
    areas::installed_packs,
    capability::{self, Capability},
    components::{button::Button, empty_state::EmptyState},
    i18n::t,
    icons::Icon,
    page_states::PageStates,
};

/// Asks the server whether a pack is installed, and says what the page waits for.
#[component]
pub fn NothingStarted() -> impl IntoView {
    let packs = installed_packs();
    view! {
        <PageStates
            state=packs.state(Vec::is_empty)
            on_retry=packs.retry().run
            retrying=packs.retry().busy
            empty=|| view! { <NoPack/> }
        >
            <NoBaseline/>
        </PageStates>
    }
}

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
    let navigate = use_navigate();

    view! {
        <EmptyState
            icon=Icon::Package
            title=text("no-pack.install.title", "no-pack.waiting.title")
            text=text("no-pack.install.text", "no-pack.waiting.text")
        >
            {
                let navigate = navigate.clone();
                view! {
                    <Button
                        label=t("no-pack.install.action")
                        icon=Icon::Package
                        capability=Capability::ManagePacks
                        on_press=move |()| navigate("/settings/procedures", Default::default())
                    />
                }
            }
        </EmptyState>
    }
}

/// A pack is installed, and nothing is started from it.
#[component]
fn NoBaseline() -> impl IntoView {
    let edits = capability::permitted(Some(Capability::EditRecords));
    view! {
        <EmptyState icon=Icon::Compass title=t("no-baseline.title") text=t("no-baseline.text")>
            {move || {
                (!edits.get())
                    .then(|| view! { <span class="empty-state-note">{t("no-baseline.ask")}</span> })
            }}
        </EmptyState>
    }
}
