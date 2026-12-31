//! A file field: a label, a box with a button and the name of the file, and a validation
//! message. Its states are described in `docs/components.md`.

use leptos::{
    ev::{DragEvent, MouseEvent},
    html,
    prelude::*,
    text_prop::TextProp,
};
use web_sys::File;

use super::{described_by, field_id, field_message, readonly_note};

/// A field for one file of the person's device, named by its label.
#[component]
pub fn FileField(
    /// The visible label, which the accessible name starts with.
    #[prop(into)]
    label: TextProp,
    /// The text on the button that opens the browser's file chooser.
    #[prop(into)]
    button_text: TextProp,
    /// Shown in place of a file name while there is no file.
    #[prop(into)]
    empty_text: TextProp,
    /// The name of the file the caller holds, or none.
    #[prop(into)]
    value: Signal<Option<String>>,
    /// Runs once for each file the person chooses or drops, with the file itself.
    #[prop(into)]
    on_pick: Callback<File>,
    /// What is wrong with the file: the field is then marked invalid and described by this text.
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
    let label_id = format!("{id}-label");
    let name_id = format!("{id}-name");

    // A native file field has no read only: what would choose a file is stopped.
    let refuse_drop = move |event: DragEvent| {
        if readonly.get_untracked() {
            event.prevent_default();
        }
    };

    move || {
        let label = label.clone();
        let button_text = button_text.clone();
        let empty_text = empty_text.clone();
        let id = id.clone();
        let label_id = label_id.clone();
        let name_id = name_id.clone();
        // The label and then what the box shows, so that the file is also heard.
        let named_by = format!("{label_id} {name_id}");
        let message_id = format!("{id}-message");
        let note_id = id.clone();
        let described = id.clone();
        let input = NodeRef::<html::Input>::new();
        (!hidden.get()).then(|| {
            view! {
                <div class="field">
                    <label class="field-label" id=label_id for=id.clone()>
                        {move || label.get()}
                    </label>
                    <div class="field-box">
                        <div class="field-input file-box" data-readonly=move || {
                            readonly.get().then_some("true")
                        }>
                            <span class="file-button" aria-hidden="true">
                                {move || button_text.get()}
                            </span>
                            <span class="file-name" id=name_id>
                                {move || {
                                    value
                                        .get()
                                        .map_or_else(
                                            || empty_text.get().into_any(),
                                            IntoAny::into_any,
                                        )
                                }}
                            </span>
                            // Lies unseen over the whole box: a click or a drop anywhere on it
                            // is one on the native field.
                            <input
                                type="file"
                                class="file-input"
                                // Keeps the browser's own words out of a tooltip.
                                title=""
                                id=id
                                node_ref=input
                                disabled=move || disabled.get()
                                aria-labelledby=named_by
                                aria-invalid=move || message.read().is_some().then_some("true")
                                aria-describedby=move || {
                                    let note = readonly.get() && readonly_text.read().is_some();
                                    described_by(&described, message.read().is_some(), note)
                                }
                                on:click=move |event: MouseEvent| {
                                    if readonly.get_untracked() {
                                        event.prevent_default();
                                    }
                                }
                                on:dragover=refuse_drop
                                on:drop=refuse_drop
                                on:change=move |_| {
                                    let Some(input) = input.get_untracked() else {
                                        return;
                                    };
                                    let file = input.files().and_then(|files| files.get(0));
                                    // The caller keeps the file. Empty again, the native
                                    // field also tells of the same file chosen once more.
                                    input.set_value("");
                                    if let Some(file) = file.filter(|_| !readonly.get_untracked()) {
                                        on_pick.run(file);
                                    }
                                }
                            />
                        </div>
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
        value: Option<&'static str>,
        message: Option<&'static str>,
        readonly: bool,
        readonly_text: bool,
        disabled: bool,
        hidden: bool,
    }

    /// The HTML of a file field labelled "Proof" in the given state.
    fn render(state: State) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! {
                <FileField
                    label="Proof"
                    button_text="Browse"
                    empty_text="Nothing yet"
                    value=state.value.map(String::from)
                    on_pick=|_: File| {}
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

    /// The opening tag of the box around the native field.
    fn file_box(html: &str) -> &str {
        let class = html
            .find(r#"class="field-input file-box""#)
            .expect("the box");
        let element = &html[html[..class].rfind('<').expect("its tag")..];
        element.split_once('>').expect("the tag ends").0
    }

    #[test]
    fn file_field_is_named_by_the_label_and_what_it_shows() {
        let html = render(State::default());
        let input = tag(&html, "input");
        assert_eq!(attribute(input, "type"), Some("file"));
        assert_labelled(&html, input, "Proof");
        let names: Vec<&str> = attribute(input, "aria-labelledby")
            .expect("a name")
            .split(' ')
            .collect();
        assert_eq!(attribute(tag(&html, "label"), "id"), Some(names[0]));
        let (_, named) = html
            .split_once(&format!(r#" id="{}""#, names[1]))
            .expect("the second name");
        let (_, content) = named.split_once('>').expect("the tag ends");
        assert!(content.starts_with("Nothing yet</span>"), "{html}");
        assert!(html.contains(">Browse</span>"), "{html}");
        for name in ["disabled", concat!("aria-", "invalid"), "aria-describedby"] {
            assert!(!has(input, name), "{name} in {input}");
        }
        assert!(!has(file_box(&html), "data-readonly"), "{html}");
        assert!(!html.contains("<p"), "{html}");
    }

    #[test]
    fn file_field_shows_the_name_the_caller_gives() {
        let html = render(State {
            value: Some("proof.pdf"),
            ..State::default()
        });
        assert!(html.contains(">proof.pdf</span>"), "{html}");
        assert!(!html.contains("Nothing yet"), "{html}");
    }

    #[test]
    fn file_field_invalid_is_marked_and_described_by_the_message() {
        let html = render(State {
            message: Some("Too large"),
            ..State::default()
        });
        assert_invalid(&html, tag(&html, "input"), "Too large");
    }

    #[test]
    fn file_field_read_only_is_marked_and_is_not_disabled() {
        let html = render(State {
            value: Some("proof.pdf"),
            readonly: true,
            ..State::default()
        });
        assert_eq!(
            attribute(file_box(&html), "data-readonly"),
            Some("true"),
            "{html}"
        );
        assert!(!has(tag(&html, "input"), "disabled"), "{html}");
        assert!(html.contains(">proof.pdf</span>"), "{html}");
    }

    #[test]
    fn file_field_read_only_is_described_by_the_callers_words() {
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
        let html = fixed(Some("Too large"));
        assert_described(&html, tag(&html, "input"), &["Too large", "Fixed here"]);

        let html = render(State {
            readonly_text: true,
            ..State::default()
        });
        assert!(!html.contains("Fixed here"), "{html}");
        assert!(!has(tag(&html, "input"), "aria-describedby"), "{html}");
    }

    #[test]
    fn file_field_disabled_is_disabled() {
        let html = render(State {
            disabled: true,
            ..State::default()
        });
        assert!(has(tag(&html, "input"), "disabled"), "{html}");
    }

    #[test]
    fn file_field_hidden_is_not_rendered() {
        let html = render(State {
            value: Some("proof.pdf"),
            message: Some("Too large"),
            hidden: true,
            ..State::default()
        });
        for absent in [
            "<input",
            "<label",
            "Proof",
            "Browse",
            "proof.pdf",
            "Too large",
        ] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
