//! Tasks: the list, the form that adds one, the drawer of one, and the blocked ones that the
//! Overview shows. See docs/tasks.md.

use leptos::prelude::view;
use leptos_router::path;

use super::{route, Area, Help, Link};
use crate::icons::Icon;

mod add;
pub mod data;
mod page;
mod panel;

pub use self::{add::AddForm, page::status_badge};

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
    help: &[Help {
        page: "/tasks",
        title: "nav.tasks",
        intro: "tasks.help.intro",
        parts: &[],
    }],
    pages: || {
        vec![
            route(path!("/tasks"), || view! { <page::Tasks/> }),
            route(path!("/tasks/:id"), || view! { <page::Tasks/> }),
        ]
    },
    ..Area::EMPTY
};
