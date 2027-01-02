//! Procedures: those that were started, the installed packs that one can be started from, the
//! two steps that start one and the page of one. The server decides and stores: this asks and
//! shows. See `docs/procedures.md`.

use std::{cell::Cell, collections::BTreeMap, pin::pin};

use futures::future::{select, Either};
use gloo_net::http::{Request, Response};
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use leptos_router::{hooks::use_navigate, path};
use serde::{de::DeserializeOwned, Deserialize};

use super::{packs::described, route, Area, Help, HelpPart, Link};
use crate::{
    capability::{self, Capability},
    components::{
        badge::{Badge, BadgeKind},
        button::{Button, ButtonKind},
        card::Card,
        table::Table,
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    no_pack::NoPack,
    page_states::{PageData, PageStates},
    sign_in, Page,
};

mod page;
mod start;

const API: &str = "/api/procedures";
/// How long a toast that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 5_000;
/// The number of steps that start a procedure.
const STEPS: u8 = 2;

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/procedures/en.json"),
        include_str!("../../locales/procedures/nl.json"),
    ],
    link: Some(Link {
        href: "/procedures",
        label: "nav.procedures",
        icon: Icon::ListChecks,
    }),
    help: &[HELP],
    pages: || {
        vec![
            route(path!("/procedures"), || {
                view! {
                    <Page title=t("nav.procedures")/>
                    <Procedures/>
                }
            }),
            route(
                path!("/procedures/start/:name"),
                || view! { <start::Start/> },
            ),
            route(path!("/procedures/:name"), || view! { <page::Opened/> }),
        ]
    },
    ..Area::EMPTY
};

/// A procedure that was started.
#[derive(Clone, Deserialize)]
pub struct Started {
    id: String,
    name: String,
    pack_name: String,
    version: String,
    /// The email address.
    owner: String,
}

/// An installed pack, and what can be done with it.
#[derive(Clone, Deserialize)]
struct Offer {
    pack: String,
    name: String,
    description: BTreeMap<String, String>,
    /// Whether the server can start a procedure from it.
    startable: bool,
    /// No other procedure from it can be active.
    full: bool,
    /// The step at which the person saved, when they did.
    step: Option<u8>,
}

impl Offer {
    fn open(&self) -> bool {
        self.startable && !self.full
    }
}

#[derive(Clone, Deserialize)]
pub struct Listed {
    procedures: Vec<Started>,
    packs: Vec<Offer>,
}

impl Listed {
    /// Neither a procedure nor a pack to start one from.
    pub fn nothing(&self) -> bool {
        self.procedures.is_empty() && self.packs.is_empty()
    }

    pub fn started(&self) -> bool {
        !self.procedures.is_empty()
    }
}

/// The procedures and the installed packs, asked for each time a page is made.
pub fn listed() -> PageData<Listed> {
    PageData::get(API)
}

