//! Settings.

use leptos::prelude::view;
use leptos_router::path;

use super::{route, Area, Link};
use crate::{account::Account, i18n::t, icons::Icon, Page};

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
    pages: || {
        vec![route(path!("/settings"), || {
            view! {
                <Page title=t("nav.settings")/>
                <Account/>
            }
        })]
    },
    ..Area::EMPTY
};
