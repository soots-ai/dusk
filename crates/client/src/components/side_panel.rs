//! A side panel (drawer) at the right of the window. Its states are described in
//! `docs/components.md`.

use std::sync::atomic::{AtomicUsize, Ordering};

use leptos::{
    ev::{Event, KeyboardEvent, MouseEvent},
    html,
    prelude::*,
    text_prop::TextProp,
};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlDialogElement, HtmlElement, Node};

use super::{
    announce_modal,
    button::{Button, ButtonKind},
    controls, focused, held_enter, tab_key, Left,
};
use crate::icons::Icon;

/// What leads back to what the panel showed before.
#[derive(Clone, PartialEq)]
pub struct Back {
    label: String,
    steps: Option<String>,
}

impl Back {
    /// `label` is the text of the back button, which is also its accessible name.
    // No screen leads back in a panel yet.
    #[cfg(any(feature = "gallery", test))]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            steps: None,
        }
    }

    /// A text beside the button, such as how many steps lead back.
    #[cfg(any(feature = "gallery", test))]
    pub fn steps(mut self, text: impl Into<String>) -> Self {
        self.steps = Some(text.into());
        self
    }
}

/// A panel over the right of the page, for the detail of one thing. The page behind it cannot be
/// reached while it is open.
#[component]
pub fn SidePanel(
    /// Whether it is on screen. When not, it is not rendered at all.
    #[prop(into)]
    open: Signal<bool>,
    /// The visible title, which is also the accessible name.
    #[prop(into)]
    title: TextProp,
    /// The accessible name of the close button, which shows a cross.
    #[prop(into)]
    close_label: TextProp,
    /// Runs on Escape, on the close button and on a click on the dimmed page. The caller closes
    /// the panel.
    #[prop(into)]
    on_close: Callback<()>,
    /// What the panel shows, below the title. It is also the accessible description.
    #[prop(into, optional)]
    description: Signal<Option<String>>,
    /// The back trail below the head.
    #[prop(into, optional)]
    back: Signal<Option<Back>>,
    /// Runs on the back button. The caller shows what was there before.
    #[prop(into, optional)]
    on_back: Option<Callback<()>>,
    /// The actions below the body, usually buttons.
    #[prop(into, optional_no_strip)]
    footer: Option<ViewFn>,
    /// The body, which scrolls.
    children: ChildrenFn,
) -> impl IntoView {
    // Only a change opens or closes it: a second `true` must not build it again.
    let open = Memo::new(move |_| open.get());

    move || {
        open.get().then(|| {
            view! {
                <OpenPanel
                    title=title.clone()
                    close_label=close_label.clone()
                    on_close=on_close
                    description=description
                    back=back
                    on_back=on_back
                    footer=footer.clone()
                    content=children.clone()
                />
            }
        })
    }
}

