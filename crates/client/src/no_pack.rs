//! What a page with nothing of a procedure says: that no procedure pack is installed, or else that
//! no baseline is started yet.

use leptos::prelude::*;
use leptos_router::hooks::use_navigate;

use crate::{
    areas::{listed_procedures, start_button, Listed, Yours},
    capability::{self, Capability},
    components::{button::Button, empty_state::EmptyState},
    i18n::t,
    icons::Icon,
    page_states::{PageData, PageStates},
};

/// Asks the server what is started, and says what the page waits for. Once a procedure is started
/// it shows `started`, or else the procedures.
#[component]
pub fn NothingStarted(#[prop(optional, into)] started: Option<ViewFn>) -> impl IntoView {
    let listed = listed_procedures();
    view! {
        <PageStates
            state=listed.state(Listed::nothing)
            on_retry=listed.retry().run
            retrying=listed.retry().busy
            empty=|| view! { <NoPack/> }
        >
            {
                let started = started.clone();
                move || {
                    if listed.with(Listed::started) != Some(true) {
                        view! { <NoBaseline listed=listed/> }.into_any()
                    } else if let Some(started) = &started {
                        started.run()
                    } else {
                        view! { <Yours listed=listed/> }.into_any()
                    }
                }
            }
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
fn NoBaseline(listed: PageData<Listed>) -> impl IntoView {
    let edits = capability::permitted(Some(Capability::EditRecords));
    view! {
        <EmptyState icon=Icon::Compass title=t("no-baseline.title") text=t("no-baseline.text")>
            {start_button(listed)}
            {move || {
                (!edits.get())
                    .then(|| view! { <span class="empty-state-note">{t("no-baseline.ask")}</span> })
            }}
        </EmptyState>
    }
}
