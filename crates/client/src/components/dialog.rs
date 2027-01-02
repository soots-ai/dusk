//! A modal dialog with a confirmation form. Its states are described in `docs/components.md`.

use std::sync::atomic::{AtomicUsize, Ordering};

use leptos::{
    ev::{Event, KeyboardEvent},
    html,
    prelude::*,
    text_prop::TextProp,
};
use wasm_bindgen::JsCast;
use web_sys::{HtmlDialogElement, HtmlElement};

use crate::icons::Icon;

use super::{
    announce_modal,
    button::{Button, ButtonKind},
    controls, focused, held_enter, tab_key, Left,
};

/// A dialog that asks the person to confirm. The page behind it cannot be reached while it is open.
#[component]
pub fn Dialog(
    /// Whether it is on screen. When not, it is not rendered at all.
    #[prop(into)]
    open: Signal<bool>,
    /// The visible title, which is also the accessible name.
    #[prop(into)]
    title: TextProp,
    /// What the person is asked to confirm.
    #[prop(into)]
    text: TextProp,
    #[prop(into)] confirm_label: TextProp,
    #[prop(into)] cancel_label: TextProp,
    /// Runs once for each confirmation. The caller does the work and closes the dialog.
    #[prop(into)]
    on_confirm: Callback<()>,
    /// Runs on Escape and on the cancel button. The caller closes the dialog.
    #[prop(into)]
    on_cancel: Callback<()>,
    /// The caller is working: the confirm button is busy and confirming does nothing.
    #[prop(into, optional)]
    loading: Signal<bool>,
    /// What went wrong with the last confirmation.
    #[prop(into, optional)]
    error: Signal<Option<String>>,
    /// A picture before the text of the confirm button.
    #[prop(optional)]
    confirm_icon: Option<Icon>,
    /// A picture before the text of the cancel button.
    #[prop(optional)]
    cancel_icon: Option<Icon>,
    /// Form content between the text and the buttons.
    #[prop(optional)]
    children: Option<ChildrenFn>,
    /// There is nothing to cancel: no cancel button. Escape still runs `on_cancel`.
    #[prop(optional)]
    confirm_only: bool,
) -> impl IntoView {
    // Only a change opens or closes it: a second `true` must not build it again.
    let open = Memo::new(move |_| open.get());

    move || {
        open.get().then(|| {
            view! {
                <OpenDialog
                    title=title.clone()
                    text=text.clone()
                    confirm_label=confirm_label.clone()
                    cancel_label=cancel_label.clone()
                    on_confirm=on_confirm
                    on_cancel=on_cancel
                    loading=loading
                    error=error
                    content=children.clone()
                    confirm_icon=confirm_icon
                    cancel_icon=cancel_icon
                    confirm_only=confirm_only
                />
            }
        })
    }
}

