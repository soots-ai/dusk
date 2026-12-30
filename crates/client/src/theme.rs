//! Applies the theme chosen on this device. The colours themselves are in `theme.css`.

use leptos::prelude::{document, window};
use wasm_bindgen::{closure::Closure, JsCast};

/// Where the choice is stored: `light`, `dark` or `system`.
const KEY: &str = "dusk.theme";

/// Shows the stored choice. Light when there is none, or when storage cannot be read.
pub fn apply() {
    let stored = window()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|storage| storage.get_item(KEY).ok().flatten());
    match stored.as_deref() {
        Some("dark") => show(true),
        Some("system") => follow_system(),
        _ => show(false),
    }
}

/// Marks the root element with the set that `theme.css` is to use.
fn show(dark: bool) {
    if let Some(root) = document().document_element() {
        // Fails only for an invalid attribute name, which this is not.
        let _ = root.set_attribute("data-theme", if dark { "dark" } else { "light" });
    }
}

/// Shows what the browser prefers, also when the preference changes later.
fn follow_system() {
    let Ok(Some(preference)) = window().match_media("(prefers-color-scheme: dark)") else {
        return;
    };
    show(preference.matches());
    let current = preference.clone();
    let changed = Closure::<dyn Fn()>::new(move || show(current.matches()));
    preference.set_onchange(Some(changed.as_ref().unchecked_ref()));
    // Lives as long as the page.
    changed.forget();
}
