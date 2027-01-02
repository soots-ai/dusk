//! The menu button of a narrow window, which has no room for the navigation beside the page. The
//! navigation then opens over the page, and what is behind it cannot be reached until it closes.
//! The style sheet says how narrow that is: where the button does not show, there is no menu.

use leptos::{
    ev,
    html::Div,
    prelude::*,
    wasm_bindgen::JsCast,
    web_sys::{HtmlElement, KeyboardEvent},
};

use crate::{
    components::button::{Button, ButtonKind},
    i18n::t,
    icons::Icon,
    page_area::Scrolling,
};

/// What the button, the navigation and the page beside it share.
#[derive(Clone, Copy)]
pub struct SideMenu {
    open: RwSignal<bool>,
    /// Around the button: it takes no room in a wide window.
    button: NodeRef<Div>,
}

impl SideMenu {
    pub fn new() -> Self {
        Self {
            open: RwSignal::new(false),
            button: NodeRef::new(),
        }
    }

    pub fn is_open(self) -> bool {
        self.open.get()
    }

    /// Back and Forward close the menu. Call this before the router is built: listeners run in
    /// the order they were added, and the page that the router then draws must be in reach to
    /// take the focus from the button.
    pub fn close_on_history(self) {
        let history = window_event_listener(ev::popstate, move |_| self.dismiss());
        on_cleanup(move || history.remove());
    }

    /// Closes an open menu and gives the focus back to the button. A new page then takes it to
    /// its heading.
    pub fn dismiss(self) {
        if !self.open.get_untracked() {
            return;
        }
        self.open.set(false);
        if let Some(button) = self
            .button
            .get_untracked()
            .and_then(|around| around.first_element_child())
            .and_then(|button| button.dyn_into::<HtmlElement>().ok())
        {
            // Fails only for an element that cannot take the focus, which a button can.
            let _ = button.focus();
        }
    }

    fn toggle(self, side: NodeRef<Div>) {
        if self.open.get_untracked() {
            self.dismiss();
            return;
        }
        self.open.set(true);
        // Once the menu is drawn open: a hidden link cannot take the focus.
        request_animation_frame(move || {
            let first = side
                .get_untracked()
                .and_then(|side| side.query_selector_all("a").ok())
                .and_then(|links| links.item(0))
                .and_then(|link| link.dyn_into::<HtmlElement>().ok());
            if let Some(first) = first {
                let _ = first.focus();
            }
        });
    }

    /// A window that has become wide shows the navigation beside the page again.
    fn widened(self) {
        let gone = self
            .button
            .get_untracked()
            .is_some_and(|around| around.offset_width() == 0);
        if gone {
            self.open.set(false);
        }
    }
}

/// A held Enter does nothing: the press that opened the menu would otherwise go on to close it,
/// or to follow its first link.
pub fn ignore_held_enter(event: KeyboardEvent) {
    if event.key() == "Enter" && event.repeat() {
        event.prevent_default();
    }
}

/// The button in the top bar, and what closes the menu that it opens.
#[component]
pub fn MenuButton() -> impl IntoView {
    let menu: SideMenu = expect_context();
    let scrolling: Scrolling = expect_context();
    let keys = window_event_listener(ev::keydown, move |event: KeyboardEvent| {
        if event.key() == "Escape" && menu.open.get_untracked() && !event.default_prevented() {
            // Escape closes the menu only, not also what is under it.
            event.prevent_default();
            menu.dismiss();
        }
    });
    let size = window_event_listener(ev::resize, move |_| menu.widened());
    on_cleanup(move || {
        keys.remove();
        size.remove();
    });

    view! {
        <div class="side-menu-button" node_ref=menu.button on:keydown=ignore_held_enter>
            <Button
                label=t("nav.menu")
                icon=Icon::Menu
                icon_only=true
                kind=ButtonKind::Quiet
                on_press=move |()| menu.toggle(scrolling.side)
                attr:aria-expanded=move || menu.is_open().to_string()
                // Behind the open menu, so Tab passes it. Assistive software still finds it.
                attr:tabindex=move || menu.is_open().then_some("-1")
            />
        </div>
    }
}

/// Dims the page beside the open menu. A tap on it closes the menu.
#[component]
pub fn MenuScrim() -> impl IntoView {
    let menu: SideMenu = expect_context();
    move || {
        menu.is_open().then(|| {
            view! { <div class="side-scrim" aria-hidden="true" on:click=move |_| menu.dismiss()></div> }
        })
    }
}
