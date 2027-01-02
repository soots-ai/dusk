//! Procedure packs: the section of the settings that installs a bundled one, and what other pages
//! ask about the installed ones. The server decides and stores: this asks and shows. See
//! `docs/procedure-packs.md`.

use std::{collections::BTreeMap, pin::pin};

use futures::future::{select, Either};
use gloo_net::http::{Request, Response};
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use serde::Deserialize;

use super::{tasks::data::day, Area};
use crate::{
    components::{
        badge::{Badge, BadgeKind},
        banner::{Banner, MessageKind},
        button::Button,
        card::Card,
        dialog::Dialog,
        loading::Loading,
        table::Table,
        toast::{Toast, ToastStack},
    },
    i18n::{self, t, t_with},
    icons::Icon,
    page_states::PageData,
    recent_sign_in::SignInPrompt,
    sign_in,
};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/packs/en.json"),
        include_str!("../../locales/packs/nl.json"),
    ],
    ..Area::EMPTY
};

const API: &str = "/api/packs/bundled";
/// How long an installation may take, in milliseconds: longer than the server takes in all, so
/// that the page does not say that it did not work when it is then made.
const INSTALL_LIMIT_MS: u32 = 120_000;
/// How long a toast that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 5_000;

/// The keys of the numbers that are written as words, from 2.
const NUMBERS: [&str; 9] = [
    "packs.number.2",
    "packs.number.3",
    "packs.number.4",
    "packs.number.5",
    "packs.number.6",
    "packs.number.7",
    "packs.number.8",
    "packs.number.9",
    "packs.number.10",
];

fn number(number: usize) -> String {
    let key = number.checked_sub(2).and_then(|at| NUMBERS.get(at));
    key.map_or_else(|| number.to_string(), |key| t(key))
}

/// A description in the language of the page, else in English.
fn described(description: &BTreeMap<String, String>) -> String {
    let text = description.get(i18n::current().code());
    text.or_else(|| description.get("en"))
        .cloned()
        .unwrap_or_default()
}

/// A pack that is installed, as the server gives it.
#[derive(Clone, Deserialize)]
pub struct Installed {
    /// Which of the bundled packs it is.
    pack: String,
    pub name: String,
    version: String,
    author: String,
    description: BTreeMap<String, String>,
    /// The day in UTC, as `YYYY-MM-DD`.
    installed_on: String,
    /// The email address.
    installed_by: String,
}

impl Installed {
    pub fn description(&self) -> String {
        described(&self.description)
    }
}

/// The installed packs, asked for each time a page is made.
pub fn installed() -> PageData<Vec<Installed>> {
    PageData::get("/api/packs")
}

/// A pack that the server ships.
#[derive(Clone, Deserialize)]
struct Available {
    pack: String,
    name: String,
    version: String,
    author: String,
    description: BTreeMap<String, String>,
    phases: usize,
    work_packages: usize,
}

impl Available {
    fn version_by(&self) -> String {
        t_with(
            "packs.version-by",
            &[("value", &self.version), ("name", &self.author)],
        )
    }
}

#[derive(Clone, Deserialize)]
struct Listed {
    installed: Vec<Installed>,
    available: Vec<Available>,
}