/// The dialog while it is open. It holds the focus and gives it back when it goes.
#[component]
fn OpenDialog(
    title: TextProp,
    text: TextProp,
    confirm_label: TextProp,
    cancel_label: TextProp,
    on_confirm: Callback<()>,
    on_cancel: Callback<()>,
    loading: Signal<bool>,
    error: Signal<Option<String>>,
    confirm_icon: Option<Icon>,
    cancel_icon: Option<Icon>,
    content: Option<ChildrenFn>,
    confirm_only: bool,
) -> impl IntoView {
    // The dialog is named and described by these.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = format!("dialog-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let title_id = format!("{id}-title");
    let text_id = format!("{id}-text");

    let element = NodeRef::<html::Dialog>::new();
    // The shown dialog, and what had the focus before it.
    let shown = StoredValue::new_local(None::<(HtmlDialogElement, Option<HtmlElement>)>);
    let show = move || {
        let Some(dialog) = element.get() else {
            return;
        };
        let opener = focused().and_then(|element| element.dyn_into().ok());
        // Modal: the page behind is inert. Fails only for a dialog that is not in the page.
        if dialog.show_modal().is_ok() {
            announce_modal();
            if let Some(first) = controls(&dialog).first() {
                let _ = first.focus();
            }
        }
        shown.set_value(Some((dialog, opener)));
    };
    // The tests render to HTML without a browser: there is nothing to show there.
    if cfg!(target_arch = "wasm32") {
        Effect::new(move |_| show());
    }
    on_cleanup(move || {
        if let Some((dialog, opener)) = shown.try_get_value().flatten() {
            // The page is inert until the dialog is closed, so this comes first.
            dialog.close();
            if let Some(opener) = opener {
                let _ = opener.focus();
            }
        }
    });

    let keydown = move |event: KeyboardEvent| {
        let Some(dialog) = element.get_untracked() else {
            return;
        };
        // Keys that only steer the input of characters are not for the dialog.
        if event.is_composing() {
            return;
        }
        let in_textarea =
            focused().is_some_and(|element| element.matches("textarea").unwrap_or(false));
        // Keeps the browser from submitting the form or pressing a button.
        if held_enter(&event.key(), event.repeat(), in_textarea) {
            event.prevent_default();
            return;
        }
        let controls = controls(&dialog);
        let at = focused().and_then(|focused| {
            controls
                .iter()
                .position(|control| control.is_same_node(Some(&focused)))
        });
        match key_down(
            &event.key(),
            event.shift_key(),
            at,
            controls.len(),
            on_cancel,
        ) {
            Left::ToBrowser => {}
            Left::Nothing => event.prevent_default(),
            Left::Focus(next) => {
                event.prevent_default();
                let _ = controls[next].focus();
            }
        }
    };

    view! {
        <dialog
            node_ref=element
            class="dialog"
            aria-labelledby=title_id.clone()
            aria-describedby=text_id.clone()
            on:keydown=keydown
            // The browser's other ways to ask a dialog to close.
            on:cancel=move |event: Event| {
                event.prevent_default();
                on_cancel.run(());
            }
            // A click on the dimmed page leaves the focus where it is.
            on:mousedown=move |event| {
                if event.target() == event.current_target() {
                    event.prevent_default();
                }
            }
        >
            <form
                class="dialog-form"
                novalidate=true
                on:submit=move |event| {
                    event.prevent_default();
                    confirm(loading, on_confirm);
                }
            >
                <div class="dialog-head">
                    <div class="dialog-heading">
                        <h2 class="dialog-title" id=title_id.clone()>
                            {move || title.get()}
                        </h2>
                        <p class="dialog-text" id=text_id.clone()>
                            {move || text.get()}
                        </p>
                    </div>
                </div>
                <div class="dialog-body" data-scrolls="true">
                    {content.map(|content| content())}
                    {move || {
                        error
                            .get()
                            .map(|error| {
                                view! {
                                    <p class="dialog-error" role="alert">
                                        {error}
                                    </p>
                                }
                            })
                    }}
                </div>
                <div class="dialog-actions">
                    {(!confirm_only)
                        .then(|| {
                            view! {
                                <Button
                                    label=cancel_label
                                    icon=cancel_icon
                                    on_press=on_cancel
                                    kind=ButtonKind::Quiet
                                />
                            }
                        })}
                    // The form confirms, so that Enter in a field and a click are the same.
                    <Button
                        label=confirm_label
                        icon=confirm_icon
                        on_press=|()| {}
                        loading=loading
                        submit=true
                    />
                </div>
            </form>
        </dialog>
    }
}

/// What submitting the form does.
fn confirm(loading: Signal<bool>, on_confirm: Callback<()>) {
    if !loading.get_untracked() {
        on_confirm.run(());
    }
}

