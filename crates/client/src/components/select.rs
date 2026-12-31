//! A select: a label, a choice of one of a few options and a validation message. Its states are
//! described in `docs/components.md`.

use leptos::{
    ev::{KeyboardEvent, MouseEvent},
    html,
    prelude::*,
    text_prop::TextProp,
};

use super::{described_by, field_id, field_message, readonly_note};

/// A field that picks one of the caller's options from a list, named by its label.
#[component]
pub fn Select(
    /// The visible label, which is also the accessible name.
    #[prop(into)]
    label: TextProp,
    /// The options, each a text of its own.
    #[prop(into)]
    options: Signal<Vec<String>>,
    /// The chosen option. The caller keeps it.
    #[prop(into)]
    value: Signal<Option<String>>,
    /// Runs once for each change the person makes, with the chosen option.
    #[prop(into)]
    on_change: Callback<String>,
    /// What is wrong with the choice: the field is then marked invalid and described by this text.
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
        let select = NodeRef::<html::Select>::new();
        (!hidden.get()).then(|| {
            view! {
                <div class="field">
                    <label class="field-label" for=id.clone()>
                        {move || label.get()}
                    </label>
                    <div class="field-box">
                        <select
                            class="field-input"
                            id=id
                            node_ref=select
                            disabled=move || disabled.get()
                            aria-readonly=move || readonly.get().then_some("true")
                            aria-invalid=move || message.read().is_some().then_some("true")
                            aria-describedby=move || {
                                let note = readonly.get() && readonly_text.read().is_some();
                                described_by(&described, message.read().is_some(), note)
                            }
                            // A native select has no read only: what would open its list or
                            // change its choice is stopped.
                            on:keydown=move |event: KeyboardEvent| {
                                let shortcut = event.ctrl_key() || event.meta_key();
                                if readonly.get_untracked() && changes(&event.key(), shortcut) {
                                    event.prevent_default();
                                }
                            }
                            on:mousedown=move |event: MouseEvent| {
                                if readonly.get_untracked() {
                                    event.prevent_default();
                                    if let Some(select) = select.get_untracked() {
                                        // Fails only for an element that is not in the page.
                                        let _ = select.focus();
                                    }
                                }
                            }
                            on:change=move |event| {
                                if !readonly.get_untracked() {
                                    on_change.run(event_target_value(&event));
                                }
                                // The field shows what the caller holds, also when the
                                // caller did not take the change.
                                if let Some(select) = select.get_untracked() {
                                    select.set_value(&value.get_untracked().unwrap_or_default());
                                }
                            }
                        >
                            {move || option_views(options.get(), value.get())}
                        </select>
                    </div>
                    {field_message(message, message_id)}
                    {readonly_note(readonly, readonly_text, &note_id)}
                </div>
            }
        })
    }
}

/// The options, with the chosen one selected. Without a choice among them the field is empty.
fn option_views(options: Vec<String>, value: Option<String>) -> impl IntoView {
    let none = !value.as_ref().is_some_and(|value| options.contains(value));
    let empty = none.then(|| view! { <option value="" selected disabled hidden></option> });
    let options = options
        .into_iter()
        .map(|option| {
            let chosen = value.as_ref() == Some(&option);
            let text = option.clone();
            view! {
                <option value=text selected=chosen prop:selected=chosen>
                    {option}
                </option>
            }
        })
        .collect_view();

    (empty, options)
}

