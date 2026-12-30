//! A text field: a label, a one line input and a validation message. Its states are described in
//! `docs/components.md`.

use std::sync::atomic::{AtomicUsize, Ordering};

use leptos::{prelude::*, text_prop::TextProp};

/// A field for one line of text, named by its label.
#[component]
pub fn TextField(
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
    /// The value is on its way: the field is busy and takes no typing.
    #[prop(into, optional)]
    loading: Signal<bool>,
    #[prop(into, optional)] readonly: Signal<bool>,
    #[prop(into, optional)] disabled: Signal<bool>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    // The label and the message point to their field by these.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = format!("text-field-{}", NEXT.fetch_add(1, Ordering::Relaxed));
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
                    <div class="field-box" aria-busy=move || loading.get().then_some("true")>
                        <input
                            type="text"
                            class="field-input"
                            id=id
                            placeholder=move || placeholder.as_ref().map(|text| text.get())
                            value=value.get_untracked()
                            prop:value=move || value.get()
                            readonly=move || readonly.get() || loading.get()
                            disabled=move || disabled.get()
                            aria-invalid=move || message.read().is_some().then_some("true")
                            aria-describedby=move || {
                                message.read().is_some().then(|| description.clone())
                            }
                            on:input=move |event| on_input.run(event_target_value(&event))
                        />
                    </div>
                    {move || {
                        message
                            .get()
                            .map(|text| {
                                view! {
                                    <p class="field-message" id=message_id.clone()>
                                        {text}
                                    </p>
                                }
                            })
                    }}
                </div>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    // In two parts, so that renaming the attribute in this file cannot rename what is expected.
    const INVALID: &str = concat!("aria-", "invalid");

    #[derive(Default)]
    struct State {
        value: &'static str,
        message: Option<&'static str>,
        loading: bool,
        readonly: bool,
        disabled: bool,
        hidden: bool,
    }

    /// The HTML of a field labelled "Name" in the given state.
    fn render(state: State) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! {
                <TextField
                    label="Name"
                    value=state.value.to_string()
                    on_input=|_: String| {}
                    placeholder="Nothing yet"
                    message=state.message.map(String::from)
                    loading=state.loading
                    readonly=state.readonly
                    disabled=state.disabled
                    hidden=state.hidden
                />
            }
            .to_html()
            .replace("<!>", "")
        })
    }

    /// The opening tag of the one element `name` in `html`.
    fn tag<'a>(html: &'a str, name: &str) -> &'a str {
        let open = format!("<{name} ");
        assert_eq!(html.matches(&open).count(), 1, "{html}");
        let element = &html[html.find(&open).expect("the element")..];
        element.split_once('>').expect("the tag ends").0
    }

    /// The value of the attribute `name` of an opening tag.
    fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
        let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
        rest.split_once('"').map(|(value, _)| value)
    }

    fn has(tag: &str, name: &str) -> bool {
        tag.split_whitespace()
            .any(|part| part.trim_end_matches('/').split('=').next() == Some(name))
    }

    #[test]
    fn text_field_value_is_shown_under_the_callers_label() {
        let html = render(State {
            value: "Acme",
            ..State::default()
        });
        let input = tag(&html, "input");
        assert_eq!(attribute(input, "type"), Some("text"));
        assert_eq!(attribute(input, "value"), Some("Acme"));
        assert_eq!(
            attribute(tag(&html, "label"), "for"),
            attribute(input, "id")
        );
        assert!(html.contains(">Name</label>"), "{html}");
        for name in [
            INVALID,
            "aria-describedby",
            "aria-busy",
            "readonly",
            "disabled",
        ] {
            assert!(!has(input, name), "{name} in {input}");
        }
        assert!(!html.contains("aria-busy"), "{html}");
        assert!(!html.contains("<p"), "{html}");
    }

    #[test]
    fn text_field_empty_shows_the_callers_placeholder() {
        let html = render(State::default());
        let input = tag(&html, "input");
        assert_eq!(attribute(input, "value"), Some(""));
        assert_eq!(attribute(input, "placeholder"), Some("Nothing yet"));
    }

    #[test]
    fn text_field_loading_says_it_is_busy_and_takes_no_typing() {
        let html = render(State {
            loading: true,
            ..State::default()
        });
        assert!(html.contains(r#"aria-busy="true""#), "{html}");
        assert!(has(tag(&html, "input"), "readonly"), "{html}");
        assert!(!has(tag(&html, "input"), "disabled"), "{html}");
    }

    #[test]
    fn text_field_invalid_is_marked_and_described_by_the_message() {
        let html = render(State {
            message: Some("Too short"),
            ..State::default()
        });
        let input = tag(&html, "input");
        assert_eq!(attribute(input, INVALID), Some("true"), "{input}");
        let message = tag(&html, "p");
        assert_eq!(
            attribute(input, "aria-describedby"),
            attribute(message, "id")
        );
        assert!(attribute(message, "id").is_some(), "{message}");
        assert!(html.contains(">Too short</p>"), "{html}");
    }

    #[test]
    fn text_field_read_only_cannot_be_changed_but_is_not_disabled() {
        let html = render(State {
            value: "Fixed",
            readonly: true,
            ..State::default()
        });
        let input = tag(&html, "input");
        assert!(has(input, "readonly"), "{input}");
        assert!(!has(input, "disabled"), "{input}");
        assert_eq!(attribute(input, "value"), Some("Fixed"));
    }

    #[test]
    fn text_field_disabled_is_disabled() {
        let html = render(State {
            disabled: true,
            ..State::default()
        });
        assert!(has(tag(&html, "input"), "disabled"), "{html}");
    }

    #[test]
    fn text_field_hidden_is_not_rendered() {
        let html = render(State {
            value: "Acme",
            message: Some("Too short"),
            hidden: true,
            ..State::default()
        });
        for absent in ["<input", "<label", "Name", "Acme", "Too short"] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
