//! The Dusk web client: the side navigation and the pages beside it. What they hold comes from
//! the areas.
// The native tests render views, whose nested types need more than the default of 128.
#![recursion_limit = "256"]

mod account;
mod appearance;
mod areas;
mod capability;
mod components;
mod default_language;
#[cfg(feature = "gallery")]
mod gallery;
mod i18n;
mod icons;
mod invitation_domains;
mod language;
mod needs_attention;
mod no_pack;
mod page_area;
mod page_help;
mod page_states;
mod passkeys;
mod recent_sign_in;
mod settings;
mod side_menu;
mod sign_in;
mod theme;

use areas::Link;
use components::{nav_link::NavLink, page_header::PageHeader};
use i18n::{t, t_with};
use leptos::{
    ev::MouseEvent, html::H1, prelude::*, tachys::view::iterators::StaticVec, wasm_bindgen::JsCast,
    web_sys::Element,
};
use leptos_router::{
    components::{Router, Routes},
    hooks::use_location,
};
use page_area::{PageArea, Scrolling};
use side_menu::{ignore_held_enter, MenuButton, MenuScrim, SideMenu};
use sign_in::{SessionCheck, Unreachable, WhenAnswered};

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
    let search = location.search().unwrap_or_default();
    match areas::ALL
        .iter()
        .find_map(|area| (area.screen)(&path, &search))
    {
        Some(screen) => screen,
        None => {
            let session = sign_in::require_session();
            provide_context(session.capabilities());
            provide_context(session);
            view! {
                <WhenAnswered>
                    <Workspace/>
                </WhenAnswered>
            }
            .into_any()
        }
    }
}

/// The navigation and the pages beside it. A change of language draws them again.
#[component]
fn Workspace() -> impl IntoView {
    provide_context(PageShown(StoredValue::new(false)));
    provide_context(Scrolling::new());
    provide_context(page_help::NoPage::new());
    let menu = SideMenu::new();
    menu.close_on_history();
    provide_context(menu);
    let language = expect_context::<SessionCheck>().language();

    view! {
        <Router>
            <For each=move || [language.get()] key=|language| *language let:_language>
                <Frame/>
            </For>
        </Router>
    }
}

/// All that shows, in the language of the page.
#[component]
fn Frame() -> impl IntoView {
    let scrolling: Scrolling = expect_context();
    let menu: SideMenu = expect_context();
    let pages: StaticVec<_> = areas::ALL
        .iter()
        .flat_map(|area| (area.pages)())
        .collect::<Vec<_>>()
        .into();

    view! {
            <div
                class="side"
                node_ref=scrolling.side
                data-open=move || menu.is_open().then_some("")
                on:keydown=ignore_held_enter
            >
                <p class="brand">
                    <span class="logo"></span>
                    <span class="brand-name" data-test="brand">
                        {t("app.name")}
                    </span>
                </p>
                <Navigation/>
                <div class="side-foot" data-test="side-foot" data-mask=""></div>
            </div>
            <MenuScrim/>
            <div class="page">
                <div class="bar" data-test="bar" data-mask="">
                    <MenuButton/>
                </div>
                <PageArea>
                    <Routes fallback=not_found children=ToChildren::to_children(move || pages)/>
                </PageArea>
            </div>
            <div class="beside-menu" inert=move || menu.is_open()>
                <page_help::WorkspaceHelp/>
            </div>
    }
}

/// The links to the pages, with the one on screen marked.
#[component]
fn Navigation() -> impl IntoView {
    let path = use_location().pathname;
    let link = move |Link { href, label, icon }: Link| {
        let current = Signal::derive(move || is_current(href, &path.read()));
        // "nav.tasks" is found as "nav-tasks".
        let hook = label.replace('.', "-");
        view! { <NavLink href=href label=t(label) icon=icon current=current test_id=hook/> }
    };
    let scrolling: Scrolling = expect_context();
    let menu: SideMenu = expect_context();
    // The link to the page on screen opens it at its top too. Other pages do that themselves.
    // A choice closes the menu of a narrow window, also of the page that is on screen.
    let followed = move |event: MouseEvent| {
        let here = !(event.ctrl_key() || event.meta_key() || event.shift_key() || event.alt_key());
        // A link, or what it holds.
        let on_link = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok())
            .is_some_and(|element| element.matches("a, a *").unwrap_or(false));
        if here && on_link {
            scrolling.to_top();
            menu.dismiss();
        }
    };

    view! {
        <nav aria-label=t("nav.label") on:click=followed>
            {areas::ALL.iter().filter_map(|area| area.link).map(link).collect_view()}
        </nav>
    }
}

/// Whether `path` is the page at `href` or one below it. Nothing is below the start page.
fn is_current(href: &str, path: &str) -> bool {
    path.strip_prefix(href)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn not_found() -> impl IntoView {
    expect_context::<page_help::NoPage>().shown();
    view! { <Page title=t("not-found.title")/> }
}

/// A page with its heading, which takes the focus when the page changes. With `actions` it has a
/// page header, with them at the right and `description` below the title.
#[component]
fn Page(
    title: String,
    #[prop(into, optional)] actions: Option<ViewFn>,
    #[prop(into, optional)] description: Option<String>,
) -> impl IntoView {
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

    let head = match actions {
        Some(actions) => view! {
            <PageHeader title=title description=description heading=heading>
                {actions.run()}
            </PageHeader>
        }
        .into_any(),
        None => view! {
            <h1 node_ref=heading class="page-title" tabindex="-1" data-test="title">
                {title}
            </h1>
        }
        .into_any(),
    };

    view! {
        {head}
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
