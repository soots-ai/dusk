//! A badge: a short status. Its states are described in `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

/// What a badge says about the status, shown by its colours.
#[derive(Clone, Copy, Default)]
pub enum BadgeKind {
    #[default]
    Neutral,
    Good,
    Warning,
    Bad,
    // No screen shows this one yet.
    #[cfg(any(feature = "gallery", test))]
    Info,
    /// The current one of a few.
    Accent,
    /// Without a background: a border only.
    Outlined,
}

impl BadgeKind {
    /// Its name in the markup, which the styles follow.
    fn name(self) -> &'static str {
        match self {
            Self::Neutral | Self::Accent | Self::Outlined => "neutral",
            Self::Good => "good",
            Self::Warning => "warning",
            Self::Bad => "bad",
            #[cfg(any(feature = "gallery", test))]
            Self::Info => "info",
        }
    }
}

/// A status chip. Its text says the status: the colours only repeat it.
#[component]
pub fn Badge(
    /// The visible text, which is also the accessible name.
    #[prop(into)]
    text: TextProp,
    #[prop(into, optional)] kind: Signal<BadgeKind>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    move || {
        let text = text.clone();
        let name = text.clone();
        (!hidden.get()).then(|| {
            view! {
                <span
                    class="badge"
                    data-kind=move || kind.get().name()
                    data-accent=move || matches!(kind.get(), BadgeKind::Accent).then_some("true")
                    data-outlined=move || matches!(kind.get(), BadgeKind::Outlined).then_some("true")
                    role="note"
                    aria-label=move || name.get()
                >
                    {move || text.get()}
                </span>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    /// The HTML of a badge of the given kind, with the text "Paid".
    fn render(kind: BadgeKind, hidden: bool) -> String {
        let owner = Owner::new();
        owner.with(|| view! { <Badge text="Paid" kind=kind hidden=hidden/> }.to_html())
    }

    /// The opening tag of the one badge in `html`, and the text inside it.
    fn parts(html: &str) -> (&str, String) {
        assert_eq!(html.matches("<span").count(), 1, "{html}");
        let badge = &html[html.find("<span").expect("a badge")..];
        let (tag, rest) = badge.split_once('>').expect("the tag ends");
        let (text, _) = rest.split_once("</span>").expect("the badge ends");
        (tag, text.replace("<!>", ""))
    }

    #[test]
    fn badge_of_each_kind_shows_the_callers_text_and_is_marked_as_its_kind() {
        for (kind, name) in [
            (BadgeKind::Neutral, "neutral"),
            (BadgeKind::Good, "good"),
            (BadgeKind::Warning, "warning"),
            (BadgeKind::Bad, "bad"),
            (BadgeKind::Info, "info"),
        ] {
            let html = render(kind, false);
            let (tag, text) = parts(&html);
            assert_eq!(text, "Paid");
            assert!(tag.contains(r#"role="note""#), "{tag}");
            assert!(tag.contains(r#"aria-label="Paid""#), "{tag}");
            assert!(tag.contains(&format!(r#"data-kind="{name}""#)), "{tag}");
        }
    }

    #[test]
    fn outlined_badge_alone_is_marked_as_outlined() {
        let html = render(BadgeKind::Outlined, false);
        let (tag, text) = parts(&html);
        assert_eq!(text, "Paid");
        assert!(tag.contains(r#"data-outlined="true""#), "{tag}");
        let neutral = render(BadgeKind::Neutral, false);
        assert!(!neutral.contains("data-outlined"), "{neutral}");
    }

    #[test]
    fn hidden_badge_is_not_rendered() {
        let html = render(BadgeKind::Good, true);
        assert!(!html.contains("<span"), "{html}");
        assert!(!html.contains("Paid"), "{html}");
    }
}
