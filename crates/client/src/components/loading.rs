//! A loading state: what a place says while what it shows is on its way. Its states are described
//! in `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

/// A turning ring beside a text, for content that is not there yet.
#[component]
pub fn Loading(
    /// What is on its way.
    #[prop(into)]
    text: TextProp,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    move || {
        let text = text.clone();
        (!hidden.get()).then(|| {
            view! {
                <p class="loading" role="status" aria-busy="true">
                    {move || text.get()}
                </p>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    /// The HTML of a loading state with the text "Loading suppliers" in the given state.
    fn render(hidden: bool) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! { <Loading text="Loading suppliers" hidden=hidden/> }
                .to_html()
                .replace("<!>", "")
        })
    }

    #[test]
    fn loading_shows_the_callers_text_and_says_it_is_busy() {
        let html = render(false);
        assert!(html.contains(r#"role="status""#), "{html}");
        assert!(html.contains(r#"aria-busy="true""#), "{html}");
        assert!(html.contains(">Loading suppliers</p>"), "{html}");
    }

    #[test]
    fn hidden_loading_is_not_rendered() {
        let html = render(true);
        for absent in ["<p", "Loading suppliers"] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
