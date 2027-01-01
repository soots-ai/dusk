//! Tasks.

use leptos_router::path;

use super::{titled_page, Area, Link};
use crate::icons::Icon;

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/tasks/en.json"),
        include_str!("../../locales/tasks/nl.json"),
    ],
    link: Some(Link {
        href: "/tasks",
        label: "nav.tasks",
        icon: Icon::CircleCheck,
    }),
    pages: || vec![titled_page(path!("/tasks"), "nav.tasks")],
    ..Area::EMPTY
};
