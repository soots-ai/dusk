//! The overview, the start page.

use leptos::prelude::{view, IntoView};
use leptos_router::path;

use super::{route, Area, Link};
use crate::{i18n::t, icons::Icon, passkeys::Attention, Page};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/overview/en.json"),
        include_str!("../../locales/overview/nl.json"),
    ],
    link: Some(Link {
        href: "/",
        label: "nav.overview",
        icon: Icon::House,
    }),
    pages: || vec![route(path!("/"), page)],
    ..Area::EMPTY
};

fn page() -> impl IntoView {
    view! {
        <Page title=t("nav.overview")/>
        <Attention/>
    }
}
