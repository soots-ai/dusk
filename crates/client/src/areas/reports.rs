//! Reports.

use leptos::prelude::*;
use leptos_router::path;

use super::{listed_procedures, route, start_button, Area, Help, Link, Listed};
use crate::{
    components::empty_state::EmptyState, i18n::t, icons::Icon, page_states::PageStates, Page,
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
                <Reports/>
            }
        })]
    },
    ..Area::EMPTY
};

#[component]
fn Reports() -> impl IntoView {
    let listed = listed_procedures();
    view! {
        <PageStates
            state=listed.state(|_| false)
            on_retry=listed.retry().run
            retrying=listed.retry().busy
        >
            {move || {
                if listed.with(Listed::started) == Some(true) {
                    view! {
                        <EmptyState
                            icon=Icon::FileText
                            title=t("reports.empty.title")
                            text=t("reports.empty.started")
                        />
                    }
                        .into_any()
                } else {
                    view! {
                        <EmptyState
                            icon=Icon::FileText
                            title=t("reports.empty.title")
                            text=t("reports.empty.text")
                        >
                            {start_button(listed)}
                        </EmptyState>
                    }
                        .into_any()
                }
            }}
        </PageStates>
    }
}
