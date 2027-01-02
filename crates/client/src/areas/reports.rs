//! Reports.

use leptos_router::path;

use super::{titled_page, Area, Help, Link};
use crate::icons::Icon;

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
    pages: || vec![titled_page(path!("/reports"), "nav.reports")],
    ..Area::EMPTY
};