impl Listed {
    fn has(&self, pack: &str) -> bool {
        self.installed.iter().any(|installed| installed.pack == pack)
    }
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

/// Why the server did not do what was asked.
#[derive(Clone, Copy)]
enum Trouble {
    /// Refused until the person signs in again.
    SignInAgain,
    AlreadyInstalled,
    NotAllowed,
    Failed,
}

/// Sends `request` and waits `limit_ms` for the answer. A person whose session has ended leaves
/// the workspace.
async fn send(
    request: Result<Request, gloo_net::Error>,
    limit_ms: u32,
) -> Result<Response, Trouble> {
    let request = request.map_err(|_| Trouble::Failed)?;
    let answer = pin!(async {
        let response = request.send().await.map_err(|_| Trouble::Failed)?;
        if response.ok() {
            return Ok(response);
        }
        let refusal = response.json::<Refusal>().await;
        let reason = refusal.map(|refusal| refusal.reason).unwrap_or_default();
        if let Some(address) = sign_in::destination(response.status(), &reason) {
            // Fails only for an address that is none, which these are not.
            let _ = window().location().replace(address);
        }
        Err(match reason.as_str() {
            "sign_in_not_recent" => Trouble::SignInAgain,
            "already_installed" => Trouble::AlreadyInstalled,
            "not_allowed" => Trouble::NotAllowed,
            _ => Trouble::Failed,
        })
    });
    match select(answer, TimeoutFuture::new(limit_ms)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Err(Trouble::Failed),
    }
}

async fn fetch() -> Option<Listed> {
    let request = Request::get(API).build();
    let response = send(request, sign_in::LIMIT_MS).await.ok()?;
    response.json().await.ok()
}

/// What is on screen. Every field is a signal, so the dialog's contents can all hold it.
#[derive(Clone, Copy)]
struct Page {
    /// `None`: on its way. `Some(None)`: the server did not say.
    listed: RwSignal<Option<Option<Listed>>>,
    /// The list is asked for again after a failure.
    retrying: RwSignal<bool>,
    /// The pack that the dialog asks about.
    asked: RwSignal<Option<Available>>,
    /// What went wrong with the last installation, as the dialog says it.
    wrong: RwSignal<Option<String>>,
    /// An installation is under way.
    busy: RwSignal<bool>,
    sign_in_again: RwSignal<bool>,
    /// What just happened.
    said: RwSignal<Option<(MessageKind, String)>>,
    /// Counts what was said, so that an older timer leaves a newer text.
    saying: StoredValue<u32>,
}

impl Page {
    fn new() -> Self {
        Self {
            listed: RwSignal::new(None),
            retrying: RwSignal::new(false),
            asked: RwSignal::new(None),
            wrong: RwSignal::new(None),
            busy: RwSignal::new(false),
            sign_in_again: RwSignal::new(false),
            said: RwSignal::new(None),
            saying: StoredValue::new(0),
        }
    }

    fn load(self) {
        spawn_local(async move {
            let listed = fetch().await;
            // The page may be gone by now.
            let _ = self.retrying.try_set(false);
            let _ = self.listed.try_set(Some(listed));
        });
    }

    /// Asks for the list again and keeps the one on screen without an answer.
    fn reload(self) {
        spawn_local(async move {
            if let Some(listed) = fetch().await {
                let _ = self.listed.try_set(Some(Some(listed)));
            }
        });
    }

    fn retry(self) {
        if !self.retrying.get_untracked() {
            self.retrying.set(true);
            self.load();
        }
    }

    fn say(self, kind: MessageKind, text: String) {
        self.saying.update_value(|saying| *saying += 1);
        let saying = self.saying.get_value();
        self.said.set(Some((kind, text)));
        // An error stays until the person closes it.
        if !matches!(kind, MessageKind::Error) {
            spawn_local(async move {
                TimeoutFuture::new(CONFIRMED_MS).await;
                if self.saying.try_get_value() == Some(saying) {
                    let _ = self.said.try_set(None);
                }
            });
        }
    }

    fn ask(self, pack: Available) {
        self.wrong.set(None);
        self.asked.set(Some(pack));
    }

    /// Whether the dialog of `pack` is still open.
    fn is_asking(self, pack: &str) -> bool {
        self.asked
            .with_untracked(|asked| asked.as_ref().is_some_and(|asked| asked.pack == pack))
    }

    fn close(self, pack: &str) {
        if self.is_asking(pack) {
            self.asked.set(None);
        }
    }

