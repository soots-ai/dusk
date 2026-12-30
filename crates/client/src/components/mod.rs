//! The component library. The contract every component follows is in `docs/components.md`.

// No screen uses these yet: only the gallery and the tests build them.
#[cfg(any(feature = "gallery", test))]
pub mod badge;
#[cfg(any(feature = "gallery", test))]
pub mod banner;
#[cfg(any(feature = "gallery", test))]
pub mod button;
#[cfg(any(feature = "gallery", test))]
pub mod card;
#[cfg(any(feature = "gallery", test))]
pub mod checkbox;
#[cfg(any(feature = "gallery", test))]
pub mod date_field;
#[cfg(any(feature = "gallery", test))]
pub mod dialog;
#[cfg(any(feature = "gallery", test))]
pub mod empty_state;
#[cfg(any(feature = "gallery", test))]
pub mod file_field;
pub mod nav_link;
#[cfg(any(feature = "gallery", test))]
pub mod page_header;
#[cfg(any(feature = "gallery", test))]
pub mod searchable_select;
#[cfg(any(feature = "gallery", test))]
pub mod select;
#[cfg(any(feature = "gallery", test))]
pub mod table;
#[cfg(any(feature = "gallery", test))]
pub mod tabs;
#[cfg(any(feature = "gallery", test))]
pub mod text_area;
#[cfg(any(feature = "gallery", test))]
pub mod text_field;
#[cfg(any(feature = "gallery", test))]
pub mod toast;

/// An id of its own for a form control, which its label and message point to.
#[cfg(any(feature = "gallery", test))]
fn field_id() -> String {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!("form-field-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// The ids of what describes a form control: its message, and the note that it is read only.
#[cfg(any(feature = "gallery", test))]
fn described_by(id: &str, message: bool, note: bool) -> Option<String> {
    let message = message.then(|| format!("{id}-message"));
    let note = note.then(|| format!("{id}-readonly"));
    match (message, note) {
        (Some(message), Some(note)) => Some(format!("{message} {note}")),
        (message, note) => message.or(note),
    }
}

/// The caller's words for read only, while a control is it, for the controls whose role cannot
/// say so. It is not shown: assistive software reads it as part of the control's description.
#[cfg(any(feature = "gallery", test))]
fn readonly_note(readonly: Signal<bool>, text: Signal<Option<String>>, id: &str) -> impl IntoView {
    let id = format!("{id}-readonly");
    move || {
        let text = text.get().filter(|_| readonly.get())?;
        let id = id.clone();
        Some(view! {
            <span id=id hidden>
                {text}
            </span>
        })
    }
}

/// The validation message below a form control, with the id that describes the control.
#[cfg(any(feature = "gallery", test))]
fn field_message(message: Signal<Option<String>>, id: String) -> impl IntoView {
    move || {
        let id = id.clone();
        message.get().map(|text| {
            view! {
                <p class="field-message" id=id>
                    {text}
                </p>
            }
        })
    }
}

#[cfg(any(feature = "gallery", test))]
use leptos::prelude::*;

/// What the tests of the form controls read in the HTML of one.
#[cfg(test)]
mod markup {
    /// The opening tag of the one element `name` in `html`.
    pub fn tag<'a>(html: &'a str, name: &str) -> &'a str {
        let open = format!("<{name} ");
        assert_eq!(html.matches(&open).count(), 1, "{html}");
        let element = &html[html.find(&open).expect("the element")..];
        element.split_once('>').expect("the tag ends").0
    }

    /// The value of the attribute `name` of an opening tag.
    pub fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
        let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
        rest.split_once('"').map(|(value, _)| value)
    }

    /// Whether an opening tag has the attribute `name`, with or without a value.
    pub fn has(tag: &str, name: &str) -> bool {
        tag.split_whitespace()
            .any(|part| part.trim_end_matches('/').split('=').next() == Some(name))
    }

    /// Checks that the label is tied to the control, and names it.
    pub fn assert_labelled(html: &str, control: &str, label: &str) {
        let id = attribute(control, "id");
        assert!(id.is_some(), "{control}");
        assert_eq!(attribute(tag(html, "label"), "for"), id, "{html}");
        assert!(html.contains(&format!(">{label}</label>")), "{html}");
    }

    /// Checks that the control is described by exactly these texts, in this order, each the
    /// whole content of the element with the id.
    pub fn assert_described(html: &str, control: &str, texts: &[&str]) {
        let ids = attribute(control, "aria-describedby").unwrap_or_default();
        let described: Vec<&str> = ids
            .split_whitespace()
            .map(|id| {
                let (_, element) = html
                    .split_once(&format!(" id=\"{id}\""))
                    .expect("a description");
                let (_, content) = element.split_once('>').expect("the tag ends");
                content.split_once("</").expect("the element ends").0
            })
            .collect();
        assert_eq!(described, texts, "{html}");
    }

    /// Checks that the control is marked invalid and described by the message.
    pub fn assert_invalid(html: &str, control: &str, message: &str) {
        assert_eq!(
            attribute(control, concat!("aria-", "invalid")),
            Some("true"),
            "{control}"
        );
        let paragraph = tag(html, "p");
        assert!(attribute(paragraph, "id").is_some(), "{paragraph}");
        assert_eq!(
            attribute(control, "aria-describedby"),
            attribute(paragraph, "id"),
            "{html}"
        );
        assert!(html.contains(&format!(">{message}</p>")), "{html}");
    }
}
