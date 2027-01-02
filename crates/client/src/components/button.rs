//! A button. Its states are described in `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

use crate::{
    capability::{self, Capability},
    icons::Icon,
};

/// How a button looks. It says nothing about what it does.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum ButtonKind {
    /// The main action of what it stands in.
    #[default]
    Filled,
    /// An action beside the main one, or on its own.
    Outlined,
    /// What stands beside the content, such as cancel or close.
    Quiet,
}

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
    /// A picture before the text, hidden from assistive software. It can change while the
    /// button stays.
    #[prop(into, optional)]
    icon: MaybeProp<Icon>,
    /// Only the picture is shown. The label is then the accessible name.
    #[prop(optional)]
    icon_only: bool,
    /// Filled when the caller gives none. It can change while the button stays.
    #[prop(into, optional)]
    kind: Signal<ButtonKind>,
    /// The lower button, for tight places.
    #[prop(optional)]
    small: bool,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
    /// What the action takes. Not rendered at all for a person without it.
    #[prop(into, optional_no_strip)]
    capability: Option<Capability>,
) -> impl IntoView {
    let permitted = capability::permitted(capability);
    move || {
        let label = label.clone();
        let name = label.clone();
        (!hidden.get() && permitted.get()).then(|| {
            view! {
                <button
                    type=if submit { "submit" } else { "button" }
                    class="button"
                    data-outlined=move || (kind.get() == ButtonKind::Outlined).then_some("true")
                    data-quiet=move || (kind.get() == ButtonKind::Quiet).then_some("true")
                    data-small=small.then_some("true")
                    aria-label=icon_only.then_some(move || name.get())
                    disabled=move || disabled.get()
                    aria-disabled=move || loading.get().then_some("true")
                    aria-busy=move || loading.get().then_some("true")
                    on:click=move |_| press(loading, disabled, on_press)
                >
                    {move || icon.get().map(|icon| icon.draw("button-icon"))}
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
    use crate::capability::Capabilities;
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

    /// The HTML of a button that takes a capability, once the server has said `held`, if it has.
    fn render_for(held: Option<&[&str]>) -> String {
        let owner = Owner::new();
        owner.with(|| {
            let person = Capabilities::new();
            let held: Option<Vec<String>> =
                held.map(|held| held.iter().copied().map(String::from).collect());
            person.answered(held.as_deref());
            provide_context(person);
            view! { <Button label="Save" on_press=|()| {} capability=Capability::InvitePerson/> }
                .to_html()
        })
    }

    #[test]
    fn button_with_a_capability_the_person_has_is_rendered() {
        let html = render_for(Some(&["view", "invite_person"]));
        let (_, text) = parts(&html);
        assert_eq!(text, "Save");
    }

    #[test]
    fn button_with_a_capability_the_person_lacks_is_not_rendered() {
        let html = render_for(Some(&["view"]));
        assert!(!html.contains("<button"), "{html}");
        assert!(!html.contains("Save"), "{html}");
    }

    #[test]
    fn button_with_a_capability_is_not_rendered_before_the_server_answers() {
        let html = render_for(None);
        assert!(!html.contains("<button"), "{html}");
        assert!(!html.contains("Save"), "{html}");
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

    /// The opening tag of a button of the given kind and size.
    fn tag_of(kind: Option<ButtonKind>, small: bool) -> String {
        let owner = Owner::new();
        let html = owner.with(|| match kind {
            Some(kind) => {
                view! { <Button label="Save" on_press=|()| {} kind=kind small=small/> }.to_html()
            }
            None => view! { <Button label="Save" on_press=|()| {} small=small/> }.to_html(),
        });
        parts(&html).0.to_string()
    }

    /// Whether the opening tag has the attribute `name`.
    fn marked(tag: &str, name: &str) -> bool {
        tag.contains(&format!(r#" {name}="true""#))
    }

    #[test]
    fn button_says_its_kind_and_is_filled_without_a_choice() {
        // Filled is what has neither mark.
        for (kind, outlined, quiet) in [
            (None, false, false),
            (Some(ButtonKind::Filled), false, false),
            (Some(ButtonKind::Outlined), true, false),
            (Some(ButtonKind::Quiet), false, true),
        ] {
            for small in [false, true] {
                let tag = tag_of(kind, small);
                assert_eq!(marked(&tag, "data-outlined"), outlined, "{tag}");
                assert_eq!(marked(&tag, "data-quiet"), quiet, "{tag}");
            }
        }
    }

    #[test]
    fn button_draws_the_icon_that_the_caller_holds_before_its_text() {
        let owner = Owner::new();
        owner.with(|| {
            let icon = RwSignal::new(None);
            let render = || {
                let icon = Signal::derive(move || icon.get());
                view! { <Button label="Save" icon=icon on_press=|()| {}/> }.to_html()
            };
            assert!(!render().contains("<svg"));
            icon.set(Some(Icon::LogOut));
            let (_, inside) = render()
                .split_once("<svg")
                .map(|(before, after)| (before.to_string(), after.to_string()))
                .expect("an icon");
            assert!(inside.contains("Save"), "{inside}");
        });
    }

    #[test]
    fn button_says_that_it_is_small_only_when_it_is() {
        for kind in [ButtonKind::Filled, ButtonKind::Outlined, ButtonKind::Quiet] {
            let small = tag_of(Some(kind), true);
            assert!(marked(&small, "data-small"), "{small}");
            let regular = tag_of(Some(kind), false);
            assert!(!regular.contains("data-small"), "{regular}");
        }
    }
}
