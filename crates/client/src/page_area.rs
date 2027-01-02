//! The page area below the top bar. It scrolls, not the document, so the client does for it what
//! a browser does for a document: a new page starts at its top, Back and Forward return to where
//! the reader was, and the scrolling keys work before anything has the focus.

use std::collections::HashMap;

use leptos::{
    ev,
    html::{Div, Main},
    prelude::*,
    wasm_bindgen::{JsCast, JsValue},
    web_sys::{Element, KeyboardEvent},
};
use leptos_router::hooks::use_location;
use serde::Deserialize;

use crate::side_menu::SideMenu;

/// How far an arrow key scrolls, and how much of what shows a page key does.
const LINE: i32 = 40;
const SCREEN: f64 = 0.875;

/// What scrolls, for whoever opens pages.
#[derive(Clone, Copy)]
pub struct Scrolling {
    area: NodeRef<Main>,
    /// The navigation beside the page area, which scrolls too in a low window.
    pub side: NodeRef<Div>,
    /// Where each history entry was scrolled to, under the number the entry carries.
    positions: StoredValue<HashMap<u64, i32>>,
}

impl Scrolling {
    pub fn new() -> Self {
        Self {
            area: NodeRef::new(),
            side: NodeRef::new(),
            positions: StoredValue::new(HashMap::new()),
        }
    }

    pub fn to_top(self) {
        if let Some(area) = self.area.get_untracked() {
            area.set_scroll_top(0);
        }
    }

    /// Keeps the position for the history entry on screen. `path` is the router's: until the
    /// address has followed it, the next page can already be drawn under the last entry.
    pub fn remember(self, path: &str) {
        if window().location().pathname().ok().as_deref() != Some(path) {
            return;
        }
        let Some(area) = self.area.get_untracked() else {
            return;
        };
        if let Some(entry) = entry().or_else(number_entry) {
            self.positions.update_value(|positions| {
                positions.insert(entry, area.scroll_top());
            });
        }
    }

    /// After Back or Forward: scrolls to where the entry now in the address was left, once its
    /// page is drawn.
    fn restore(self) {
        let top = entry()
            .and_then(|entry| {
                self.positions
                    .with_value(|positions| positions.get(&entry).copied())
            })
            .unwrap_or(0);
        request_animation_frame(move || {
            if let Some(area) = self.area.get_untracked() {
                area.set_scroll_top(top);
            }
        });
    }

    /// The browser gives a scrolling key to the document when nothing in the page area has the
    /// focus, and the document does not scroll: the page area takes it then.
    fn by_key(self, event: &KeyboardEvent) {
        if event.default_prevented() || event.ctrl_key() || event.alt_key() || event.meta_key() {
            return;
        }
        // Shift with any other key than Space extends the selection, which the browser does.
        if event.shift_key() && event.key() != " " {
            return;
        }
        let (Some(area), Some(side)) = (self.area.get_untracked(), self.side.get_untracked())
        else {
            return;
        };
        let Some(target) = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok())
        else {
            return;
        };
        // Nothing has the focus, or a link of a navigation that has nothing to scroll itself.
        let outside = target.matches("body").unwrap_or(false)
            || (target.matches(".side a").unwrap_or(false)
                && side.scroll_height() <= side.client_height());
        // A dialog, or the menu of a narrow window: the page behind it stays where it is.
        let modal = document()
            .query_selector_all("dialog[open], .side[data-open]")
            .is_ok_and(|open| open.length() > 0);
        if !outside || modal {
            return;
        }
        let screen = (f64::from(area.client_height()) * SCREEN) as i32;
        let top = area.scroll_top();
        let to = match event.key().as_str() {
            "ArrowUp" => top - LINE,
            "ArrowDown" => top + LINE,
            "PageUp" => top - screen,
            "PageDown" => top + screen,
            " " if event.shift_key() => top - screen,
            " " => top + screen,
            "Home" => 0,
            "End" => area.scroll_height(),
            _ => return,
        };
        event.prevent_default();
        area.set_scroll_top(to);
    }
}

/// The number of the history entry in the address, when it has one.
fn entry() -> Option<u64> {
    let state = window().history().ok()?.state().ok()?;
    number_of(&state).map(f64::to_bits)
}

/// The number a history state carries: the state itself, or the `number` of a state that holds
/// more, as JSON.
pub fn number_of(state: &JsValue) -> Option<f64> {
    state.as_f64().or_else(|| {
        serde_json::from_str::<Numbered>(&state.as_string()?)
            .ok()
            .map(|state| state.number)
    })
}

#[derive(Deserialize)]
struct Numbered {
    number: f64,
}

/// Gives the entry a number. The router leaves the state of its entries empty.
fn number_entry() -> Option<u64> {
    let history = window().history().ok()?;
    let state = history.state().ok()?;
    if !state.is_null() && !state.is_undefined() {
        return None;
    }
    let number = js_sys::Math::random();
    history.replace_state(&JsValue::from_f64(number), "").ok()?;
    Some(number.to_bits())
}

/// The page area around the pages.
#[component]
pub fn PageArea(children: Children) -> impl IntoView {
    let scrolling: Scrolling = expect_context();
    let menu: SideMenu = expect_context();
    let path = use_location().pathname;
    let history = window_event_listener(ev::popstate, move |_| scrolling.restore());
    let keys = window_event_listener(ev::keydown, move |event| scrolling.by_key(&event));
    on_cleanup(move || {
        history.remove();
        keys.remove();
    });

    view! {
        <main
            node_ref=scrolling.area
            data-test="content"
            data-mask=""
            // Out of reach while the menu of a narrow window is over it.
            inert=move || menu.is_open()
            on:scroll=move |_| scrolling.remember(&path.read_untracked())
        >
            {children()}
        </main>
    }
}
