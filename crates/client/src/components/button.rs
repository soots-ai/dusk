//! A button. Its states are described in `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

use crate::icons::Icon;

/// A button that runs `on_press` when it is clicked, or pressed with Enter or Space.
#[component]
pub fn Button(
    /// The visible text, which is also the accessible name.
    #[prop(into)]
    label: TextProp,
    #[prop(into)] on_press: Callback<()>,
    /// Busy: it keeps the focus, says so to assistive software and does not activate.
    #[prop(into, optional)]
    loading: Signal<bool>,
    #[prop(into, optional)] disabled: Signal<bool>,
    /// Submits the form it stands in, which then does what was asked.
    #[prop(optional)]
    submit: bool,
    /// A picture before the text, hidden from assistive software.
    #[prop(optional)]
    icon: Option<Icon>,
    /// Only the picture is shown. The label is then the accessible name.
    #[prop(optional)]
    icon_only: bool,
    /// The small button without a background, for what stands beside the content.
    #[prop(optional)]
    quiet: bool,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    move || {
        let label = label.clone();
        let name = label.clone();
        (!hidden.get()).then(|| {
            view! {
                <button
                    type=if submit { "submit" } else { "button" }
                    class="button"
                    data-quiet=quiet.then_some("true")
                    aria-label=icon_only.then_some(move || name.get())
                    disabled=move || disabled.get()
                    aria-disabled=move || loading.get().then_some("true")
                    aria-busy=move || loading.get().then_some("true")
                    on:click=move |_| press(loading, disabled, on_press)
                >
                    {icon.map(|icon| icon.draw("button-icon"))}
                    {(!icon_only).then_some(move || label.get())}
                </button>
            }
        })
    }
}

/// What a click does.
fn press(loading: Signal<bool>, disabled: Signal<bool>, on_press: Callback<()>) {
    if !loading.get_untracked() && !disabled.get_untracked() {
        on_press.run(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    /// The HTML of a button in the given state, labelled "Save".
    fn render(loading: bool, disabled: bool, hidden: bool) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! {
                <Button
                    label="Save"
                    on_press=|()| {}
                    loading=loading
                    disabled=disabled
                    hidden=hidden
                />
            }
            .to_html()
        })
    }

    /// How often `on_press` runs for one click in the given state.
    fn activations(loading: bool, disabled: bool) -> u32 {
        let owner = Owner::new();
        owner.with(|| {
            let count = RwSignal::new(0);
            let on_press = Callback::new(move |()| count.update(|count| *count += 1));
            press(loading.into(), disabled.into(), on_press);
            count.get_untracked()
        })
    }

    /// The opening tag of the one button in `html`, and the text inside it.
    fn parts(html: &str) -> (&str, String) {
        assert_eq!(html.matches("<button").count(), 1, "{html}");
        let button = &html[html.find("<button").expect("a button")..];
        let (tag, rest) = button.split_once('>').expect("the tag ends");
        let (text, _) = rest.split_once("</button>").expect("the button ends");
        (tag, text.replace("<!>", ""))
    }

    #[test]
    fn normal_button_shows_the_callers_text_and_can_be_pressed() {
        let html = render(false, false, false);
        let (tag, text) = parts(&html);
        assert_eq!(text, "Save");
        assert!(tag.contains(r#"type="button""#), "{tag}");
        assert!(!tag.contains("disabled"), "{tag}");
        assert!(!tag.contains("aria-busy"), "{tag}");
        assert_eq!(activations(false, false), 1);
    }

    #[test]
    fn loading_button_says_it_is_busy_and_does_not_activate() {
        let html = render(true, false, false);
        let (tag, text) = parts(&html);
        assert_eq!(text, "Save");
        assert!(tag.contains(r#"aria-busy="true""#), "{tag}");
        assert!(tag.contains(r#"aria-disabled="true""#), "{tag}");
        assert_eq!(activations(true, false), 0);
    }

    #[test]
    fn disabled_button_is_disabled_and_does_not_activate() {
        let html = render(false, true, false);
        let (tag, text) = parts(&html);
        assert_eq!(text, "Save");
        assert!(tag.split_whitespace().any(|a| a == "disabled"), "{tag}");
        assert!(!tag.contains("aria-busy"), "{tag}");
        assert_eq!(activations(false, true), 0);
    }

    #[test]
    fn hidden_button_is_not_rendered() {
        let html = render(false, false, true);
        assert!(!html.contains("<button"), "{html}");
        assert!(!html.contains("Save"), "{html}");
    }
}