/// The panel while it is open. It holds the focus and gives it back when it goes.
#[component]
fn OpenPanel(
    title: TextProp,
    close_label: TextProp,
    on_close: Callback<()>,
    description: Signal<Option<String>>,
    back: Signal<Option<Back>>,
    on_back: Option<Callback<()>>,
    footer: Option<ViewFn>,
    content: ChildrenFn,
) -> impl IntoView {
    // The panel is named and described by these.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = format!("side-panel-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let title_id = format!("{id}-title");
    let description_id = format!("{id}-description");

    let element = NodeRef::<html::Dialog>::new();
    let body = NodeRef::<html::Div>::new();
    // The shown panel, and what had the focus before it.
    let shown = StoredValue::new_local(None::<(HtmlDialogElement, Option<HtmlElement>)>);
    // The tests render to HTML without a browser: there is nothing to show there.
    if cfg!(target_arch = "wasm32") {
        Effect::new(move |_| {
            let Some(panel) = element.get() else {
                return;
            };
            let opener = focused().and_then(|element| element.dyn_into().ok());
            // Modal: the page behind is inert. Fails only for a dialog that is not in the page.
            if panel.show_modal().is_ok() {
                announce_modal();
                focus_first(&panel);
            }
            shown.set_value(Some((panel, opener)));
        });
        // Another thing in the same panel is read from its start.
        let title = title.clone();
        Effect::new(move |_| {
            title.get();
            if let Some(body) = body.get_untracked() {
                body.set_scroll_top(0);
            }
        });
    }
    on_cleanup(move || {
        if let Some((panel, opener)) = shown.try_get_value().flatten() {
            // The page is inert until the dialog is closed, so this comes first.
            panel.close();
            if let Some(opener) = opener {
                let _ = opener.focus();
            }
        }
    });

    // A change of content can remove the control that has the focus.
    let keep_focus = move |_| {
        // Once the new content is in the page.
        request_animation_frame(move || {
            let Some(panel) = element.try_get_untracked().flatten() else {
                return;
            };
            let inside = focused().is_some_and(|element| panel.contains(Some(&element)));
            if panel.open() && !inside {
                focus_first(&panel);
            }
        });
    };

    let keydown = move |event: KeyboardEvent| {
        let Some(panel) = element.get_untracked() else {
            return;
        };
        // Keys that only steer the input of characters, or that something in the panel has
        // used, are not for the panel. Nor are those of a dialog in it.
        if event.is_composing() || event.default_prevented() || in_other_dialog(&event, &panel) {
            return;
        }
        let in_textarea =
            focused().is_some_and(|element| element.matches("textarea").unwrap_or(false));
        // The press that opened the panel must not go on to close it.
        if held_enter(&event.key(), event.repeat(), in_textarea) {
            event.prevent_default();
            return;
        }
        let controls = controls(&panel);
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
            on_close,
        ) {
            Left::ToBrowser => {}
            Left::Nothing => event.prevent_default(),
            Left::Focus(next) => {
                event.prevent_default();
                let _ = controls[next].focus();
            }
        }
    };

    // A click on the dimmed page is one that starts and ends on the dialog itself: the panel's
    // content covers it.
    let on_dimmed = StoredValue::new(false);
    // The second click of a double click that opened the panel lands in it, where it must do
    // nothing: only clicks that began here count.
    let pressed = StoredValue::new(false);
    let second_click = move |event: MouseEvent| {
        if event.detail() > 1 && !pressed.get_value() {
            event.stop_propagation();
        }
    };
    let mousedown = move |event: MouseEvent| {
        if event.detail() <= 1 {
            pressed.set_value(true);
        }
        let dimmed = on_itself(&event);
        on_dimmed.set_value(dimmed);
        if dimmed {
            // Leaves the focus where it is.
            event.prevent_default();
        }
    };
    let mouseup = move |event: MouseEvent| {
        if !on_itself(&event) {
            on_dimmed.set_value(false);
        }
    };
    let click = move |event: MouseEvent| {
        if on_itself(&event) && on_dimmed.get_value() {
            on_close.run(());
        }
    };

    let has_description = move || description.read().is_some();
    let described_by = {
        let description_id = description_id.clone();
        move || has_description().then(|| description_id.clone())
    };

    view! {
        <dialog
            node_ref=element
            class="side-panel"
            aria-labelledby=title_id.clone()
            aria-describedby=described_by
            on:keydown=keydown
            // The browser's other ways to ask a dialog to close. A file field in the panel
            // sends the same event when its picker is left.
            on:cancel=move |event: Event| {
                if event.target() == event.current_target() {
                    event.prevent_default();
                    on_close.run(());
                }
            }
            on:mousedown=mousedown
            on:mouseup=mouseup
            on:click=click
            on:click:capture=second_click
            on:focusout=keep_focus
        >
            <div class="side-panel-head">
                <div class="side-panel-heading">
                    <h2 class="side-panel-title" id=title_id.clone()>
                        {move || title.get()}
                    </h2>
                    {move || {
                        description
                            .get()
                            .map(|text| {
                                view! {
                                    <p class="side-panel-description" id=description_id.clone()>
                                        {text}
                                    </p>
                                }
                            })
                    }}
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
            {trail(back, on_back)}
            <div class="side-panel-body" data-scrolls="true" node_ref=body>
                {content()}
            </div>
            {footer.map(|footer| view! { <div class="side-panel-foot">{footer.run()}</div> })}
        </dialog>
    }
}

/// The back trail. It is built once and kept while there is a way back, so that the button keeps
/// the focus from one step to the next.
fn trail(back: Signal<Option<Back>>, on_back: Option<Callback<()>>) -> impl IntoView {
    let there = Memo::new(move |_| back.read().is_some());
    let label = move || back.get().map(|back| back.label).unwrap_or_default();
    let steps = move || back.get().and_then(|back| back.steps);

    move || {
        there.get().then(|| {
            view! {
                <div class="side-panel-back">
                    <Button
                        label=label
                        on_press=move |()| {
                            if let Some(on_back) = on_back {
                                on_back.run(());
                            }
                        }
                        icon=Icon::ArrowLeft
                        kind=ButtonKind::Quiet
                        small=true
                    />
                    {move || {
                        steps().map(|text| view! { <span class="side-panel-steps">{text}</span> })
                    }}
                </div>
            }
        })
    }
}

/// Handles a key: Escape closes, and Tab goes round within the `count` controls of the panel.
fn key_down(
    key: &str,
    shift: bool,
    at: Option<usize>,
    count: usize,
    on_close: Callback<()>,
) -> Left {
    if key == "Escape" {
        on_close.run(());
        return Left::Nothing;
    }
    tab_key(key, shift, at, count)
}

/// Gives the focus to the first control of a panel.
pub(super) fn focus_first(panel: &Element) {
    if let Some(first) = controls(panel).first() {
        let _ = first.focus();
    }
}

