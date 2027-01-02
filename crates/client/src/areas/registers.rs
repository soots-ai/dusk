//! Registers: the inventory, the risks and the safeguards, each behind its tab. See
//! docs/inventory.md, docs/risks.md and docs/safeguards.md.

use leptos::prelude::*;
use leptos_router::{
    hooks::{use_navigate, use_query_map},
    path, NavigateOptions,
};

use self::inventory::Inventory;
use super::{route, Area, Help, HelpPart, Link};
use crate::{
    capability::Capability,
    components::{
        button::Button,
        tabs::{Tab, Tabs},
    },
    i18n::t,
    icons::Icon,
    page_states::confirmed,
    Page,
};

mod inventory;
mod risks;
mod safeguards;

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/registers/en.json"),
        include_str!("../../locales/registers/nl.json"),
    ],
    link: Some(Link {
        href: "/registers",
        label: "nav.registers",
        icon: Icon::Library,
    }),
    help: &[HELP],
    pages: || {
        vec![
            route(path!("/registers"), || view! { <Register/> }),
            route(
                path!("/registers/inventory/:id"),
                || view! { <inventory::Record/> },
            ),
            route(
                path!("/registers/risks/:id"),
                || view! { <risks::Record/> },
            ),
            route(
                path!("/registers/safeguards/:id"),
                || view! { <safeguards::Record/> },
            ),
        ]
    },
    record_section: safeguards::section,
    ..Area::EMPTY
};

/// The places of the tabs of the risks and the safeguards; the inventory stands before them.
const RISKS: usize = 1;
const SAFEGUARDS: usize = 2;

/// `/registers`: the registers. The address names the tab and the record in the window.
#[component]
fn Register() -> impl IntoView {
    let query = use_query_map();
    let tab = Memo::new(move |_| {
        let named = query
            .get()
            .into_iter()
            .find(|(name, _)| name == "tab")
            .map(|(_, value)| value);
        match named {
            Some(value) if value == "risks" => RISKS,
            Some(value) if value == "safeguards" => SAFEGUARDS,
            _ => 0,
        }
    });
    // The record in the window is one of the register whose tab is open.
    let record = Memo::new(move |_| {
        query
            .get()
            .into_iter()
            .find(|(name, id)| name == "record" && !id.is_empty())
            .map(|(_, id)| id)
    });
    let in_inventory = Memo::new(move |_| record.get().filter(|_| tab.get() == 0));
    let in_risks = Memo::new(move |_| record.get().filter(|_| tab.get() == RISKS));
    let in_safeguards = Memo::new(move |_| record.get().filter(|_| tab.get() == SAFEGUARDS));

    let inventory = Inventory::new();
    let risks = risks::List::new();
    let safeguards = safeguards::List::new();
    let adding_risk = RwSignal::new(false);
    let adding_safeguard = RwSignal::new(false);
    // The supplier that a risk is being added from.
    let supplier = RwSignal::new(None::<risks::Source>);

    let navigate = use_navigate();
    // A change of tab is no history entry of its own: Back leaves the registers.
    let select = Callback::new(move |at: usize| {
        if at != tab.get_untracked() {
            let to = match at {
                RISKS => risks::LIST_PAGE,
                SAFEGUARDS => safeguards::LIST_PAGE,
                _ => "/registers",
            };
            let options = NavigateOptions {
                scroll: false,
                replace: true,
                ..Default::default()
            };
            navigate(to, options);
        }
    });
    let added = Callback::new(move |_: risks::Risk| {
        supplier.set(None);
        // The person sees the risk where it now stands.
        select.run(RISKS);
        risks.added();
    });
    let answered = Signal::derive(move || risks.state().answered());
    let risk_count = Signal::derive(move || risks.total());
    let safeguard_count = Signal::derive(move || safeguards.total());
    let safeguards_answered = Signal::derive(move || safeguards.state().answered());
    // What there is in the other registers.
    let others = Signal::derive(move || {
        match (risk_count.get(), safeguard_count.get()) {
            (None, None) => None,
            (risks, safeguards) => Some(risks.unwrap_or(0) + safeguards.unwrap_or(0)),
        }
    });
    let session = confirmed();

    view! {
        <Page
            title=t("nav.registers")
            actions=move || {
                view! {
                    {move || {
                        match tab.get() {
                            RISKS => {
                                view! {
                                    <Button
                                        label=t("risks.add")
                                        icon=Icon::Plus
                                        capability=Capability::EditRecords
                                        hidden=Signal::derive(move || !answered.get())
                                        on_press=move |()| adding_risk.set(true)
                                    />
                                }
                                    .into_any()
                            }
                            SAFEGUARDS => {
                                view! {
                                    <Button
                                        label=t("safeguards.add")
                                        icon=Icon::Plus
                                        capability=Capability::EditRecords
                                        hidden=Signal::derive(move || !safeguards_answered.get())
                                        on_press=move |()| adding_safeguard.set(true)
                                    />
                                }
                                    .into_any()
                            }
                            _ => inventory.add_button().into_any(),
                        }
                    }}
                }
            }
        />
        // Nothing of any register shows before the server has confirmed the session.
        <Tabs
            name=t("nav.registers")
            tabs=vec![
                Tab::new(t("inventory.title")).count(inventory.count()),
                Tab::new(t("risks.title")).count(risk_count),
                Tab::new(t("safeguards.title")).count(safeguard_count),
            ]
            selected=tab
            on_select=select
            hidden=Signal::derive(move || !session.get())
        />
        {move || {
            match tab.get() {
                RISKS => view! { <risks::Panel list=risks adding=adding_risk/> }.into_any(),
                SAFEGUARDS => {
                    view! { <safeguards::Panel list=safeguards adding=adding_safeguard/> }
                        .into_any()
                }
                _ => {
                    view! {
                        <inventory::Panel
                            inventory=inventory
                            others=others
                            on_risk=Callback::new(move |from| supplier.set(Some(from)))
                        />
                    }
                        .into_any()
                }
            }
        }}
        <inventory::Over inventory=inventory open=in_inventory/>
        <risks::Window open=in_risks list=risks/>
        <safeguards::Window open=in_safeguards list=safeguards/>
        {move || {
            supplier
                .get()
                .map(|source| {
                    view! {
                        <risks::RiskForm
                            risk=None
                            source=source
                            on_close=Callback::new(move |()| supplier.set(None))
                            on_saved=added
                        />
                    }
                })
        }}
    }
}

const HELP: Help = Help {
    page: "/registers",
    title: "nav.registers",
    intro: "registers.help.intro",
    parts: &[
        HelpPart::new(
            "registers.help.inventory.title",
            "registers.help.inventory.text",
        ),
        HelpPart::new("registers.help.risks.title", "registers.help.risks.text"),
        HelpPart::new(
            "registers.help.safeguards.title",
            "registers.help.safeguards.text",
        ),
        HelpPart::new("registers.help.checks.title", "registers.help.checks.text"),
        HelpPart::new(
            "registers.help.evidence.title",
            "registers.help.evidence.text",
        ),
        HelpPart::new(
            "registers.help.findings.title",
            "registers.help.findings.text",
        ),
        HelpPart::new("registers.help.fit.title", "registers.help.fit.text"),
    ],
};
