//! The account card of the settings page: who the person is, their passkeys and the way to sign
//! out. See `docs/sign-in.md`.

use leptos::{prelude::*, task::spawn_local};
use serde::Deserialize;

use crate::{
    components::{
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        card::Card,
    },
    i18n::t,
    icons::Icon,
    page_states::{PageData, PageStates},
    passkeys::Passkeys,
    sign_in,
};

/// Who the person is, as the server says it.
#[derive(Deserialize)]
struct Person {
    name: String,
    email: String,
    role: Option<String>,
}

/// The name of the role with the server's `key`. Empty without a role.
fn role_name(key: &str) -> String {
    match key {
        "administrator" => t("settings.account.role.administrator"),
        "owner" => t("settings.account.role.owner"),
        "member" => t("settings.account.role.member"),
        "viewer" => t("settings.account.role.viewer"),
        _ => String::new(),
    }
}

/// The person's name, email address and role, once the server has said them.
#[component]
fn Identity() -> impl IntoView {
    let person = PageData::<Person>::get("/api/account");
    let retry = person.retry();
    // A value of the person, which there is when the rows show.
    let value = move |of: fn(&Person) -> String| move || person.with(of);

    view! {
        <PageStates
            state=person.state(|_| false)
            on_retry=retry.run
            retrying=retry.busy
            children=ChildrenFn::to_children(move || {
                view! {
                    <div class="account-row">
                        <b>{t("settings.account.name")}</b>
                        <div data-test="account-name">{value(|person| person.name.clone())}</div>
                    </div>
                    <div class="account-row">
                        <b>{t("settings.account.email")}</b>
                        <div data-test="account-email">{value(|person| person.email.clone())}</div>
                    </div>
                    <div class="account-row">
                        <b>{t("settings.account.role")}</b>
                        <div data-test="account-role">
                            {value(|person| {
                                role_name(person.role.as_deref().unwrap_or_default())
                            })}
                        </div>
                    </div>
                }
            })
        />
    }
}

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
            <div class="account">
                <Identity/>
                <Passkeys/>
            </div>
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
