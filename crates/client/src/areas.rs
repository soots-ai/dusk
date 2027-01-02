//! The areas of the client, each in its own file in `areas/`. See docs/areas.md.

use leptos::prelude::{AnyView, IntoAny, IntoView};
use leptos_router::{
    any_nested_route::{AnyNestedRoute, IntoAnyNestedRoute},
    NestedRoute, PossibleRouteMatch,
};

use crate::{capability::Capability, icons::Icon};

/// What an area adds to the client. Leave out what it does not have, with `..Area::EMPTY`.
pub struct Area {
    /// The area's language files: English, then Dutch.
    pub texts: [&'static str; 2],
    /// Its link in the navigation.
    pub link: Option<Link>,
    /// The help of its pages.
    pub help: &'static [Help],
    /// Its pages beside the navigation.
    pub pages: fn() -> Vec<AnyNestedRoute>,
    /// Its screen at a path and query, without the navigation and without asking for a session.
    pub screen: fn(&str, &str) -> Option<AnyView>,
    /// What it adds to a record that is open, below the summary. Nothing when it has no relation
    /// to the record.
    pub record_section: fn(&OpenRecord) -> Option<AnyView>,
}

/// A record that is open, in its window or on its page.
pub struct OpenRecord {
    /// The register it is in, by the address under which its records have their pages, such as
    /// `/registers/inventory`.
    pub register: &'static str,
    pub id: String,
    pub name: String,
}

impl Area {
    pub const EMPTY: Self = Self {
        texts: ["{}", "{}"],
        link: None,
        help: &[],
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

/// The help of a page: what the help button at its lower right opens. Every text is a key.
#[derive(Clone, Copy)]
pub struct Help {
    /// The address of the page. It also stands for the addresses below it, but nothing is below
    /// the start page.
    pub page: &'static str,
    pub title: &'static str,
    pub intro: &'static str,
    pub parts: &'static [HelpPart],
}

/// One part of a page's help: a heading and the text below it.
#[derive(Clone, Copy)]
pub struct HelpPart {
    pub heading: &'static str,
    pub text: &'static str,
    /// What the part is about takes this. Without it the part does not show.
    pub capability: Option<Capability>,
    /// A text in place of `text` for a person who has this capability.
    pub fuller: Option<(Capability, &'static str)>,
}

impl HelpPart {
    /// A part that everyone reads the same.
    pub const fn new(heading: &'static str, text: &'static str) -> Self {
        Self {
            heading,
            text,
            capability: None,
            fuller: None,
        }
    }

    /// Only for a person who has `capability`.
    pub const fn needs(mut self, capability: Capability) -> Self {
        self.capability = Some(capability);
        self
    }

    /// With the text of `key` instead for a person who has `capability`.
    pub const fn fuller(mut self, capability: Capability, key: &'static str) -> Self {
        self.fuller = Some((capability, key));
        self
    }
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

macro_rules! areas {
    ($($name:ident),+ $(,)?) => {
        $(mod $name;)+

        /// Every area. The navigation has their links in this order.
        pub const ALL: &[Area] = &[$($name::AREA),+];
    };
}

pub use invitations::Invitations;
use invitations::{role_name, role_texts};
pub use packs::ProcedurePacks;
pub use people::People;
pub use procedures::{confirmation as procedure_confirmation, listed as listed_procedures};
pub use procedures::{start_button, Listed, Yours};
pub use security_events::SecurityEvents;
pub use security_settings::SecuritySettings;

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
    security_settings,
    invitations,
    people,
    packs,
}
