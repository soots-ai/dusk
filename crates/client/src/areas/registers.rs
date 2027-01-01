//! Registers.

use leptos_router::path;

use super::{titled_page, Area, Link};
use crate::icons::Icon;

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
    pages: || vec![titled_page(path!("/registers"), "nav.registers")],
    ..Area::EMPTY
};
