//! The help of a page: a round question mark button and the panel it opens at the right side. Its
//! states are described in `docs/components.md`.

use std::time::Duration;

use leptos::{
    ev::{self, KeyboardEvent},
    html,
    prelude::*,
    text_prop::TextProp,
};

use super::{
    button::{Button, ButtonKind},
    controls, held_enter, modals_opened,
    side_panel::focus_first,
};
use crate::icons::Icon;

/// One part of the help: a heading and the text below it.
#[derive(Clone)]
pub struct Part {
    heading: TextProp,
    text: TextProp,
    hidden: Signal<bool>,
}

impl Part {
    pub fn new(heading: impl Into<TextProp>, text: impl Into<TextProp>) -> Self {
        Self {
            heading: heading.into(),
            text: text.into(),
            hidden: Signal::default(),
        }
    }

    /// Not rendered while `hidden` holds.
    pub fn hidden(mut self, hidden: impl Into<Signal<bool>>) -> Self {
        self.hidden = hidden.into();
        self
    }
}

/// A button at the lower right that opens the help at the right side. The page beside the open help
/// stays usable, and a dialog or a side panel that opens closes it. Both stand in the nearest
/// positioned element.
#[component]
pub fn PageHelp(
    /// The accessible name of the button and of the panel.
    #[prop(into)]
    name: TextProp,
    /// The visible title of the panel.
    #[prop(into)]
    title: TextProp,
    /// The introduction below the title.
    #[prop(into)]
    intro: TextProp,
    /// The accessible name of the close button, which shows a cross.
    #[prop(into)]
    close_label: TextProp,
    /// The parts of the body, which scrolls.
    #[prop(optional)]
    parts: Vec<Part>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    let help = Help {
        name,
        title,
        intro,
        close_label,
        parts,
    };
    page_help(help, RwSignal::new(false), hidden)
}

/// What the caller gives.
#[derive(Clone)]
struct Help {
    name: TextProp,
    title: TextProp,
    intro: TextProp,
    close_label: TextProp,
    parts: Vec<Part>,
}

/// The button, or the panel while `open`.
fn page_help(help: Help, open: RwSignal<bool>, hidden: Signal<bool>) -> impl IntoView {
    let button = NodeRef::<html::Button>::new();
    // Set on closing: the button, which is then built again, takes the focus.
    let give_back = StoredValue::new(false);
    let close = Callback::new(move |()| {
        give_back.try_set_value(true);
        open.try_set(false);
    });
    // The tests render to HTML without a browser: there is nothing to focus there.
    if cfg!(target_arch = "wasm32") {
        Effect::new(move |_| {
            if let Some(button) = button.get() {
                if give_back.get_value() {
                    give_back.set_value(false);
                    // Fails only for an element that cannot take the focus, which a button can.
                    let _ = button.focus();
                }
            }
        });
        // A help that was hidden comes back closed.
        Effect::new(move |_| {
            if hidden.get() {
                open.set(false);
            }
        });
    }
    // Only a change builds the button or the panel again.
    let shown = Memo::new(move |_| (!hidden.get()).then(|| open.get()));

    move || {
        let help = help.clone();
        shown.get().map(|open_now| {
            if open_now {
                view! { <OpenPanel help=help open=open on_close=close/> }.into_any()
            } else {
                let name = help.name;
                view! {
                    <button
                        node_ref=button
                        type="button"
                        class="page-help-button"
                        aria-label={
                            let name = name.clone();
                            move || name.get()
                        }
                        title=move || name.get()
                        on:click=move |_| open.set(true)
                        on:keydown=ignore_held_enter
                    >
                        {Icon::CircleQuestionMark.draw("page-help-icon")}
                    </button>
                }
                .into_any()
            }
        })
    }
}

/// The panel while it is open.
#[component]
fn OpenPanel(help: Help, open: RwSignal<bool>, on_close: Callback<()>) -> impl IntoView {
    let Help {
        name,
        title,
        intro,
        close_label,
        parts,
    } = help;
    let panel = NodeRef::<html::Aside>::new();
    let body = NodeRef::<html::Div>::new();
    if cfg!(target_arch = "wasm32") {
        // Once the panel is in the page.
        Effect::new(move |_| {
            if let Some(panel) = panel.get() {
                focus_first(&panel);
            }
        });
        // Another help in the same panel is read from its start.
        let title = title.clone();
        Effect::new(move |_| {
            title.get();
            if let Some(body) = body.get_untracked() {
                body.set_scroll_top(0);
            }
        });
        // What opens over the page takes the place of the help, and has the focus itself.
        let modals = modals_opened();
        let before = modals.get_untracked();
        Effect::new(move |_| {
            if modals.get() != before {
                open.try_set(false);
            }
        });
        // Escape closes wherever the focus is, so the window listens.
        let listener = window_event_listener(ev::keydown, move |event| {
            if event.key() == "Tab" {
                // A body that scrolls becomes a Tab stop before the focus moves.
                if let Some(panel) = panel.get_untracked() {
                    controls(&panel);
                }
            }
            if event.key() != "Escape" || event.is_composing() {
                return;
            }
            // What else uses the key, such as an open list, prevents its default. It may hear of
            // the key after this listener, so the answer is read once the key has been everywhere.
            set_timeout(
                move || {
                    let taken = event.default_prevented();
                    key_down(&event.key(), event.repeat(), taken, on_close);
                },
                Duration::ZERO,
            );
        });
        on_cleanup(move || listener.remove());
    }

    let parts = parts
        .into_iter()
        .map(
            |Part {
                 heading,
                 text,
                 hidden,
             }| {
                move || {
                    let (heading, text) = (heading.clone(), text.clone());
                    (!hidden.get()).then(|| {
                        view! {
                            <h3 class="page-help-heading">{move || heading.get()}</h3>
                            <p class="page-help-text">{move || text.get()}</p>
                        }
                    })
                }
            },
        )
        .collect_view();

    view! {
        <aside
            node_ref=panel
            class="page-help"
            aria-label=move || name.get()
            on:keydown=ignore_held_enter
        >
            <div class="side-panel-head">
                <div class="side-panel-heading">
                    <h2 class="side-panel-title">{move || title.get()}</h2>
                    <p class="side-panel-description">{move || intro.get()}</p>
                </div>
                <Button
                    label=close_label
                    on_press=on_close
                    icon=Icon::X
                    icon_only=true
                    kind=ButtonKind::Quiet
                    small=true
                />
            </div>
            <div node_ref=body class="page-help-body" data-scrolls="true">
                {parts}
            </div>
        </aside>
    }
}

