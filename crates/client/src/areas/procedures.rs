//! Procedures.

use leptos::prelude::*;
use leptos_router::path;

use super::{route, Area, Help, HelpPart, Link};
use crate::{
    capability::Capability,
    i18n::t,
    icons::Icon,
    no_pack::NoPack,
    page_states::{PageStates, State},
    Page,
};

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
        vec![route(path!("/procedures"), || {
            view! {
                <Page title=t("nav.procedures")/>
                <PageStates state=State::Empty empty=|| view! { <NoPack/> }/>
            }
        })]
    },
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
