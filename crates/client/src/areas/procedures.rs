//! Procedures.

use leptos_router::path;

use super::{titled_page, Area, Link};
use crate::icons::Icon;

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
    pages: || vec![titled_page(path!("/procedures"), "nav.procedures")],
    ..Area::EMPTY
};
