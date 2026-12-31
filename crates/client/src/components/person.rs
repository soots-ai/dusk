//! A person: a round mark with initials and the name beside it. Its states are described in
//! `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

/// Who something belongs to. It only shows the person.
#[component]
pub fn Person(
    /// The visible name, which assistive software reads.
    #[prop(into)]
    name: TextProp,
    /// Shown in the mark. They only repeat the name, so assistive software skips them.
    #[prop(into)]
    initials: TextProp,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    move || {
        let name = name.clone();
        let initials = initials.clone();
        (!hidden.get()).then(|| {
            view! {
                <span class="person">
                    {mark(initials)}
                    <span class="person-name">{move || name.get()}</span>
                </span>
            }
        })
    }
}

/// The round mark with a person's initials, also where a component writes the name itself.
pub(super) fn mark(initials: TextProp) -> impl IntoView {
    view! {
        <span class="person-mark" aria-hidden="true">
            {move || initials.get()}
        </span>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    /// The HTML of the person "Ana Duarte" with the initials "AD".
    fn render(hidden: bool) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! { <Person name="Ana Duarte" initials="AD" hidden=hidden/> }
                .to_html()
                .replace("<!>", "")
        })
    }

    #[test]
    fn person_shows_the_initials_in_a_silent_mark_and_then_the_name() {
        let html = render(false);
        let (mark, name) = html
            .split_once(">AD</span>")
            .expect("the initials in the mark");
        assert!(mark.contains(r#"class="person-mark""#), "{html}");
        assert!(mark.contains(r#"aria-hidden="true""#), "{html}");
        assert!(name.contains(">Ana Duarte</span>"), "{html}");
        // Only the mark is silent, and the name is written once.
        assert_eq!(html.matches("aria-hidden").count(), 1, "{html}");
        assert_eq!(html.matches("Ana Duarte").count(), 1, "{html}");
    }

    #[test]
    fn hidden_person_is_not_rendered() {
        let html = render(true);
        for absent in ["<span", "Ana Duarte", "AD"] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
