//! A toast: a short message above the page, and the stack that holds toasts there. Its states are
//! described in `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

use super::banner::{message, MessageKind};

/// Where toasts stand: above the page, at its lower edge, one over the other.
#[component]
pub fn ToastStack(children: Children) -> impl IntoView {
    view! { <div class="toasts">{children()}</div> }
}

/// A short message with a button to close it, in a [`ToastStack`]. It does not take the focus,
/// and it stays until the person closes it or the caller removes it.
#[component]
pub fn Toast(
    /// The visible message.
    #[prop(into)]
    text: TextProp,
    #[prop(into, optional)] kind: Signal<MessageKind>,
    /// The text of the close button, which is also its accessible name.
    #[prop(into)]
    close_label: TextProp,
    /// Runs when the person closes it. The caller then hides or removes it.
    #[prop(into)]
    on_close: Callback<()>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    // Closing takes no time, so the button is never busy.
    let button = (on_close, false.into());
    message("toast", None, text, kind, close_label, button, hidden)
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    /// The HTML of a toast of the given kind, with the text "Saved", and how often rendering it
    /// ran `on_close`.
    fn render(kind: MessageKind, hidden: bool) -> (String, u32) {
        let owner = Owner::new();
        owner.with(|| {
            let closed = RwSignal::new(0);
            let html = view! {
                <ToastStack>
                    <Toast
                        text="Saved"
                        kind=kind
                        close_label="Dismiss"
                        on_close=move |()| closed.update(|count| *count += 1)
                        hidden=hidden
                    />
                </ToastStack>
            }
            .to_html()
            .replace("<!>", "");
            (html, closed.get_untracked())
        })
    }

    fn shows(html: &str, role: &str, kind: &str) {
        assert!(html.starts_with(r#"<div class="toasts">"#), "{html}");
        assert!(html.contains(&format!(r#"role="{role}""#)), "{html}");
        assert!(html.contains(&format!(r#"data-kind="{kind}""#)), "{html}");
        assert!(html.contains(">Saved</p>"), "{html}");
    }

    #[test]
    fn toast_error_is_an_alert_with_the_callers_text() {
        shows(&render(MessageKind::Error, false).0, "alert", "error");
    }

    #[test]
    fn toast_other_kinds_are_a_status_with_the_callers_text() {
        for (kind, name) in [
            (MessageKind::Success, "success"),
            (MessageKind::Warning, "warning"),
            (MessageKind::Info, "info"),
        ] {
            shows(&render(kind, false).0, "status", name);
        }
    }

    #[test]
    fn toast_close_is_a_button_with_the_callers_name() {
        let (html, _) = render(MessageKind::Info, false);
        assert_eq!(html.matches("<button").count(), 1, "{html}");
        assert!(html.contains(">Dismiss</button>"), "{html}");
    }

    #[test]
    fn toast_focus_is_not_taken_when_it_appears() {
        let (html, _) = render(MessageKind::Error, false);
        for absent in ["autofocus", "tabindex"] {
            assert!(!html.contains(absent), "{html}");
        }
    }

    #[test]
    fn toast_staying_is_up_to_the_person_and_the_caller() {
        let (html, closed) = render(MessageKind::Info, false);
        assert!(html.contains(">Saved</p>"), "{html}");
        assert_eq!(closed, 0);
    }

    #[test]
    fn toast_hidden_is_not_rendered() {
        let (html, _) = render(MessageKind::Error, true);
        for absent in ["<button", "Saved", "Dismiss", "role="] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