/// The Enter that opened or closed the help must not go on to press what then has the focus.
fn ignore_held_enter(event: KeyboardEvent) {
    if held_enter(&event.key(), event.repeat(), false) {
        event.prevent_default();
    }
}

/// Escape closes, unless it is held down or something else has `taken` it.
fn key_down(key: &str, repeat: bool, taken: bool, on_close: Callback<()>) {
    if key == "Escape" && !repeat && !taken {
        on_close.try_run(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::markup::{attribute, tag};
    use leptos::tachys::view::RenderHtml;

    fn help(parts: Vec<Part>) -> Help {
        Help {
            name: "Help with suppliers".into(),
            title: "Suppliers".into(),
            intro: "Everyone you buy from".into(),
            close_label: "Shut".into(),
            parts,
        }
    }

    /// The HTML of the help, with its panel open or not.
    fn render(open: bool, parts: Vec<Part>) -> String {
        let owner = Owner::new();
        owner.with(|| {
            page_help(help(parts), RwSignal::new(open), false.into())
                .to_html()
                .replace("<!>", "")
        })
    }

    /// How often a key press closes the help.
    fn closes(key: &str, repeat: bool, taken: bool) -> u32 {
        let owner = Owner::new();
        owner.with(|| {
            let count = RwSignal::new(0);
            let on_close = Callback::new(move |()| count.update(|count| *count += 1));
            key_down(key, repeat, taken, on_close);
            count.get_untracked()
        })
    }

    #[test]
    fn closed_page_help_is_a_named_button_without_its_panel() {
        let html = render(false, vec![Part::new("Contracts", "When each one ends")]);
        let button = tag(&html, "button");
        assert_eq!(attribute(button, "type"), Some("button"), "{html}");
        assert_eq!(
            attribute(button, "aria-label"),
            Some("Help with suppliers"),
            "{html}"
        );
        for absent in ["<aside", "Suppliers", "Contracts", "Shut"] {
            assert!(!html.contains(absent), "{html}");
        }
    }

    #[test]
    fn open_page_help_is_a_named_region_with_the_callers_texts_in_place_of_the_button() {
        let html = render(
            true,
            vec![
                Part::new("Contracts", "When each one ends"),
                Part::new("Checks", "What was looked at"),
            ],
        );
        let panel = tag(&html, "aside");
        assert_eq!(
            attribute(panel, "aria-label"),
            Some("Help with suppliers"),
            "{html}"
        );
        for text in [
            ">Suppliers</h2>",
            ">Everyone you buy from</p>",
            ">Contracts</h3>",
            ">When each one ends</p>",
            ">Checks</h3>",
            ">What was looked at</p>",
        ] {
            assert!(html.contains(text), "{html}");
        }
        // The one button left is the close button.
        let close = tag(&html, "button");
        assert_eq!(attribute(close, "aria-label"), Some("Shut"), "{html}");
        assert!(!html.contains("page-help-button"), "{html}");
    }

    #[test]
    fn page_help_without_parts_has_a_title_an_introduction_and_no_headings_below_them() {
        let html = render(true, Vec::new());
        assert!(html.contains(">Suppliers</h2>"), "{html}");
        assert!(!html.contains("<h3"), "{html}");
    }

    #[test]
    fn hidden_page_help_is_not_rendered() {
        let owner = Owner::new();
        let html = owner.with(|| {
            view! {
                <PageHelp
                    name="Help with suppliers"
                    title="Suppliers"
                    intro="Everyone you buy from"
                    close_label="Shut"
                    hidden=true
                />
            }
            .to_html()
        });
        for absent in ["<button", "<aside", "Help with suppliers", "Suppliers"] {
            assert!(!html.contains(absent), "{html}");
        }
    }

    #[test]
    fn escape_closes_the_page_help_unless_held_or_taken() {
        assert_eq!(closes("Escape", false, false), 1);
        assert_eq!(closes("Escape", true, false), 0);
        assert_eq!(closes("Escape", false, true), 0);
        for key in ["Enter", " ", "Tab"] {
            assert_eq!(closes(key, false, false), 0, "{key}");
        }
    }
}
