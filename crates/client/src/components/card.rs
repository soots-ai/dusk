//! A card: a container with a title. Its states are described in `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

/// A container with a title, which is also its accessible name. Below the title it can say more,
/// and at the right of the head it can hold an action.
///
/// While `loading`, `error` or `empty` holds a text, that text stands in place of the content.
/// When more than one does, the first of the three in this order is shown.
#[component]
pub fn Card(
    #[prop(into)] title: TextProp,
    /// More about the card, below the title.
    #[prop(into, optional)]
    description: Signal<Option<String>>,
    /// What can be done with the card, at the right of its head: usually a button.
    #[prop(into, optional)]
    action: Option<ViewFn>,
    /// The content is on its way: the text that says so.
    #[prop(into, optional)]
    loading: Signal<Option<String>>,
    /// The content could not be had: the text that says so.
    #[prop(into, optional)]
    error: Signal<Option<String>>,
    /// There is nothing to show: the text that says so.
    #[prop(into, optional)]
    empty: Signal<Option<String>>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
    children: ChildrenFn,
) -> impl IntoView {
    move || {
        let title = title.clone();
        let name = title.clone();
        let children = children.clone();
        let action = action.clone();
        (!hidden.get()).then(|| {
            view! {
                <section class="card" aria-label=move || name.get()>
                    <div class="card-head">
                        <div class="card-heading">
                            <h3 class="card-title">{move || title.get()}</h3>
                            {move || {
                                description
                                    .get()
                                    .map(|text| view! { <p class="card-description">{text}</p> })
                            }}
                        </div>
                        {action
                            .map(|action| view! { <div class="card-action">{action.run()}</div> })}
                    </div>
                    <div
                        class="card-body"
                        aria-busy=move || loading.read().is_some().then_some("true")
                    >
                        {move || {
                            match loading.get().or_else(|| error.get()).or_else(|| empty.get()) {
                                Some(text) => view! { <p class="state">{text}</p> }.into_any(),
                                None => children(),
                            }
                        }}
                    </div>
                </section>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    /// The HTML of a card titled "Supplier", with the content "Acme", in the given state.
    fn render(
        loading: Option<&str>,
        error: Option<&str>,
        empty: Option<&str>,
        hidden: bool,
    ) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! {
                <Card
                    title="Supplier"
                    loading=loading.map(String::from)
                    error=error.map(String::from)
                    empty=empty.map(String::from)
                    hidden=hidden
                >
                    "Acme"
                </Card>
            }
            .to_html()
            .replace("<!>", "")
        })
    }

    /// Checks the title, the name and that `text` stands in place of the content.
    fn shows_instead_of_content(html: &str, text: &str) {
        assert!(html.contains(r#"aria-label="Supplier""#), "{html}");
        assert!(html.contains(">Supplier</h3>"), "{html}");
        assert!(html.contains(&format!(">{text}</p>")), "{html}");
        assert!(!html.contains("Acme"), "{html}");
    }

    #[test]
    fn card_shows_its_title_and_content_under_its_name() {
        let html = render(None, None, None, false);
        assert!(html.starts_with("<section"), "{html}");
        assert!(html.contains(r#"aria-label="Supplier""#), "{html}");
        assert!(html.contains(">Supplier</h3>"), "{html}");
        assert!(html.contains("Acme"), "{html}");
        assert!(!html.contains("aria-busy"), "{html}");
    }

    /// The HTML of a card with a description and an action in its head.
    fn render_head() -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! {
                <Card
                    title="Supplier"
                    description=Some("Checked every year".to_string())
                    action=|| view! { <button type="button">"Plan audit"</button> }
                >
                    "Acme"
                </Card>
            }
            .to_html()
            .replace("<!>", "")
        })
    }

    #[test]
    fn card_shows_the_callers_description_below_its_title() {
        let html = render_head();
        assert!(html.contains(">Checked every year</p>"), "{html}");
        assert!(html.contains(r#"aria-label="Supplier""#), "{html}");
        let title = html.find(">Supplier</h3>").expect("a title");
        assert!(title < html.find("Checked").expect("checked"), "{html}");
    }

    #[test]
    fn card_shows_the_callers_action_in_its_head() {
        let html = render_head();
        let action = html.find(">Plan audit</button>").expect("the action");
        assert!(action < html.find("card-body").expect("a body"), "{html}");
    }

    #[test]
    fn card_without_description_and_action_has_neither() {
        let html = render(None, None, None, false);
        for absent in ["card-description", "card-action"] {
            assert!(!html.contains(absent), "{html}");
        }
    }

    #[test]
    fn empty_card_shows_the_callers_empty_text() {
        let html = render(None, None, Some("No supplier"), false);
        shows_instead_of_content(&html, "No supplier");
        assert!(!html.contains("aria-busy"), "{html}");
    }

    #[test]
    fn loading_card_shows_the_callers_loading_text_and_says_it_is_busy() {
        let html = render(Some("Loading"), None, None, false);
        shows_instead_of_content(&html, "Loading");
        assert!(html.contains(r#"aria-busy="true""#), "{html}");
    }

    #[test]
    fn failed_card_shows_the_callers_error_text() {
        let html = render(None, Some("Not available"), None, false);
        shows_instead_of_content(&html, "Not available");
        assert!(!html.contains("aria-busy"), "{html}");
    }

    #[test]
    fn hidden_card_is_not_rendered() {
        let html = render(None, None, None, true);
        for absent in ["<section", "Supplier", "Acme"] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