    fn install(self) {
        let Some(Available { pack, name, .. }) = self.asked.get_untracked() else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.wrong.set(None);
        self.said.set(None);
        spawn_local(async move {
            let request = Request::post(&format!("/api/packs/{pack}/install")).build();
            let answer = send(request, INSTALL_LIMIT_MS).await;
            // The page may be gone by now.
            if self.busy.try_get_untracked().is_none() {
                return;
            }
            match answer {
                Ok(response) => {
                    let installed = response.json::<Installed>().await.ok();
                    self.done(&pack, &name, installed);
                }
                Err(trouble) => self.refused(&pack, &name, trouble),
            }
            let _ = self.busy.try_set(false);
        });
    }

    /// Shows the installation that was made, which `installed` describes when it could be read.
    fn done(self, pack: &str, name: &str, installed: Option<Installed>) {
        self.close(pack);
        self.say(MessageKind::Info, t_with("packs.done", &[("name", name)]));
        if let Some(installed) = installed {
            self.listed.update(|listed| {
                if let Some(Some(listed)) = listed {
                    if !listed.has(&installed.pack) {
                        listed.installed.push(installed);
                    }
                }
            });
        }
        self.reload();
    }

    fn refused(self, pack: &str, name: &str, trouble: Trouble) {
        let said = |key| t_with(key, &[("name", name)]);
        let text = match trouble {
            Trouble::SignInAgain => {
                self.close(pack);
                self.sign_in_again.set(true);
                return;
            }
            Trouble::AlreadyInstalled => {
                self.close(pack);
                self.say(MessageKind::Error, said("packs.error.already"));
                self.reload();
                return;
            }
            Trouble::NotAllowed => t("packs.error.not-allowed"),
            Trouble::Failed => said("packs.error.failed"),
        };
        // The dialog says it, or a toast when there is none.
        if self.is_asking(pack) {
            self.wrong.set(Some(text));
        } else {
            self.say(MessageKind::Error, text);
        }
        // Without an answer it can have been made.
        self.reload();
    }
}

/// The section "Procedure packs": the installed ones, the bundled ones and the dialog that
/// installs one.
#[component]
pub fn ProcedurePacks() -> impl IntoView {
    let page = Page::new();
    page.load();

    // Memos: another failed try leaves the button, and the focus on it, where they are.
    let loading = Memo::new(move |_| page.listed.with(Option::is_none));
    let failed = Memo::new(move |_| page.listed.with(|listed| matches!(listed, Some(None))));

    view! {
        {move || {
            if loading.get() {
                view! { <Loading text=t("state.loading")/> }.into_any()
            } else if failed.get() {
                view! {
                    <Banner
                        text=t("state.load-failed")
                        kind=MessageKind::Error
                        close_label=t("state.retry")
                        on_close=move |()| page.retry()
                        loading=page.retrying
                    />
                }
                    .into_any()
            } else {
                view! {
                    <InstalledCard page=page/>
                    <AvailableCard page=page/>
                }
                    .into_any()
            }
        }}
        {move || page.asked.get().map(|pack| confirmation(page, pack))}
        <SignInPrompt open=page.sign_in_again/>
        <ToastStack>
            {move || {
                page.said
                    .get()
                    .map(|(kind, text)| {
                        view! {
                            <Toast
                                text=text
                                kind=kind
                                close_label=t("packs.close")
                                on_close=move |()| page.said.set(None)
                            />
                        }
                    })
            }}
        </ToastStack>
    }
}

/// What is on screen of the list, once the server has given it.
fn listed<T: Default>(page: Page, read: impl FnOnce(&Listed) -> T) -> T {
    page.listed.with(|listed| {
        let listed = listed.as_ref().and_then(Option::as_ref);
        listed.map(read).unwrap_or_default()
    })
}

fn row(installed: Installed) -> Vec<ViewFn> {
    let Installed {
        name,
        version,
        author,
        installed_on,
        installed_by,
        ..
    } = installed;
    vec![
        ViewFn::from(move || view! { <b class="pack-name">{name.clone()}</b> }),
        ViewFn::from(move || version.clone()),
        ViewFn::from(move || author.clone()),
        ViewFn::from(move || {
            let by = t_with("packs.installed-by", &[("name", &installed_by)]);
            view! {
                {day(&installed_on)}
                <span class="pack-by">{by}</span>
            }
        }),
    ]
}

#[component]
fn InstalledCard(page: Page) -> impl IntoView {
    let none = Memo::new(move |_| listed(page, |listed| listed.installed.is_empty()));
    let rows = Signal::derive(move || {
        listed(page, |listed| {
            listed.installed.iter().cloned().map(row).collect()
        })
    });

    view! {
        <Card title=t("packs.installed.title")>
            {move || {
                if none.get() {
                    view! { <p class="pack-none">{t("packs.installed.none")}</p> }.into_any()
                } else {
                    view! {
                        <Table
                            name=t("packs.installed.title")
                            columns=[
                                "packs.column.pack",
                                "packs.column.version",
                                "packs.column.author",
                                "packs.column.installed",
                            ]
                                .into_iter()
                                .map(|key| t(key).into())
                                .collect()
                            rows=rows
                            empty_text=t("packs.installed.none")
                        />
                    }
                        .into_any()
                }
            }}
        </Card>
    }
}

/// One bundled pack: what it is, and the button that installs it or that it is installed.
fn available(page: Page, pack: Available, installed: bool) -> impl IntoView {
    let name = pack.name.clone();
    let version = pack.version_by();
    let about = described(&pack.description);
    let action = if installed {
        view! { <Badge text=t("packs.badge.installed") kind=BadgeKind::Good/> }.into_any()
    } else {
        view! {
            <Button
                label=t("packs.install")
                icon=Icon::Package
                small=true
                on_press=move |()| page.ask(pack.clone())
            />
        }
        .into_any()
    };
    view! {
        <li class="pack">
            <div class="pack-text">
                <b class="pack-name">{name}</b>
                <span class="pack-sub">{version}</span>
                <span class="pack-about">{about}</span>
            </div>
            {action}
        </li>
    }
}

#[component]
fn AvailableCard(page: Page) -> impl IntoView {
    let items = move || {
        page.listed.with(|listed| {
            let listed = listed.as_ref().and_then(Option::as_ref)?;
            let packs = listed.available.iter();
            let item = |pack: &Available| available(page, pack.clone(), listed.has(&pack.pack));
            Some(packs.map(item).collect_view())
        })
    };

    view! {
        <Card title=t("packs.available.title")>
            <ul class="pack-list">{items}</ul>
            <p class="card-note">{t("packs.available.note")}</p>
        </Card>
    }
}

/// The dialog that says what installing `pack` adds, and asks to confirm.
fn confirmation(page: Page, pack: Available) -> impl IntoView {
    let title = t_with("packs.confirm.title", &[("name", &pack.name)]);
    let about = described(&pack.description);
    let adds = t_with(
        "packs.confirm.procedure",
        &[
            ("count", &number(pack.work_packages)),
            ("value", &number(pack.phases)),
        ],
    );

    view! {
        <Dialog
            open=true
            title=title
            text=pack.version_by()
            confirm_label=t("packs.install")
            confirm_icon=Icon::Package
            cancel_label=t("packs.cancel")
            cancel_icon=Icon::X
            on_confirm=move |()| page.install()
            on_cancel=move |()| page.asked.set(None)
            loading=page.busy
            error=page.wrong
        >
            <div class="pack-confirm">
                <p>{about.clone()}</p>
                <p class="pack-lead">{t("packs.confirm.adds")}</p>
                <ul>
                    <li>{adds.clone()}</li>
                </ul>
                <p class="pack-note">{t("packs.confirm.note")}</p>
            </div>
        </Dialog>
    }
}
