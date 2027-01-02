//! The areas of the client, each in its own file in `areas/`. See docs/areas.md.

use leptos::prelude::{view, AnyView, IntoAny, IntoView};
use leptos_router::{
    any_nested_route::{AnyNestedRoute, IntoAnyNestedRoute},
    NestedRoute, PossibleRouteMatch,
};

use crate::{i18n::t, icons::Icon, Page};

/// What an area adds to the client. Leave out what it does not have, with `..Area::EMPTY`.
pub struct Area {
    /// The area's language files: English, then Dutch.
    pub texts: [&'static str; 2],
    /// Its link in the navigation.
    pub link: Option<Link>,
    /// Its pages beside the navigation.
    pub pages: fn() -> Vec<AnyNestedRoute>,
    /// Its screen at a path and query, without the navigation and without asking for a session.
    pub screen: fn(&str, &str) -> Option<AnyView>,
    /// What it adds to a record that is open, below the summary. Nothing when it has no relation
    /// to the record.
    pub record_section: fn(&OpenRecord) -> Option<AnyView>,
}

/// A record that is open, in its window or on its page.
// No area of the program reads it yet.
#[allow(dead_code)]
pub struct OpenRecord {
    /// The register it is in, by the address under which its records have their pages, such as
    /// `/registers/inventory`.
    pub register: &'static str,
    pub id: String,
}

impl Area {
    pub const EMPTY: Self = Self {
        texts: ["{}", "{}"],
        link: None,
        pages: Vec::new,
        screen: |_, _| None,
        record_section: |_| None,
    };
}

/// A link of the navigation.
#[derive(Clone, Copy)]
pub struct Link {
    pub href: &'static str,
    /// The key of the visible text.
    pub label: &'static str,
    pub icon: Icon,
}

/// A route to what `view` shows.
pub fn route<Path, View>(
    path: Path,
    view: impl Fn() -> View + Send + Clone + 'static,
) -> AnyNestedRoute
where
    Path: PossibleRouteMatch + Clone + Send + 'static,
    View: IntoView + 'static,
{
    NestedRoute::new(path, move || view().into_any()).into_any_nested_route()
}

/// A route to a page that has only its heading, the text of `title`.
pub fn titled_page<Path>(path: Path, title: &'static str) -> AnyNestedRoute
where
    Path: PossibleRouteMatch + Clone + Send + 'static,
{
    route(path, move || view! { <Page title=t(title)/> })
}

macro_rules! areas {
    ($($name:ident),+ $(,)?) => {
        $(mod $name;)+

        /// Every area. The navigation has their links in this order.
        pub const ALL: &[Area] = &[$($name::AREA),+];
    };
}

pub use invitations::Invitations;
pub use security_events::SecurityEvents;

// One line for each area.
areas! {
    overview,
    procedures,
    registers,
    tasks,
    reports,
    settings,
    sign_in,
    gallery,
    test_action,
    security_events,
    records,
    passkeys,
    organization,
    invitations,
}
