//! A link of the navigation. Its states are described in `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

use crate::icons::{Icon, Shape};

/// A link to a page of the client. The router follows it without loading the page again.
#[component]
pub fn NavLink(
    /// The address of the page it leads to.
    #[prop(into)]
    href: String,
    /// The visible text, which is also the accessible name.
    #[prop(into)]
    label: TextProp,
    /// Drawn before the text. It says nothing that the text does not.
    #[prop(optional)]
    icon: Option<Icon>,
    /// Its page is the one on screen: it is marked, also for assistive software.
    #[prop(into, optional)]
    current: Signal<bool>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    move || {
        let href = href.clone();
        let label = label.clone();
        (!hidden.get()).then(|| {
            view! {
                <a
                    href=href
                    class="nav-link"
                    aria-current=move || current.get().then_some("page")
                >
                    {icon.map(drawing)}
                    {move || label.get()}
                </a>
            }
        })
    }
}

/// The icon as lines in the colour of the text, hidden from assistive software.
fn drawing(icon: Icon) -> impl IntoView {
    let shapes = icon
        .shapes()
        .iter()
        .map(|shape| match *shape {
            Shape::Path(d) => view! { <path d=d/> }.into_any(),
            Shape::Circle(r) => view! { <circle cx="12" cy="12" r=r/> }.into_any(),
        })
        .collect_view();

    view! {
        <svg
            class="nav-icon"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
        >
            {shapes}
        </svg>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    /// The HTML of a link to `/tasks` in the given state, labelled "Tasks".
    fn render(current: bool, hidden: bool) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! { <NavLink href="/tasks" label="Tasks" current=current hidden=hidden/> }.to_html()
        })
    }

    /// The opening tag of the one link in `html`, and the text inside it.
    fn parts(html: &str) -> (&str, String) {
        assert_eq!(html.matches("<a ").count(), 1, "{html}");
        let link = &html[html.find("<a ").expect("a link")..];
        let (tag, rest) = link.split_once('>').expect("the tag ends");
        let (text, _) = rest.split_once("</a>").expect("the link ends");
        (tag, text.replace("<!>", ""))
    }

    #[test]
    fn normal_nav_link_leads_to_its_page_under_the_callers_text() {
        let html = render(false, false);
        let (tag, text) = parts(&html);
        assert_eq!(text, "Tasks");
        assert!(tag.contains(r#"href="/tasks""#), "{tag}");
        assert!(!tag.contains("aria-current"), "{tag}");
    }

    #[test]
    fn current_nav_link_says_it_is_the_page_on_screen() {
        let html = render(true, false);
        let (tag, _) = parts(&html);
        assert!(tag.contains(r#"aria-current="page""#), "{tag}");
    }

    #[test]
    fn hidden_nav_link_is_not_rendered() {
        let html = render(false, true);
        assert!(!html.contains("<a "), "{html}");
        assert!(!html.contains("Tasks"), "{html}");
    }
}
