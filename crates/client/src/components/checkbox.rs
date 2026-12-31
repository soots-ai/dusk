//! A checkbox: a box that is on or off, its label and a validation message. Its states are
//! described in `docs/components.md`.

use leptos::{ev::MouseEvent, html, prelude::*, text_prop::TextProp};

use super::{described_by, field_id, field_message, readonly_note};
use crate::icons::Icon;

/// A box that the person ticks or clears, named by its label.
#[component]
pub fn Checkbox(
    /// The visible label, which is also the accessible name.
    #[prop(into)]
    label: TextProp,
    /// Whether the box is ticked. The caller keeps it.
    #[prop(into)]
    value: Signal<bool>,
    /// Runs once for each change the person makes, with the new value.
    #[prop(into)]
    on_change: Callback<bool>,
    /// What is wrong with the value: the box is then marked invalid and described by this text.
    #[prop(into, optional)]
    message: Signal<Option<String>>,
    #[prop(into, optional)] readonly: Signal<bool>,
    /// The words for read only, which describe the control to assistive software while it is.
    #[prop(into, optional)]
    readonly_text: Signal<Option<String>>,
    #[prop(into, optional)] disabled: Signal<bool>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    let id = field_id();

    move || {
        let label = label.clone();
        let id = id.clone();
        let message_id = format!("{id}-message");
        let note_id = id.clone();
        let described = id.clone();
        let input = NodeRef::<html::Input>::new();
        (!hidden.get()).then(|| {
            view! {
                <div class="field">
                    <div class="checkbox-row">
                        <span class="checkbox-box">
                            <input
                                type="checkbox"
                                class="checkbox-input"
                                id=id.clone()
                                node_ref=input
                                checked=value.get_untracked()
                                prop:checked=move || value.get()
                                disabled=move || disabled.get()
                                aria-readonly=move || readonly.get().then_some("true")
                                aria-invalid=move || message.read().is_some().then_some("true")
                                aria-describedby=move || {
                                    let note = readonly.get() && readonly_text.read().is_some();
                                    described_by(&described, message.read().is_some(), note)
                                }
                                // A native checkbox has no read only: the click, which a
                                // press of Space also makes, is taken back.
                                on:click=move |event: MouseEvent| {
                                    if readonly.get_untracked() {
                                        event.prevent_default();
                                    }
                                }
                                on:change=move |event| {
                                    on_change.run(event_target_checked(&event));
                                    // The box shows what the caller holds, also when the
                                    // caller did not take the change.
                                    if let Some(input) = input.get_untracked() {
                                        input.set_checked(value.get_untracked());
                                    }
                                }
                            />
                            {Icon::Check.draw("checkbox-tick")}
                        </span>
                        <label class="checkbox-label" for=id>
                            {move || label.get()}
                        </label>
                    </div>
                    {field_message(message, message_id)}
                    {readonly_note(readonly, readonly_text, &note_id)}
                </div>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::markup::{
        assert_described, assert_invalid, assert_labelled, attribute, has, tag,
    };
    use leptos::tachys::view::RenderHtml;

    #[derive(Default)]
    struct State {
        value: bool,
        message: Option<&'static str>,
        readonly: bool,
        readonly_text: bool,
        disabled: bool,
        hidden: bool,
    }

    /// The HTML of a checkbox labelled "Agreed" in the given state.
    fn render(state: State) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! {
                <Checkbox
                    label="Agreed"
                    value=state.value
                    on_change=|_: bool| {}
                    message=state.message.map(String::from)
                    readonly=state.readonly
                    readonly_text=state.readonly_text.then(|| "Fixed here".to_string())
                    disabled=state.disabled
                    hidden=state.hidden
                />
            }
            .to_html()
            .replace("<!>", "")
        })
    }

    #[test]
    fn checkbox_is_off_or_on_under_the_callers_label() {
        let html = render(State::default());
        let input = tag(&html, "input");
        assert_eq!(attribute(input, "type"), Some("checkbox"));
        assert_labelled(&html, input, "Agreed");
        for name in [
            "checked",
            "disabled",
            "aria-readonly",
            concat!("aria-", "invalid"),
            "aria-describedby",
        ] {
            assert!(!has(input, name), "{name} in {input}");
        }
        assert!(!html.contains("<p "), "{html}");

        let html = render(State {
            value: true,
            ..State::default()
        });
        assert!(has(tag(&html, "input"), "checked"), "{html}");
    }

    #[test]
    fn checkbox_invalid_is_marked_and_described_by_the_message() {
        let html = render(State {
            message: Some("Tick it"),
            ..State::default()
        });
        assert_invalid(&html, tag(&html, "input"), "Tick it");
    }

    #[test]
    fn checkbox_read_only_says_so_and_is_not_disabled() {
        let html = render(State {
            value: true,
            readonly: true,
            ..State::default()
        });
        let input = tag(&html, "input");
        assert_eq!(attribute(input, "aria-readonly"), Some("true"), "{input}");
        assert!(!has(input, "disabled"), "{input}");
        assert!(has(input, "checked"), "{input}");
    }

    #[test]
    fn checkbox_read_only_is_described_by_the_callers_words() {
        let fixed = |message| {
            render(State {
                message,
                readonly: true,
                readonly_text: true,
                ..State::default()
            })
        };
        let html = fixed(None);
        assert_described(&html, tag(&html, "input"), &["Fixed here"]);
        let html = fixed(Some("Tick it"));
        assert_described(&html, tag(&html, "input"), &["Tick it", "Fixed here"]);

        let html = render(State {
            readonly_text: true,
            ..State::default()
        });
        assert!(!html.contains("Fixed here"), "{html}");
        assert!(!has(tag(&html, "input"), "aria-describedby"), "{html}");
    }

    #[test]
    fn checkbox_disabled_is_disabled() {
        let html = render(State {
            disabled: true,
            ..State::default()
        });
        assert!(has(tag(&html, "input"), "disabled"), "{html}");
    }

    #[test]
    fn checkbox_hidden_is_not_rendered() {
        let html = render(State {
            message: Some("Tick it"),
            hidden: true,
            ..State::default()
        });
        for absent in ["<input", "<label", "Agreed", "Tick it"] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
