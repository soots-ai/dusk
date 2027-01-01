//! Settings.

use super::{Area, Link};
use crate::{icons::Icon, settings};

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
    pages: settings::pages,
    ..Area::EMPTY
};