/// Whether a key can open the list of a select or change its choice. A shortcut is a key with
/// Ctrl or Meta.
fn changes(key: &str, shortcut: bool) -> bool {
    match key {
        // These do with any modifier too.
        " " | "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "Home" | "End" | "PageUp"
        | "PageDown" | "Enter" | "F4" => true,
        // Any other character, such as the first letter of an option. A shortcut with one,
        // such as Ctrl+C, is the browser's.
        _ => !shortcut && key.chars().count() == 1,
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

    /// The HTML of a select labelled "Size" in the given state.
    fn render(state: State) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! {
                <Select
                    label="Size"
                    options=vec!["Small".to_string(), "Large".to_string()]
                    value=state.value.map(String::from)
                    on_change=|_: String| {}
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

    /// The opening tags of the options that are selected.
    fn selected(html: &str) -> Vec<Option<&str>> {
        html.split("<option")
            .skip(1)
            .filter_map(|rest| rest.split_once('>').map(|(tag, _)| tag))
            .filter(|tag| has(tag, "selected"))
            .map(|tag| attribute(tag, "value"))
            .collect()
    }

    #[test]
    fn select_shows_the_choice_under_the_callers_label() {
        let html = render(State {
            value: Some("Large"),
            ..State::default()
        });
        let select = tag(&html, "select");
        assert_labelled(&html, select, "Size");
        assert_eq!(selected(&html), [Some("Large")], "{html}");
        for text in [">Small</option>", ">Large</option>"] {
            assert!(html.contains(text), "{html}");
        }
        for name in [
            "disabled",
            "aria-readonly",
            concat!("aria-", "invalid"),
            "aria-describedby",
        ] {
            assert!(!has(select, name), "{name} in {select}");
        }
        assert!(!html.contains("<p"), "{html}");
    }

    #[test]
    fn select_without_a_choice_is_empty() {
        for value in [None, Some("Gone")] {
            let html = render(State {
                value,
                ..State::default()
            });
            assert_eq!(selected(&html), [Some("")], "{html}");
        }
    }

    #[test]
    fn select_invalid_is_marked_and_described_by_the_message() {
        let html = render(State {
            message: Some("Too small"),
            ..State::default()
        });
        assert_invalid(&html, tag(&html, "select"), "Too small");
    }

    #[test]
    fn select_read_only_says_so_and_is_not_disabled() {
        let html = render(State {
            value: Some("Small"),
            readonly: true,
            ..State::default()
        });
        let select = tag(&html, "select");
        assert_eq!(attribute(select, "aria-readonly"), Some("true"), "{select}");
        assert!(!has(select, "disabled"), "{select}");
    }

    #[test]
    fn select_read_only_stops_the_keys_that_change_it() {
        let listed = [
            " ",
            "ArrowUp",
            "ArrowDown",
            "ArrowLeft",
            "ArrowRight",
            "Home",
            "End",
            "PageUp",
            "PageDown",
            "Enter",
            "F4",
        ];
        for key in listed {
            assert!(changes(key, false), "{key}");
            assert!(changes(key, true), "shortcut {key}");
        }
        for key in ["1", "a", "c"] {
            assert!(changes(key, false), "{key}");
            assert!(!changes(key, true), "shortcut {key}");
        }
        for key in ["Tab", "Escape", "Shift", "F5"] {
            assert!(!changes(key, false), "{key}");
        }
    }

    #[test]
    fn select_read_only_is_described_by_the_callers_words() {
        let fixed = |message| {
            render(State {
                message,
                readonly: true,
                readonly_text: true,
                ..State::default()
            })
        };
        let html = fixed(None);
        assert_described(&html, tag(&html, "select"), &["Fixed here"]);
        let html = fixed(Some("Too small"));
        assert_described(&html, tag(&html, "select"), &["Too small", "Fixed here"]);

        let html = render(State {
            readonly_text: true,
            ..State::default()
        });
        assert!(!html.contains("Fixed here"), "{html}");
        assert!(!has(tag(&html, "select"), "aria-describedby"), "{html}");
    }

    #[test]
    fn select_disabled_is_disabled() {
        let html = render(State {
            disabled: true,
            ..State::default()
        });
        assert!(has(tag(&html, "select"), "disabled"), "{html}");
    }

    #[test]
    fn select_hidden_is_not_rendered() {
        let html = render(State {
            value: Some("Large"),
            message: Some("Too small"),
            hidden: true,
            ..State::default()
        });
        for absent in ["<select", "<label", "Size", "Large", "Too small"] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
