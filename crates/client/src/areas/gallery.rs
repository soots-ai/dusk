//! The component gallery at `/gallery`, there only with the Cargo feature `gallery`.

use leptos::prelude::IntoView;
use leptos_router::path;

use super::{route, Area};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/gallery/en.json"),
        include_str!("../../locales/gallery/nl.json"),
    ],
    pages: || vec![route(path!("/gallery"), page)],
    ..Area::EMPTY
};

#[cfg(feature = "gallery")]
fn page() -> impl IntoView {
    leptos::prelude::view! { <crate::gallery::Gallery/> }
}

/// Without the feature the address is like any other unknown one.
#[cfg(not(feature = "gallery"))]
fn page() -> impl IntoView {
    crate::not_found()
}