/// Whether the event happened on the element that listens, not on something in it.
fn on_itself(event: &MouseEvent) -> bool {
    event.target() == event.current_target()
}

/// Whether the event comes from a dialog inside the panel.
fn in_other_dialog(event: &KeyboardEvent, panel: &Element) -> bool {
    let Some(target) = event
        .target()
        .and_then(|target| target.dyn_into::<Node>().ok())
    else {
        return false;
    };
    let Ok(dialogs) = panel.query_selector_all("dialog") else {
        return false;
    };
    (0..dialogs.length())
        .filter_map(|at| dialogs.item(at))
        .any(|dialog| dialog.contains(Some(&target)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::markup::{attribute, tag};
    use leptos::tachys::view::RenderHtml;

    #[derive(Default)]
    struct State {
        closed: bool,
        description: Option<&'static str>,
        back: Option<Back>,
        footer: bool,
    }

    /// The HTML of a side panel titled "Acme" in the given state.
    fn render(state: State) -> String {
        let owner = Owner::new();
        owner.with(|| {
            let footer = state
                .footer
                .then(|| ViewFn::from(|| view! { <span>"Actions"</span> }));
            view! {
                <SidePanel
                    open=!state.closed
                    title="Acme"
                    close_label="Shut"
                    on_close=|()| {}
                    description=state.description.map(String::from)
                    back=state.back
                    footer=footer
                >
                    <span>"Content"</span>
                </SidePanel>
            }
            .to_html()
            .replace("<!>", "")
        })
    }

    /// What a key press leaves to do with three controls, and how often it closes.
    fn press(key: &str, shift: bool, at: Option<usize>) -> (Left, u32) {
        let owner = Owner::new();
        owner.with(|| {
            let count = RwSignal::new(0);
            let on_close = Callback::new(move |()| count.update(|count| *count += 1));
            let left = key_down(key, shift, at, 3, on_close);
            (left, count.get_untracked())
        })
    }

    #[test]
    fn side_panel_is_named_by_its_title_and_has_a_close_button_and_the_content() {
        let html = render(State::default());
        let panel = tag(&html, "dialog");
        let title = tag(&html, "h2");
        assert!(attribute(title, "id").is_some(), "{html}");
        assert_eq!(
            attribute(panel, "aria-labelledby"),
            attribute(title, "id"),
            "{html}"
        );
        assert!(html.contains(">Acme</h2>"), "{html}");
        assert!(html.contains("<span>Content</span>"), "{html}");
        let close = tag(&html, "button");
        assert_eq!(attribute(close, "aria-label"), Some("Shut"), "{html}");
        assert!(!html.contains(">Shut<"), "{html}");
    }

    #[test]
    fn side_panel_without_optional_inputs_has_no_description_trail_or_footer() {
        let html = render(State::default());
        assert!(!html.contains("aria-describedby"), "{html}");
        for absent in ["<p ", "<p>", "side-panel-back", "side-panel-foot"] {
            assert!(!html.contains(absent), "{html}");
        }
    }

    #[test]
    fn side_panel_shows_the_description_and_the_footer() {
        let html = render(State {
            description: Some("Supplier"),
            footer: true,
            ..State::default()
        });
        let description = tag(&html, "p");
        assert_eq!(
            attribute(tag(&html, "dialog"), "aria-describedby"),
            attribute(description, "id"),
            "{html}"
        );
        assert!(html.contains(">Supplier</p>"), "{html}");
        assert!(html.contains("<span>Actions</span>"), "{html}");
    }

    #[test]
    fn side_panel_back_trail_has_a_button_and_the_steps_beside_it() {
        let html = render(State {
            back: Some(Back::new("Back to Acme")),
            ..State::default()
        });
        assert!(html.contains("side-panel-back"), "{html}");
        assert!(html.contains("Back to Acme</button>"), "{html}");
        assert!(!html.contains("side-panel-steps"), "{html}");

        let html = render(State {
            back: Some(Back::new("Back to Acme").steps("2 steps back")),
            ..State::default()
        });
        assert!(html.contains(">2 steps back</span>"), "{html}");
    }

    #[test]
    fn closed_side_panel_is_not_rendered() {
        let html = render(State {
            closed: true,
            description: Some("Supplier"),
            footer: true,
            ..State::default()
        });
        for absent in [
            "<dialog", "<button", "Acme", "Content", "Supplier", "Actions",
        ] {
            assert!(!html.contains(absent), "{html}");
        }
    }

    #[test]
    fn side_panel_escape_closes_once_and_tab_goes_round() {
        assert_eq!(press("Escape", false, Some(1)), (Left::Nothing, 1));
        for key in ["Enter", " ", "a"] {
            assert_eq!(press(key, false, Some(1)), (Left::ToBrowser, 0), "{key}");
        }
        for (shift, at, left) in [
            (false, Some(2), Left::Focus(0)),
            (true, Some(0), Left::Focus(2)),
            (false, Some(1), Left::ToBrowser),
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
