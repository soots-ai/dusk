//! The Dusk web client: the side navigation and the pages beside it.

mod components;
#[cfg(feature = "gallery")]
mod gallery;
mod icons;
mod theme;

use components::nav_link::NavLink;
use icons::Icon;
use leptos::{html::H1, prelude::*};
use leptos_router::{
    components::{Route, Router, Routes},
    hooks::use_location,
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
                <p class="brand">
                    <span class="logo">
                        <img src="/assets/favicon.svg" alt=""/>
                    </span>
                    "Dusk"
                </p>
                <Navigation/>
            </div>
            <div class="page">
                <div class="bar"></div>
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
            </div>
        </Router>
    }
}

/// The links to the pages, with the one on screen marked.
#[component]
fn Navigation() -> impl IntoView {
    let path = use_location().pathname;
    let link = move |href: &'static str, label: &'static str, icon: Icon| {
        let current = Signal::derive(move || is_current(href, &path.read()));
        view! { <NavLink href=href label=label icon=icon current=current/> }
    };

    view! {
        <nav aria-label="Main">
            {link("/", "Overview", Icon::House)}
            {link("/procedures", "Procedures", Icon::ListChecks)}
            {link("/registers", "Registers", Icon::Library)}
            {link("/tasks", "Tasks", Icon::CircleCheck)}
            {link("/reports", "Reports", Icon::FileText)}
            {link("/settings", "Settings", Icon::Settings)}
        </nav>
    }
}

/// Whether `path` is the page at `href` or one below it. Nothing is below the start page.
fn is_current(href: &str, path: &str) -> bool {
    path.strip_prefix(href)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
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

#[cfg(test)]
mod tests {
    use super::is_current;

    #[test]
    fn a_link_is_current_on_its_page_and_below_it_but_nothing_is_below_the_start_page() {
        for (href, path) in [
            ("/", "/"),
            ("/tasks", "/tasks"),
            ("/tasks", "/tasks/"),
            ("/tasks", "/tasks/x"),
        ] {
            assert!(is_current(href, path), "{href} on {path}");
        }
        for (href, path) in [
            ("/", "/tasks"),
            ("/", "/no-such-page"),
            ("/tasks", "/"),
            ("/tasks", "/tasksx"),
            ("/tasks", "/reports"),
        ] {
            assert!(!is_current(href, path), "{href} on {path}");
        }
    }
}
