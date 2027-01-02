//! A banner: a message that stays in the page until its caller hides it. Also the notice, which
//! has no button. Their states are described in `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

use super::button::{Button, ButtonKind};
use crate::icons::Icon;

/// What a message is about, shown by its colours. An error interrupts assistive software.
#[derive(Clone, Copy, Default)]
pub enum MessageKind {
    Error,
    // No screen shows these two yet.
    #[cfg(any(feature = "gallery", test))]
    Success,
    #[cfg(any(feature = "gallery", test))]
    Warning,
    #[default]
    Info,
}

impl MessageKind {
    /// Its name in the markup, which the styles follow.
    fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            #[cfg(any(feature = "gallery", test))]
            Self::Success => "success",
            #[cfg(any(feature = "gallery", test))]
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }

    fn role(self) -> &'static str {
        match self {
            Self::Error => "alert",
            _ => "status",
        }
    }
}

/// A message in the page, with one button: to close it, or for what the caller offers to do.
#[component]
pub fn Banner(
    /// The visible message.
    #[prop(into)]
    text: TextProp,
    #[prop(into, optional)] kind: Signal<MessageKind>,
    /// The text of the button, which is also its accessible name.
    #[prop(into)]
    close_label: TextProp,
    /// Runs when the person presses the button. To close the banner, the caller hides it.
    #[prop(into)]
    on_close: Callback<()>,
    /// What the button asked for is running: the button is busy and does not activate.
    #[prop(into, optional)]
    loading: Signal<bool>,
    /// A picture before the text, in the colour of the kind, hidden from assistive software.
    #[prop(optional)]
    icon: Option<Icon>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    let button = (on_close, loading);
    message("banner", icon, text, kind, close_label, button, hidden)
}

/// A short message about what just happened, which stays for as long as the page does. It has no
/// button.
#[component]
pub fn Notice(
    /// The visible message.
    #[prop(into)]
    text: TextProp,
    /// Marked as information, with a picture before the text, hidden from assistive software.
    #[prop(optional)]
    info: bool,
) -> impl IntoView {
    view! {
        <p class="notice" data-info=info.then_some("true") role="status">
            {info.then(|| Icon::Info.draw("banner-icon"))}
            {move || text.get()}
        </p>
    }
}

/// What a banner and a toast have in common: their role, the text and the close button.
pub(super) fn message(
    class: &'static str,
    icon: Option<Icon>,
    text: TextProp,
    kind: Signal<MessageKind>,
    close_label: TextProp,
    // What the button does, and whether that is running.
    (on_close, loading): (Callback<()>, Signal<bool>),
    hidden: Signal<bool>,
) -> impl IntoView {
    move || {
        let text = text.clone();
        let close_label = close_label.clone();
        (!hidden.get()).then(|| {
            view! {
                <div
                    class=class
                    data-kind=move || kind.get().name()
                    role=move || kind.get().role()
                >
                    <p>
                        {icon.map(|icon| icon.draw("banner-icon"))}
                        {move || text.get()}
                    </p>
                    <Button
                        label=close_label
                        on_press=on_close
                        loading=loading
                        kind=ButtonKind::Outlined
                        small=true
                    />
                </div>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    /// The HTML of a banner of the given kind, with the text "Saved".
    fn render(kind: MessageKind, hidden: bool) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! {
                <Banner
                    text="Saved"
                    kind=kind
                    close_label="Dismiss"
                    on_close=|()| {}
                    hidden=hidden
                />
            }
            .to_html()
            .replace("<!>", "")
        })
    }

    fn shows(html: &str, role: &str, kind: &str) {
        assert!(html.contains(&format!(r#"role="{role}""#)), "{html}");
        assert!(html.contains(&format!(r#"data-kind="{kind}""#)), "{html}");
        assert!(html.contains(">Saved</p>"), "{html}");
    }

    #[test]
    fn banner_error_is_an_alert_with_the_callers_text() {
        shows(&render(MessageKind::Error, false), "alert", "error");
    }

    #[test]
    fn banner_other_kinds_are_a_status_with_the_callers_text() {
        for (kind, name) in [
            (MessageKind::Success, "success"),
            (MessageKind::Warning, "warning"),
            (MessageKind::Info, "info"),
        ] {
            shows(&render(kind, false), "status", name);
        }
    }

    #[test]
    fn banner_close_is_a_button_with_the_callers_name() {
        let html = render(MessageKind::Info, false);
        assert_eq!(html.matches("<button").count(), 1, "{html}");
        assert!(html.contains(r#"type="button""#), "{html}");
        assert!(html.contains(">Dismiss</button>"), "{html}");
    }

    #[test]
    fn banner_shows_the_callers_icon_hidden_from_assistive_software() {
        let owner = Owner::new();
        let html = owner.with(|| {
            view! { <Banner text="Saved" close_label="Dismiss" on_close=|()| {} icon=Icon::Info/> }
                .to_html()
        });
        assert_eq!(html.matches("<svg").count(), 1, "{html}");
        assert!(html.contains(r#"aria-hidden="true""#), "{html}");
        assert!(html.find("<svg") < html.find("Saved"), "{html}");
        assert!(!render(MessageKind::Error, false).contains("<svg"));
    }

    #[test]
    fn banner_loading_says_on_its_button_that_it_is_busy() {
        let owner = Owner::new();
        let html = owner.with(|| {
            view! { <Banner text="Saved" close_label="Retry" on_close=|()| {} loading=true/> }
                .to_html()
        });
        assert!(html.contains(r#"aria-busy="true""#), "{html}");
        assert!(!render(MessageKind::Info, false).contains("aria-busy"));
    }

    #[test]
    fn banner_hidden_is_not_rendered() {
        let html = render(MessageKind::Error, true);
        for absent in ["<div", "<button", "Saved", "Dismiss", "role="] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
