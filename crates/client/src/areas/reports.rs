//! Reports.

use leptos::prelude::*;
use leptos_router::path;

use super::{route, Area, Help, Link};
use crate::{
    components::empty_state::EmptyState,
    i18n::t,
    icons::Icon,
    page_states::{PageStates, State},
    Page,
};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/reports/en.json"),
        include_str!("../../locales/reports/nl.json"),
    ],
    link: Some(Link {
        href: "/reports",
        label: "nav.reports",
        icon: Icon::FileText,
    }),
    help: &[Help {
        page: "/reports",
        title: "nav.reports",
        intro: "reports.help.intro",
        parts: &[],
    }],
    pages: || {
        vec![route(path!("/reports"), || {
            view! {
                <Page title=t("nav.reports")/>
                <PageStates state=State::Empty empty=nothing/>
            }
        })]
    },
    ..Area::EMPTY
};

fn nothing() -> impl IntoView {
    view! {
        <EmptyState
            icon=Icon::FileText
            title=t("reports.empty.title")
            text=t("reports.empty.text")
        />
    }
}
