//! Registers: the inventory. See docs/inventory.md.

use leptos::prelude::view;
use leptos_router::path;

use super::{route, Area, Link};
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
