//! Registers: the inventory. See docs/inventory.md.

use leptos::prelude::view;
use leptos_router::path;

use super::{route, Area, Help, HelpPart, Link};
use crate::icons::Icon;

mod inventory;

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
            route(path!("/registers"), || view! { <inventory::Register/> }),
            route(
                path!("/registers/inventory/:id"),
                || view! { <inventory::Record/> },
            ),
        ]
    },
    ..Area::EMPTY
};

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