/// Handles a key: Escape cancels, and Tab goes round within the `count` controls of the dialog.
/// `at` is the place of the focused control, if one of them has the focus.
fn key_down(
    key: &str,
    shift: bool,
    at: Option<usize>,
    count: usize,
    on_cancel: Callback<()>,
) -> Left {
    if key == "Escape" {
        on_cancel.run(());
        return Left::Nothing;
    }
    tab_key(key, shift, at, count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    #[derive(Default)]
    struct State {
        closed: bool,
        loading: bool,
        error: Option<&'static str>,
        content: bool,
    }

    /// The HTML of a dialog titled "Remove it?" in the given state.
    fn render(state: State) -> String {
        let owner = Owner::new();
        owner.with(|| {
            let content = state.content.then(|| {
                ChildrenFn::to_children(|| view! { <span>"Form content"</span> }.into_view())
            });
            view! {
                <Dialog
                    open=!state.closed
                    title="Remove it?"
                    text="This cannot be undone"
                    confirm_label="Remove"
                    cancel_label="Keep"
                    on_confirm=|()| {}
                    on_cancel=|()| {}
                    loading=state.loading
                    error=state.error.map(String::from)
                    children=content.unwrap_or_else(|| ChildrenFn::to_children(|| ()))
                />
            }
            .to_html()
            .replace("<!>", "")
        })
    }

    /// The opening tags of the elements `name` in `html`, each with the text up to its end.
    fn elements<'a>(html: &'a str, name: &str) -> Vec<(&'a str, &'a str)> {
        html.split(&format!("<{name} "))
            .skip(1)
            .map(|rest| {
                let (tag, rest) = rest.split_once('>').expect("the tag ends");
                let (inner, _) = rest.split_once(&format!("</{name}>")).expect("it ends");
                (tag, inner)
            })
            .collect()
    }

    /// The value of the attribute `name` of an opening tag. Only for values without spaces.
    fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
        tag.split_whitespace().find_map(|part| {
            let value = part.strip_prefix(name)?.strip_prefix("=\"")?;
            value.split('"').next()
        })
    }

    /// The cancel and the confirm button, each as its tag and its text.
    fn buttons(html: &str) -> [(&str, &str); 2] {
        let buttons = elements(html, "button");
        buttons.try_into().unwrap_or_else(|_| panic!("{html}"))
    }

    /// How often the caller is told for one confirmation.
    fn confirmations(loading: bool) -> u32 {
        let owner = Owner::new();
        owner.with(|| {
            let count = RwSignal::new(0);
            let on_confirm = Callback::new(move |()| count.update(|count| *count += 1));
            confirm(loading.into(), on_confirm);
            count.get_untracked()
        })
    }

    /// What a key press leaves to do with three controls, and how often it cancels.
    fn press(key: &str, shift: bool, at: Option<usize>) -> (Left, u32) {
        let owner = Owner::new();
        owner.with(|| {
            let count = RwSignal::new(0);
            let on_cancel = Callback::new(move |()| count.update(|count| *count += 1));
            let left = key_down(key, shift, at, 3, on_cancel);
            (left, count.get_untracked())
        })
    }

    #[test]
    fn dialog_cancel_is_quiet_beside_the_filled_confirm() {
        let html = render(State::default());
        let [cancel, confirm] = buttons(&html);
        assert_eq!(attribute(cancel.0, "data-quiet"), Some("true"), "{html}");
        for mark in ["data-quiet", "data-outlined", "data-small"] {
            assert_eq!(attribute(confirm.0, mark), None, "{html}");
        }
        assert_eq!(attribute(cancel.0, "data-small"), None, "{html}");
    }

    #[test]
    fn open_dialog_is_named_by_its_title_and_shows_the_callers_texts() {
        let html = render(State::default());
        let dialogs = elements(&html, "dialog");
        assert_eq!(dialogs.len(), 1, "{html}");
        let dialog = dialogs[0].0;

        let title = elements(&html, "h2")[0];
        assert_eq!(title.1, "Remove it?");
        assert!(attribute(title.0, "id").is_some(), "{html}");
        assert_eq!(
            attribute(dialog, "aria-labelledby"),
            attribute(title.0, "id")
        );
        let text = elements(&html, "p")[0];
        assert_eq!(text.1, "This cannot be undone");
        assert_eq!(
            attribute(dialog, "aria-describedby"),
            attribute(text.0, "id")
        );

        let [cancel, confirm] = buttons(&html);
        assert_eq!(cancel.1, "Keep");
        assert_eq!(attribute(cancel.0, "type"), Some("button"));
        assert_eq!(confirm.1, "Remove");
        assert_eq!(attribute(confirm.0, "type"), Some("submit"));
        assert!(!html.contains("aria-busy"), "{html}");
        assert!(!html.contains(r#"role="alert""#), "{html}");
        assert_eq!(confirmations(false), 1);
    }

    #[test]
    fn empty_dialog_has_no_form_content_and_one_with_content_shows_it() {
        let html = render(State::default());
        assert!(!html.contains("Form content"), "{html}");
        assert!(!html.contains("<input"), "{html}");

        let html = render(State {
            content: true,
            ..State::default()
        });
        let form = elements(&html, "form")[0].1;
        assert!(form.contains("<span>Form content</span>"), "{html}");
    }

    #[test]
    fn loading_dialog_is_busy_and_does_not_confirm_again() {
        let html = render(State {
            loading: true,
            ..State::default()
        });
        let [cancel, confirm] = buttons(&html);
        assert_eq!(attribute(confirm.0, "aria-busy"), Some("true"), "{html}");
        assert_eq!(attribute(cancel.0, "aria-busy"), None, "{html}");
        assert_eq!(confirmations(true), 0);
    }

    #[test]
    fn dialog_error_shows_the_callers_text_as_an_alert() {
        let html = render(State {
            error: Some("It could not be removed"),
            ..State::default()
        });
        let shown = elements(&html, "p")
            .into_iter()
            .find(|(tag, _)| attribute(tag, "role") == Some("alert"));
        assert_eq!(
            shown.map(|(_, text)| text),
            Some("It could not be removed"),
            "{html}"
        );
        let [_, confirm] = buttons(&html);
        assert_eq!(attribute(confirm.0, "aria-busy"), None, "{html}");
    }

    #[test]
    fn closed_dialog_is_not_rendered() {
        let html = render(State {
            closed: true,
            content: true,
            error: Some("It could not be removed"),
            ..State::default()
        });
        for absent in [
            "<dialog",
            "<button",
            "Remove",
            "cannot be undone",
            "Form content",
        ] {
            assert!(!html.contains(absent), "{html}");
        }
    }

    #[test]
    fn dialog_escape_cancels_once() {
        assert_eq!(press("Escape", false, Some(1)), (Left::Nothing, 1));
        assert_eq!(press("Escape", false, None), (Left::Nothing, 1));
        for key in ["Enter", " ", "a"] {
            assert_eq!(press(key, false, Some(1)), (Left::ToBrowser, 0), "{key}");
        }
    }

    #[test]
    fn dialog_ignores_a_held_enter_except_in_a_textarea() {
        assert!(held_enter("Enter", true, false));
        for (key, repeat, in_textarea) in [
            ("Enter", false, false),
            ("Enter", false, true),
            ("Enter", true, true),
            ("Tab", true, false),
            ("Escape", true, false),
        ] {
            assert!(
                !held_enter(key, repeat, in_textarea),
                "{key} repeat {repeat} textarea {in_textarea}"
            );
        }
    }

    #[test]
    fn dialog_tab_goes_round_and_never_leaves() {
        for (shift, at, left) in [
            (false, Some(2), Left::Focus(0)),
            (true, Some(0), Left::Focus(2)),
            (false, Some(0), Left::ToBrowser),
            (false, Some(1), Left::ToBrowser),
            (true, Some(1), Left::ToBrowser),
            (true, Some(2), Left::ToBrowser),
            (false, None, Left::Focus(0)),
            (true, None, Left::Focus(2)),
        ] {
            assert_eq!(
                press("Tab", shift, at),
                (left, 0),
                "shift {shift} at {at:?}"
            );
        }
    }
}
