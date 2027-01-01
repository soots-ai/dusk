//! A link of the navigation. Its states are described in `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

use crate::{
    capability::{self, Capability},
    icons::Icon,
};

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
    /// The `data-test` attribute, by which a check of the rendered page finds the link.
    #[prop(optional)]
    test_id: Option<String>,
    /// What opening the page takes. Not rendered at all for a person without it.
    #[prop(into, optional_no_strip)]
    capability: Option<Capability>,
) -> impl IntoView {
    let permitted = capability::permitted(capability);
    move || {
        let href = href.clone();
        let label = label.clone();
        let test_id = test_id.clone();
        (!hidden.get() && permitted.get()).then(|| {
            view! {
                <a
                    href=href
                    class="nav-link"
                    aria-current=move || current.get().then_some("page")
                    data-test=test_id
                >
                    {icon.map(|icon| icon.draw("nav-icon"))}
                    {move || label.get()}
                </a>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::Capabilities;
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

    /// The HTML of a link that takes a capability, once the server has said `held`, if it has.
    fn render_for(held: Option<&[&str]>) -> String {
        let owner = Owner::new();
        owner.with(|| {
            let person = Capabilities::new();
            let held: Option<Vec<String>> =
                held.map(|held| held.iter().copied().map(String::from).collect());
            person.answered(held.as_deref());
            provide_context(person);
            view! { <NavLink href="/tasks" label="Tasks" capability=Capability::InvitePerson/> }
                .to_html()
        })
    }

    #[test]
    fn nav_link_with_a_capability_the_person_has_is_rendered() {
        let html = render_for(Some(&["view", "invite_person"]));
        let (_, text) = parts(&html);
        assert_eq!(text, "Tasks");
    }

    #[test]
    fn nav_link_with_a_capability_the_person_lacks_is_not_rendered() {
        let html = render_for(Some(&["view"]));
        assert!(!html.contains("<a "), "{html}");
        assert!(!html.contains("Tasks"), "{html}");
    }

    #[test]
    fn nav_link_with_a_capability_is_not_rendered_before_the_server_answers() {
        let html = render_for(None);
        assert!(!html.contains("<a "), "{html}");
        assert!(!html.contains("Tasks"), "{html}");
    }

    #[test]
    fn hidden_nav_link_is_not_rendered() {
        let html = render(false, true);
        assert!(!html.contains("<a "), "{html}");
        assert!(!html.contains("Tasks"), "{html}");
    }
}
