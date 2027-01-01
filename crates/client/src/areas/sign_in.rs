//! Sign in: the sign in page, the page after a session ended, and their texts.

use leptos::prelude::{view, IntoAny};

use super::Area;
use crate::sign_in::{self, AuthScreen};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/sign_in/en.json"),
        include_str!("../../locales/sign_in/nl.json"),
    ],
    screen: |path, search| {
        sign_in::screen(path, search).map(|screen| view! { <AuthScreen screen=screen/> }.into_any())
    },
    ..Area::EMPTY
};
