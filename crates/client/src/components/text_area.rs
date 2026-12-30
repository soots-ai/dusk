//! A text area: a label, an input of more than one line and a validation message. Its states are
//! described in `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

use super::{field_id, field_message};

/// A field for text of more than one line, named by its label.
#[component]
pub fn TextArea(
    /// The visible label, which is also the accessible name.
    #[prop(into)]
    label: TextProp,
    /// The text in the field.
    #[prop(into)]
    value: Signal<String>,
    /// Runs with the whole text after each change the person makes.
    #[prop(into)]
    on_input: Callback<String>,
    /// Shown while the field is empty.
    #[prop(into, optional)]
    placeholder: Option<TextProp>,
    /// What is wrong with the value: the field is then marked invalid and described by this text.
    #[prop(into, optional)]
    message: Signal<Option<String>>,
    #[prop(into, optional)] readonly: Signal<bool>,
    #[prop(into, optional)] disabled: Signal<bool>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    let id = field_id();
    let message_id = format!("{id}-message");

    move || {
        let label = label.clone();
        let placeholder = placeholder.clone();
        let id = id.clone();
        let message_id = message_id.clone();
        let description = message_id.clone();
        (!hidden.get()).then(|| {
            view! {
                <div class="field">
                    <label class="field-label" for=id.clone()>
                        {move || label.get()}
                    </label>
                    <div class="field-box">
                        <textarea
                            class="field-input"
                            id=id
                            placeholder=move || placeholder.as_ref().map(|text| text.get())
                            prop:value=move || value.get()
                            readonly=move || readonly.get()
                            disabled=move || disabled.get()
                            aria-invalid=move || message.read().is_some().then_some("true")
                            aria-describedby=move || {
                                message.read().is_some().then(|| description.clone())
                            }
                            on:input=move |event| on_input.run(event_target_value(&event))
                        >
                            {value.get_untracked()}
                        </textarea>
                    </div>
                    {field_message(message, message_id)}
                </div>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::markup::{assert_invalid, assert_labelled, has, tag};
    use leptos::tachys::view::RenderHtml;

    #[derive(Default)]
    struct State {
        value: &'static str,
        message: Option<&'static str>,
        readonly: bool,
        disabled: bool,
        hidden: bool,
    }

    /// The HTML of a text area labelled "Story" in the given state.
    fn render(state: State) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! {
                <TextArea
                    label="Story"
                    value=state.value.to_string()
                    on_input=|_: String| {}
                    placeholder="Nothing yet"
                    message=state.message.map(String::from)
                    readonly=state.readonly
                    disabled=state.disabled
                    hidden=state.hidden
                />
            }
            .to_html()
            .replace("<!>", "")
        })
    }

    #[test]
    fn text_area_value_is_shown_under_the_callers_label() {
        let html = render(State {
            value: "Once",
            ..State::default()
        });
        let area = tag(&html, "textarea");
        assert_labelled(&html, area, "Story");
        assert!(html.contains(">Once</textarea>"), "{html}");
        for name in [
            "readonly",
            "disabled",
            concat!("aria-", "invalid"),
            "aria-describedby",
        ] {
            assert!(!has(area, name), "{name} in {area}");
        }
        assert!(!html.contains("<p"), "{html}");
    }

    #[test]
    fn text_area_empty_shows_the_callers_placeholder() {
        let html = render(State::default());
        let area = tag(&html, "textarea");
        assert!(area.contains(r#"placeholder="Nothing yet""#), "{area}");
    }

    #[test]
    fn text_area_invalid_is_marked_and_described_by_the_message() {
        let html = render(State {
            message: Some("Too short"),
            ..State::default()
        });
        assert_invalid(&html, tag(&html, "textarea"), "Too short");
    }

    #[test]
    fn text_area_read_only_cannot_be_changed_but_is_not_disabled() {
        let html = render(State {
            readonly: true,
            ..State::default()
        });
        let area = tag(&html, "textarea");
        assert!(has(area, "readonly"), "{area}");
        assert!(!has(area, "disabled"), "{area}");
    }

    #[test]
    fn text_area_disabled_is_disabled() {
        let html = render(State {
            disabled: true,
            ..State::default()
        });
        assert!(has(tag(&html, "textarea"), "disabled"), "{html}");
    }

    #[test]
    fn text_area_hidden_is_not_rendered() {
        let html = render(State {
            value: "Once",
            message: Some("Too short"),
            hidden: true,
            ..State::default()
        });
        for absent in ["<textarea", "<label", "Story", "Once", "Too short"] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
