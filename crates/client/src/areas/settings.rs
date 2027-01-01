//! Settings.

use leptos_router::path;

use super::{titled_page, Area, Link};
use crate::icons::Icon;

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/settings/en.json"),
        include_str!("../../locales/settings/nl.json"),
    ],
    link: Some(Link {
        href: "/settings",
        label: "nav.settings",
        icon: Icon::Settings,
    }),
    pages: || vec![titled_page(path!("/settings"), "nav.settings")],
    ..Area::EMPTY
};
