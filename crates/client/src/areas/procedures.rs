//! Procedures.

use leptos_router::path;

use super::{titled_page, Area, Help, HelpPart, Link};
use crate::{capability::Capability, icons::Icon};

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
    pages: || vec![titled_page(path!("/procedures"), "nav.procedures")],
    ..Area::EMPTY
};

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
