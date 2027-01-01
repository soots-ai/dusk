//! The Dusk web client: the side navigation and the pages beside it.

mod components;
#[cfg(feature = "gallery")]
mod gallery;
mod i18n;
mod icons;
mod page_area;
mod sign_in;
mod theme;

use components::nav_link::NavLink;
use i18n::{t, t_with};
use icons::Icon;
use leptos::{ev::MouseEvent, html::H1, prelude::*, wasm_bindgen::JsCast, web_sys::Element};
use leptos_router::{
    components::{Route, Router, Routes},
    hooks::use_location,
    path,
};
use page_area::{PageArea, Scrolling};
use sign_in::{AuthScreen, Unreachable};

/// Whether a page was already on screen: every page after the first one is a page change.
#[derive(Clone, Copy)]
struct PageShown(StoredValue<bool>);

fn main() {
    console_error_panic_hook::set_once();
    theme::apply();
    i18n::init();
    leptos::mount::mount_to_body(App);
    // The shell says what to do if this message stays: the client has started, so it goes.
    if let Some(message) = document().get_element_by_id("start") {
        message.remove();
    }
}

#[component]
fn App() -> impl IntoView {
    let location = window().location();
    // Fails only outside a page, where nothing runs this.
    let path = location.pathname().unwrap_or_default();
    match sign_in::screen(&path, &location.search().unwrap_or_default()) {
        Some(screen) => view! { <AuthScreen screen=screen/> }.into_any(),
        None => {
            provide_context(sign_in::require_session());
            view! { <Workspace/> }.into_any()
        }
    }
}

/// The navigation and the pages beside it.
#[component]
fn Workspace() -> impl IntoView {
    provide_context(PageShown(StoredValue::new(false)));
    let scrolling = Scrolling::new();
    provide_context(scrolling);

    view! {
        <Router>
            <div class="side" node_ref=scrolling.side>
                <p class="brand">
                    <span class="logo"></span>
                    <span class="brand-name" data-test="brand">
                        {t("app.name")}
                    </span>
                </p>
                <Navigation/>
                <div class="side-foot" data-test="side-foot" data-mask=""></div>
            </div>
            <div class="page">
                <div class="bar" data-test="bar" data-mask=""></div>
                <PageArea>
                    <Routes fallback=not_found>
                        <Route path=path!("/") view=|| view! { <Page title=t("nav.overview")/> }/>
                        <Route path=path!("/procedures") view=|| view! { <Page title=t("nav.procedures")/> }/>
                        <Route path=path!("/registers") view=|| view! { <Page title=t("nav.registers")/> }/>
                        <Route path=path!("/tasks") view=|| view! { <Page title=t("nav.tasks")/> }/>
                        <Route path=path!("/reports") view=|| view! { <Page title=t("nav.reports")/> }/>
                        <Route path=path!("/settings") view=|| view! { <Page title=t("nav.settings")/> }/>
                        <Route path=path!("/gallery") view=gallery_page/>
                    </Routes>
                </PageArea>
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
        // "nav.tasks" is found as "nav-tasks".
        let hook = label.replace('.', "-");
        view! { <NavLink href=href label=t(label) icon=icon current=current test_id=hook/> }
    };
    let scrolling: Scrolling = expect_context();
    // The link to the page on screen opens it at its top too. Other pages do that themselves.
    let followed = move |event: MouseEvent| {
        let here = !(event.ctrl_key() || event.meta_key() || event.shift_key() || event.alt_key());
        // A link, or what it holds.
        let on_link = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok())
            .is_some_and(|element| element.matches("a, a *").unwrap_or(false));
        if here && on_link {
            scrolling.to_top();
        }
    };

    view! {
        <nav aria-label=t("nav.label") on:click=followed>
            {link("/", "nav.overview", Icon::House)}
            {link("/procedures", "nav.procedures", Icon::ListChecks)}
            {link("/registers", "nav.registers", Icon::Library)}
            {link("/tasks", "nav.tasks", Icon::CircleCheck)}
            {link("/reports", "nav.reports", Icon::FileText)}
            {link("/settings", "nav.settings", Icon::Settings)}
        </nav>
    }
}

/// Whether `path` is the page at `href` or one below it. Nothing is below the start page.
fn is_current(href: &str, path: &str) -> bool {
    path.strip_prefix(href)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn not_found() -> impl IntoView {
    view! { <Page title=t("not-found.title")/> }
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
fn Page(title: String) -> impl IntoView {
    let heading = NodeRef::<H1>::new();
    let PageShown(shown) = expect_context();
    let scrolling: Scrolling = expect_context();
    let document_title = t_with("page.title", &[("page", &title)]);

    Effect::new(move |_| {
        let Some(heading) = heading.get() else {
            return;
        };
        document().set_title(&document_title);
        if shown.get_value() {
            scrolling.to_top();
            // Fails only for an element that cannot take the focus, which a heading with a tabindex can.
            let _ = heading.focus();
        }
        shown.set_value(true);
    });

    view! {
        <h1 node_ref=heading class="page-title" tabindex="-1" data-test="title">
            {title}
        </h1>
        <Unreachable/>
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
