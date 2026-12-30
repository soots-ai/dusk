//! An empty state: what a place says when there is nothing in it yet. Its states are described in
//! `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

use crate::icons::Icon;

/// An icon, a title and a text in a dashed box, with what can be done about it.
#[component]
pub fn EmptyState(
    /// Drawn above the title. It says nothing that the texts do not.
    icon: Icon,
    /// What there is none of.
    #[prop(into)]
    title: TextProp,
    /// What that means or what to do.
    #[prop(into)]
    text: TextProp,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
    /// The action, below the text.
    #[prop(optional)]
    children: Option<ChildrenFn>,
) -> impl IntoView {
    move || {
        let title = title.clone();
        let text = text.clone();
        let children = children.clone();
        (!hidden.get()).then(|| {
            view! {
                <div class="empty-state">
                    {icon.draw("empty-state-icon")}
                    <p class="empty-state-title">{move || title.get()}</p>
                    <p class="empty-state-text">{move || text.get()}</p>
                    {children
                        .map(|action| view! { <div class="empty-state-action">{action()}</div> })}
                </div>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    /// The HTML of an empty state titled "No suppliers" in the given state.
    fn render(action: bool, hidden: bool) -> String {
        let owner = Owner::new();
        owner.with(|| {
            let html = if action {
                view! {
                    <EmptyState
                        icon=Icon::Package
                        title="No suppliers"
                        text="Add the first one"
                        hidden=hidden
                    >
                        <span>"Add supplier"</span>
                    </EmptyState>
                }
                .to_html()
            } else {
                view! {
                    <EmptyState
                        icon=Icon::Package
                        title="No suppliers"
                        text="Add the first one"
                        hidden=hidden
                    />
                }
                .to_html()
            };
            html.replace("<!>", "")
        })
    }

    #[test]
    fn empty_state_shows_its_title_and_text_under_a_silent_icon() {
        let html = render(false, false);
        assert!(html.contains(">No suppliers</p>"), "{html}");
        assert!(html.contains(">Add the first one</p>"), "{html}");
        let icon = html.split("<svg ").nth(1).expect("an icon");
        let (tag, _) = icon.split_once('>').expect("the tag ends");
        assert!(tag.contains(r#"aria-hidden="true""#), "{html}");
        assert!(!html.contains("empty-state-action"), "{html}");
    }

    #[test]
    fn empty_state_shows_the_callers_action() {
        let html = render(true, false);
        assert!(html.contains("<span>Add supplier</span>"), "{html}");
    }

    #[test]
    fn hidden_empty_state_is_not_rendered() {
        let html = render(true, true);
        for absent in ["<div", "<svg", "No suppliers", "Add"] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
