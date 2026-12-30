//! The Dusk web client: the side navigation and the pages beside it.

// No screen of the shell uses a component yet: only the gallery and the tests build the library.
#[cfg(any(feature = "gallery", test))]
mod components;
#[cfg(feature = "gallery")]
mod gallery;
mod theme;

use leptos::{html::H1, prelude::*};
use leptos_router::{
    components::{Route, Router, Routes, A},
    path,
};

/// Whether a page was already on screen: every page after the first one is a page change.
#[derive(Clone, Copy)]
struct PageShown(StoredValue<bool>);

fn main() {
    console_error_panic_hook::set_once();
    theme::apply();
    leptos::mount::mount_to_body(App);
    // The shell says what to do if this message stays: the client has started, so it goes.
    if let Some(message) = document().get_element_by_id("start") {
        message.remove();
    }
}

#[component]
fn App() -> impl IntoView {
    provide_context(PageShown(StoredValue::new(false)));

    view! {
        <Router>
            <div class="side">
                <p class="brand">"Dusk"</p>
                <nav aria-label="Main">
                    <A href="/">"Overview"</A>
                    <A href="/procedures">"Procedures"</A>
                    <A href="/registers">"Registers"</A>
                    <A href="/tasks">"Tasks"</A>
                    <A href="/reports">"Reports"</A>
                    <A href="/settings">"Settings"</A>
                </nav>
            </div>
            <main>
                <Routes fallback=not_found>
                    <Route path=path!("/") view=|| view! { <Page title="Overview"/> }/>
                    <Route path=path!("/procedures") view=|| view! { <Page title="Procedures"/> }/>
                    <Route path=path!("/registers") view=|| view! { <Page title="Registers"/> }/>
                    <Route path=path!("/tasks") view=|| view! { <Page title="Tasks"/> }/>
                    <Route path=path!("/reports") view=|| view! { <Page title="Reports"/> }/>
                    <Route path=path!("/settings") view=|| view! { <Page title="Settings"/> }/>
                    <Route path=path!("/gallery") view=gallery_page/>
                </Routes>
            </main>
        </Router>
    }
}

fn not_found() -> impl IntoView {
    view! { <Page title="Page not found"/> }
}

#[cfg(feature = "gallery")]
fn gallery_page() -> impl IntoView {
    view! { <gallery::Gallery/> }
}

/// Without the feature the address is like any other unknown one.
#[cfg(not(feature = "gallery"))]
fn gallery_page() -> impl IntoView {
    not_found()
}

/// A page with its heading, which takes the focus when the page changes.
#[component]
fn Page(title: &'static str) -> impl IntoView {
    let heading = NodeRef::<H1>::new();
    let PageShown(shown) = expect_context();

    Effect::new(move |_| {
        let Some(heading) = heading.get() else {
            return;
        };
        document().set_title(&format!("{title} - Dusk"));
        if shown.get_value() {
            // Fails only for an element that cannot take the focus, which a heading with a tabindex can.
            let _ = heading.focus();
        }
        shown.set_value(true);
    });

    view! {
        <h1 node_ref=heading tabindex="-1">
            {title}
        </h1>
    }
}
