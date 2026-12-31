//! A date field: a label, a date and a validation message. Its states are described in
//! `docs/components.md`.

use leptos::{html, prelude::*, text_prop::TextProp};

use super::{described_by, field_id, field_message, readonly_note};

/// A field for one date, named by its label.
#[component]
pub fn DateField(
    /// The visible label, which is also the accessible name.
    #[prop(into)]
    label: TextProp,
    /// The date as `2026-03-14`, or empty without one.
    #[prop(into)]
    value: Signal<String>,
    /// Runs after each change the person makes, with the date, or empty while it is not whole.
    #[prop(into)]
    on_input: Callback<String>,
    /// What is wrong with the value: the field is then marked invalid and described by this text.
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
    let input = NodeRef::<html::Input>::new();

    // Writing the date that the field already holds would clear a date that is half typed.
    // The tests render to HTML without a browser: there is nothing to write to there.
    if cfg!(target_arch = "wasm32") {
        Effect::new(move |_| {
            let value = value.get();
            if let Some(input) = input.get() {
                if input.value() != value {
                    input.set_value(&value);
                }
            }
        });
    }

    move || {
        let label = label.clone();
        let id = id.clone();
        let message_id = format!("{id}-message");
        let note_id = id.clone();
        let described = id.clone();
        (!hidden.get()).then(|| {
            view! {
                <div class="field">
                    <label class="field-label" for=id.clone()>
                        {move || label.get()}
                    </label>
                    <div class="field-box">
                        <input
                            type="date"
                            class="field-input"
                            id=id
                            node_ref=input
                            value=value.get_untracked()
                            readonly=move || readonly.get()
                            disabled=move || disabled.get()
                            aria-invalid=move || message.read().is_some().then_some("true")
                            aria-describedby=move || {
                                let note = readonly.get() && readonly_text.read().is_some();
                                described_by(&described, message.read().is_some(), note)
                            }
                            on:input=move |event| on_input.run(event_target_value(&event))
                        />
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
        value: &'static str,
        message: Option<&'static str>,
        readonly: bool,
        readonly_text: bool,
        disabled: bool,
        hidden: bool,
    }

    /// The HTML of a date field labelled "Due" in the given state.
    fn render(state: State) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! {
                <DateField
                    label="Due"
                    value=state.value.to_string()
                    on_input=|_: String| {}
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
    fn date_field_value_is_shown_under_the_callers_label() {
        let html = render(State {
            value: "2026-03-14",
            ..State::default()
        });
        let input = tag(&html, "input");
        assert_eq!(attribute(input, "type"), Some("date"));
        assert_eq!(attribute(input, "value"), Some("2026-03-14"));
        assert_labelled(&html, input, "Due");
        for name in [
            "readonly",
            "disabled",
            concat!("aria-", "invalid"),
            "aria-describedby",
        ] {
            assert!(!has(input, name), "{name} in {input}");
        }
        assert!(!html.contains("<p"), "{html}");
    }

    #[test]
    fn date_field_empty_has_no_date() {
        let html = render(State::default());
        assert_eq!(attribute(tag(&html, "input"), "value"), Some(""));
    }

    #[test]
    fn date_field_invalid_is_marked_and_described_by_the_message() {
        let html = render(State {
            message: Some("Too late"),
            ..State::default()
        });
        assert_invalid(&html, tag(&html, "input"), "Too late");
    }

    #[test]
    fn date_field_read_only_cannot_be_changed_but_is_not_disabled() {
        let html = render(State {
            value: "2026-03-14",
            readonly: true,
            ..State::default()
        });
        let input = tag(&html, "input");
        assert!(has(input, "readonly"), "{input}");
        assert!(!has(input, "disabled"), "{input}");
    }

    #[test]
    fn date_field_read_only_is_described_by_the_callers_words() {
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
        let html = fixed(Some("Too late"));
        assert_described(&html, tag(&html, "input"), &["Too late", "Fixed here"]);

        let html = render(State {
            readonly_text: true,
            ..State::default()
        });
        assert!(!html.contains("Fixed here"), "{html}");
        assert!(!has(tag(&html, "input"), "aria-describedby"), "{html}");
    }

    #[test]
    fn date_field_disabled_is_disabled() {
        let html = render(State {
            disabled: true,
            ..State::default()
        });
        assert!(has(tag(&html, "input"), "disabled"), "{html}");
    }

    #[test]
    fn date_field_hidden_is_not_rendered() {
        let html = render(State {
            value: "2026-03-14",
            message: Some("Too late"),
            hidden: true,
            ..State::default()
        });
        for absent in ["<input", "<label", "Due", "2026-03-14", "Too late"] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