/// Why the server did not do what was asked.
#[derive(Clone, Copy, PartialEq)]
enum Trouble {
    AlreadyActive,
    NotAllowed,
    NotFound,
    NameTooLong,
    Failed,
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

/// Sends `request` and waits for the answer. A person whose session has ended leaves the
/// workspace.
async fn send(request: Result<Request, gloo_net::Error>) -> Result<Response, Trouble> {
    let request = request.map_err(|_| Trouble::Failed)?;
    let answer = pin!(async {
        let response = request.send().await.map_err(|_| Trouble::Failed)?;
        if response.ok() {
            return Ok(response);
        }
        let status = response.status();
        let refusal = response.json::<Refusal>().await;
        let reason = refusal.map(|refusal| refusal.reason).unwrap_or_default();
        if let Some(address) = sign_in::destination(status, &reason) {
            // Fails only for an address that is none, which these are not.
            let _ = window().location().replace(address);
        }
        Err(match reason.as_str() {
            "already_active" => Trouble::AlreadyActive,
            "not_allowed" => Trouble::NotAllowed,
            "name_too_long" => Trouble::NameTooLong,
            _ if status == 404 => Trouble::NotFound,
            _ => Trouble::Failed,
        })
    });
    match select(answer, TimeoutFuture::new(sign_in::LIMIT_MS)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Err(Trouble::Failed),
    }
}

async fn fetch<T: DeserializeOwned>(address: String) -> Result<T, Trouble> {
    let response = send(Request::get(&address).build()).await?;
    response.json().await.map_err(|_| Trouble::Failed)
}

thread_local! {
    /// The key of what the next page is to say, after a page sent the person there.
    static SAID: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// Says what the page that sent the person here left to say.
pub fn confirmation() -> impl IntoView {
    let said = RwSignal::new(SAID.take());
    if said.get_untracked().is_some() {
        spawn_local(async move {
            TimeoutFuture::new(CONFIRMED_MS).await;
            let _ = said.try_set(None);
        });
    }
    move || {
        said.get().map(|key| {
            view! {
                <ToastStack>
                    <Toast
                        text=t(key)
                        close_label=t("procedures.close")
                        on_close=move |()| said.set(None)
                    />
                </ToastStack>
            }
        })
    }
}

/// The button that starts a procedure from the first pack that one can be started from, or goes
/// on where the person saved. None without such a pack, or for who may not start one.
pub fn start_button(listed: PageData<Listed>) -> impl IntoView {
    let navigate = use_navigate();
    move || {
        let offer = listed.with(|listed| listed.packs.iter().find(|offer| offer.open()).cloned());
        let offer = offer.flatten()?;
        let label = match offer.step {
            Some(step) if step > 1 => t_with(
                "procedures.continue",
                &[("value", &step.to_string()), ("total", &STEPS.to_string())],
            ),
            _ => t("procedures.start.baseline"),
        };
        let address = format!("/procedures/start/{}", offer.pack);
        let navigate = navigate.clone();
        Some(view! {
            <Button
                label=label
                icon=Icon::ArrowRight
                capability=Capability::EditRecords
                on_press=move |()| navigate(&address, Default::default())
            />
        })
    }
}

/// The card with the procedures that were started.
#[component]
pub fn Yours(listed: PageData<Listed>) -> impl IntoView {
    let procedures = Signal::derive(move || {
        let procedures = listed.with(|listed| listed.procedures.clone());
        procedures.unwrap_or_default()
    });
    let none = Memo::new(move |_| procedures.with(Vec::is_empty));
    let count = Signal::derive(move || {
        Some(match procedures.with(Vec::len) {
            0 => t("procedures.yours.none"),
            1 => t("procedures.yours.one"),
            count => t_with("procedures.yours.many", &[("count", &count.to_string())]),
        })
    });
    let navigate = use_navigate();
    let open =
        Callback::new(move |id: String| navigate(&format!("/procedures/{id}"), Default::default()));
    let rows = Signal::derive(move || {
        let procedures = procedures.get().into_iter();
        procedures
            .map(|procedure| row(procedure, open))
            .collect::<Vec<_>>()
    });

    view! {
        <Card title=t("procedures.yours.title") description=count>
            {move || {
                if none.get() {
                    view! { <p class="pack-none">{t("procedures.yours.empty")}</p> }.into_any()
                } else {
                    view! {
                        <Table
                            name=t("procedures.yours.title")
                            columns=[
                                "procedures.column.procedure",
                                "procedures.column.based-on",
                                "procedures.column.owner",
                                "procedures.column.open",
                            ]
                                .into_iter()
                                .map(|key| t(key).into())
                                .collect()
                            rows=rows
                            empty_text=t("procedures.yours.empty")
                        />
                    }
                        .into_any()
                }
            }}
        </Card>
    }
}

fn row(procedure: Started, open: Callback<String>) -> Vec<ViewFn> {
    let Started {
        id,
        name,
        pack_name,
        version,
        owner,
    } = procedure;
    vec![
        ViewFn::from(move || view! { <b class="pack-name">{name.clone()}</b> }),
        ViewFn::from(move || {
            t_with(
                "procedures.based-on",
                &[("name", &pack_name), ("value", &version)],
            )
        }),
        ViewFn::from(move || owner.clone()),
        ViewFn::from(move || {
            let id = id.clone();
            view! {
                <Button
                    label=t("procedures.open")
                    icon=Icon::ArrowRight
                    kind=ButtonKind::Outlined
                    small=true
                    on_press=move |()| open.run(id.clone())
                />
            }
        }),
    ]
}

#[component]
fn Procedures() -> impl IntoView {
    let listed = listed();
    let installs = capability::permitted(Some(Capability::ManagePacks));
    let navigate = use_navigate();
    let start = Callback::new(move |pack: String| {
        navigate(&format!("/procedures/start/{pack}"), Default::default())
    });
    let available = move || {
        let packs = listed.with(|listed| listed.packs.clone());
        packs
            .unwrap_or_default()
            .into_iter()
            .map(|offer| available(offer, start))
            .collect_view()
    };

    view! {
        <PageStates
            state=listed.state(Listed::nothing)
            on_retry=listed.retry().run
            retrying=listed.retry().busy
            empty=|| view! { <NoPack/> }
        >
            <div class="procedures">
                <Yours listed=listed/>
                <Card title=t("procedures.available.title")>
                    <ul class="pack-list">{available}</ul>
                    <p class="card-note">
                        {move || {
                            t(
                                if installs.get() {
                                    "procedures.available.install"
                                } else {
                                    "procedures.available.ask"
                                },
                            )
                        }}
                    </p>
                </Card>
            </div>
        </PageStates>
    }
}

/// An installed pack, with the button that starts a procedure from it or that one is started.
fn available(offer: Offer, start: Callback<String>) -> impl IntoView {
    let action = if offer.full {
        view! { <Badge text=t("procedures.started") kind=BadgeKind::Good/> }.into_any()
    } else if offer.startable {
        let pack = offer.pack.clone();
        view! {
            <Button
                label=t("procedures.start")
                icon=Icon::ArrowRight
                small=true
                capability=Capability::EditRecords
                on_press=move |()| start.run(pack.clone())
            />
        }
        .into_any()
    } else {
        ().into_any()
    };
    view! {
        <li class="pack">
            <div class="pack-text">
                <b class="pack-name">{offer.name}</b>
                <span class="pack-sub">{described(&offer.description)}</span>
            </div>
            {action}
        </li>
    }
}

const HELP: Help = Help {
    page: "/procedures",
    title: "nav.procedures",
    intro: "procedures.help.intro",
    parts: &[
        HelpPart::new(
            "procedures.help.checklist.title",
            "procedures.help.checklist.text",
        ),
        HelpPart::new(
            "procedures.help.overview.title",
            "procedures.help.overview.text",
        ),
        HelpPart::new(
            "procedures.help.templates.title",
            "procedures.help.templates.text",
        ),
        HelpPart::new("procedures.help.brief.title", "procedures.help.brief.text"),
        HelpPart::new(
            "procedures.help.history.title",
            "procedures.help.history.text",
        )
        .needs(Capability::ReadProcedureHistory),
        HelpPart::new(
            "procedures.help.settings.title",
            "procedures.help.settings.text",
        )
        .needs(Capability::ManageProcedure),
        HelpPart::new("procedures.help.fit.title", "procedures.help.fit.text").fuller(
            Capability::ReadProcedureHistory,
            "procedures.help.fit.with-history",
        ),
    ],
};
