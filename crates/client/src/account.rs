//! The account card of the settings page. It has the way to sign out. See `docs/sign-in.md`.

use leptos::{prelude::*, task::spawn_local};

use crate::{
    components::{
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        card::Card,
    },
    i18n::t,
    icons::Icon,
    sign_in,
};

#[component]
pub fn Account() -> impl IntoView {
    let leaving = RwSignal::new(false);
    let failed = RwSignal::new(false);
    let sign_out = move || {
        leaving.set(true);
        spawn_local(async move {
            if !sign_in::sign_out().await {
                leaving.set(false);
                failed.set(true);
            }
        });
    };
    let hidden = Memo::new(move |_| !failed.get());

    view! {
        <Card title=t("settings.account.title")>
            <Button
                label=t("settings.account.sign-out")
                icon=Icon::LogOut
                kind=ButtonKind::Outlined
                loading=leaving
                on_press=move |()| sign_out()
            />
            <Banner
                text=t("settings.account.sign-out-failed")
                kind=MessageKind::Error
                close_label=t("settings.account.sign-out-retry")
                on_close=move |()| sign_out()
                loading=leaving
                hidden=hidden
            />
        </Card>
    }
}
