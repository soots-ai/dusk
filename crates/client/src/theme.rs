//! The theme chosen on this device. The colours themselves are in `theme.css`.

use std::cell::RefCell;

use leptos::prelude::{document, window};
use wasm_bindgen::{closure::Closure, JsCast};
use web_sys::MediaQueryList;

/// Where the choice is stored: `light`, `dark` or `system`.
const KEY: &str = "dusk.theme";

/// What a person can choose.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Theme {
    #[default]
    Light,
    Dark,
    /// What the device prefers, also when that changes.
    System,
}

impl Theme {
    fn code(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    /// Light for anything else than the other two codes.
    fn from_code(code: Option<&str>) -> Self {
        match code {
            Some("dark") => Self::Dark,
            Some("system") => Self::System,
            _ => Self::Light,
        }
    }
}

/// The device's preference while the page follows it.
struct Followed {
    preference: MediaQueryList,
    _changed: Closure<dyn Fn()>,
}

impl Drop for Followed {
    fn drop(&mut self) {
        self.preference.set_onchange(None);
    }
}

thread_local! {
    static FOLLOWED: RefCell<Option<Followed>> = const { RefCell::new(None) };
}

/// The stored choice. Light when there is none, or when storage cannot be read.
pub fn chosen() -> Theme {
    let stored = window()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|storage| storage.get_item(KEY).ok().flatten());
    Theme::from_code(stored.as_deref())
}

/// Shows the stored choice.
pub fn apply() {
    follow(chosen());
}

/// Stores `theme` on this device and shows it. Without storage it shows until the page is left.
pub fn choose(theme: Theme) {
    if let Ok(Some(storage)) = window().local_storage() {
        let _ = storage.set_item(KEY, theme.code());
    }
    follow(theme);
}

fn follow(theme: Theme) {
    let followed = match theme {
        Theme::System => follow_system(),
        Theme::Light | Theme::Dark => {
            show(theme == Theme::Dark);
            None
        }
    };
    // What was followed before is let go.
    let before = FOLLOWED.with(|held| held.replace(None));
    drop(before);
    FOLLOWED.with(|held| held.replace(followed));
}

/// Marks the root element with the set that `theme.css` is to use.
fn show(dark: bool) {
    if let Some(root) = document().document_element() {
        // Fails only for an invalid attribute name, which this is not.
        let _ = root.set_attribute("data-theme", if dark { "dark" } else { "light" });
    }
}

/// Shows what the browser prefers, also when the preference changes later.
fn follow_system() -> Option<Followed> {
    let preference = window()
        .match_media("(prefers-color-scheme: dark)")
        .ok()
        .flatten()?;
    show(preference.matches());
    let current = preference.clone();
    let changed = Closure::<dyn Fn()>::new(move || show(current.matches()));
    preference.set_onchange(Some(changed.as_ref().unchecked_ref()));
    Some(Followed {
        preference,
        _changed: changed,
    })
}
