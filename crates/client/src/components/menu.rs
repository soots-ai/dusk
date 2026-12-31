//! A drop down menu: a button and the list of actions it opens. Its states are described in
//! `docs/components.md`.

use std::sync::atomic::{AtomicUsize, Ordering};

use leptos::{
    ev::{self, FocusEvent, KeyboardEvent, MouseEvent},
    html,
    prelude::*,
    text_prop::TextProp,
};
use wasm_bindgen::JsCast;
use web_sys::{EventTarget, HtmlElement, Node};

use super::person::mark;

/// The texts of one action of the caller's. The button shows its own in the same way.
#[derive(Clone)]
pub struct Entry {
    label: TextProp,
    second: Option<TextProp>,
    initials: Option<TextProp>,
}

impl Entry {
    /// An entry with this visible text, which starts its accessible name.
    pub fn new(label: impl Into<TextProp>) -> Self {
        Self {
            label: label.into(),
            second: None,
            initials: None,
        }
    }

    /// A second line below the label, which is part of the accessible name.
    pub fn second(mut self, text: impl Into<TextProp>) -> Self {
        self.second = Some(text.into());
        self
    }

    /// Initials in a round mark before the label. Assistive software skips them.
    pub fn initials(mut self, text: impl Into<TextProp>) -> Self {
        self.initials = Some(text.into());
        self
    }
}

/// A button that opens a short list of actions.
#[component]
pub fn Menu(
    /// The visible text of the button, which starts its accessible name and that of the list.
    #[prop(into)]
    label: TextProp,
    /// The actions, in their order.
    entries: Vec<Entry>,
    /// Runs once each time the person runs an entry, with its place.
    #[prop(into)]
    on_choose: Callback<usize>,
    /// A second line on the button.
    #[prop(into, optional)]
    second: Option<TextProp>,
    /// Initials in a round mark on the button.
    #[prop(into, optional)]
    initials: Option<TextProp>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    let model = Model {
        count: entries.len(),
        on_choose,
        open: RwSignal::new(false),
    };
    let button = Entry {
        label,
        second,
        initials,
    };
    menu_view(model, button, entries, hidden)
}

/// What the caller gave, and whether the person has the list open.
#[derive(Clone, Copy)]
struct Model {
    count: usize,
    on_choose: Callback<usize>,
    open: RwSignal<bool>,
}

/// What a key press in the menu leaves to do.
#[derive(Debug, PartialEq)]
enum Step {
    /// The key is not the menu's.
    Ignored,
    /// The key has been dealt with.
    Used,
    /// The entry at this place takes the focus.
    Entry(usize),
    /// The menu has closed: the button takes the focus back.
    Back,
    /// The menu has closed: the button takes the focus, and the key goes on from there.
    On,
}

impl Model {
    /// A click on the button. A menu without entries does not open.
    fn toggle(self) {
        self.open.set(!self.open.get_untracked() && self.count > 0);
    }

    fn close(self) {
        if self.open.get_untracked() {
            self.open.set(false);
        }
    }

    /// Runs the entry at this place and closes the menu.
    fn choose(self, at: usize) {
        if self.open.get_untracked() {
            self.close();
            self.on_choose.run(at);
        }
    }

    /// Handles a key. `at` is the place of the entry that has the focus; without one the button
    /// has it.
    fn key(self, key: &str, repeat: bool, at: Option<usize>) -> Step {
        let press = matches!(key, "Enter" | " ");
        // The press that opened the menu must not go on to run an entry, nor the one that ran an
        // entry to open the menu again.
        if press && repeat {
            return Step::Used;
        }
        if !self.open.get_untracked() {
            if (press || key == "ArrowDown") && at.is_none() && self.count > 0 {
                self.open.set(true);
                return Step::Used;
            }
            return Step::Ignored;
        }
        // Only a menu with entries is open.
        let last = self.count - 1;
        match key {
            "ArrowDown" => Step::Entry(at.filter(|at| *at < last).map_or(0, |at| at + 1)),
            "ArrowUp" => Step::Entry(at.filter(|at| *at > 0).map_or(last, |at| at - 1)),
            "Home" => Step::Entry(0),
            "End" => Step::Entry(last),
            "Escape" => {
                self.close();
                Step::Back
            }
            "Tab" => {
                self.close();
                Step::On
            }
            // On an entry the browser turns the press into a click, which runs it.
            _ if press && at.is_none() => {
                self.close();
                Step::Back
            }
            _ => Step::Ignored,
        }
    }
}

/// The button and the list, which take the focus from one another.
#[derive(Clone, Copy)]
struct Parts {
    button: NodeRef<html::Button>,
    list: NodeRef<html::Div>,
}

impl Parts {
    fn focus_button(self) {
        if let Some(button) = self.button.get_untracked() {
            // Fails only for an element that cannot take the focus, which a button can.
            let _ = button.focus();
        }
    }

    fn focus_entry(self, at: usize) {
        let entry = self
            .list
            .get_untracked()
            .and_then(|list| list.children().item(u32::try_from(at).ok()?))
            .and_then(|entry| entry.dyn_into::<HtmlElement>().ok());
        if let Some(entry) = entry {
            let _ = entry.focus();
        }
    }

    fn keydown(self, model: Model, at: Option<usize>, event: KeyboardEvent) {
        // With these the key is the browser's.
        if event.is_composing() || event.alt_key() || event.ctrl_key() || event.meta_key() {
            return;
        }
        let step = model.key(&event.key(), event.repeat(), at);
        match step {
            Step::Ignored => return,
            Step::Used => {}
            Step::Entry(next) => self.focus_entry(next),
            Step::Back | Step::On => self.focus_button(),
        }
        if step != Step::On {
            event.prevent_default();
            // A dialog or a panel around the menu must not act on the key too.
            event.stop_propagation();
        }
    }
}

/// Closes the list when what an event is about is not in the menu.
fn close_outside(model: Model, root: NodeRef<html::Div>, target: Option<EventTarget>) {
    // The focus leaves a menu that is taken from the page after its signals are gone.
    let Some(root) = root.try_get_untracked() else {
        return;
    };
    let target = target.and_then(|target| target.dyn_into::<Node>().ok());
    if !root.is_some_and(|root| root.contains(target.as_ref())) {
        model.close();
    }
}

/// The mark, the label and the second line, in the button and in an entry alike.
fn content(entry: Entry) -> impl IntoView {
    let Entry {
        label,
        second,
        initials,
    } = entry;
    view! {
        {initials.map(mark)}
        <span class="menu-text">
            <span class="menu-label">{move || label.get()}</span>
            {second
                .map(|second| view! { <span class="menu-second">{move || second.get()}</span> })}
        </span>
    }
}

fn menu_view(
    model: Model,
    button: Entry,
    entries: Vec<Entry>,
    hidden: Signal<bool>,
) -> impl IntoView {
    // The button and the list point to each other by these.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = format!("menu-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let button_id = StoredValue::new(format!("{id}-button"));
    let list_id = StoredValue::new(format!("{id}-list"));

    let parts = Parts {
        button: NodeRef::new(),
        list: NodeRef::new(),
    };
    let root = NodeRef::<html::Div>::new();
    // The tests render to HTML without a browser: there is nothing to focus or click there.
    if cfg!(target_arch = "wasm32") {
        // Once the list is in the page.
        Effect::new(move |_| {
            if parts.list.get().is_some() {
                parts.focus_entry(0);
            }
        });
        // Also where the focus stays, as on the dimmed page behind a dialog.
        let outside = window_event_listener(ev::pointerdown, move |event| {
            close_outside(model, root, event.target());
        });
        on_cleanup(move || outside.remove());
    }

    move || {
        if hidden.get() {
            model.close();
            return None;
        }
        let button = button.clone();
        let entries = entries.clone();
        let list = move || {
            model.open.get().then(|| {
                let entries = entries
                    .iter()
                    .cloned()
                    .enumerate()
                    .map(|(at, entry)| {
                        view! {
                            <button
                                type="button"
                                class="menu-entry"
                                role="menuitem"
                                // Tab passes the entries: the arrow keys move between them.
                                tabindex="-1"
                                on:click=move |_| {
                                    parts.focus_button();
                                    model.choose(at);
                                }
                                on:keydown=move |event| parts.keydown(model, Some(at), event)
                            >
                                {content(entry)}
                            </button>
                        }
                    })
                    .collect_view();
                view! {
                    <div
                        class="menu-list"
                        role="menu"
                        // A list that scrolls would otherwise be a Tab stop.
                        tabindex="-1"
                        id=list_id.get_value()
                        aria-labelledby=button_id.get_value()
                        node_ref=parts.list
                    >
                        {entries}
                    </div>
                }
            })
        };
        Some(view! {
            <div
                class="menu"
                node_ref=root
                // While the list is open the focus stays where it is, so that the click can follow.
                on:mousedown=move |event: MouseEvent| {
                    if model.open.get_untracked() {
                        event.prevent_default();
                    }
                }
                on:focusout=move |event: FocusEvent| {
                    close_outside(model, root, event.related_target());
                }
            >
                <button
                    type="button"
                    class="menu-button"
                    id=button_id.get_value()
                    node_ref=parts.button
                    // It says that the button opens a menu.
                    aria-haspopup="true"
                    aria-expanded=move || model.open.get().to_string()
                    aria-controls=move || model.open.get().then(|| list_id.get_value())
                    on:click=move |_| {
                        model.toggle();
                        if !model.open.get_untracked() {
                            parts.focus_button();
                        }
                    }
                    on:keydown=move |event| parts.keydown(model, None, event)
                >
                    {content(button)}
                </button>
                {list}
            </div>
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::markup::attribute;
    use leptos::tachys::view::RenderHtml;

    const NAMES: [&str; 3] = ["Rename", "Copy", "Remove"];

    /// A menu with three entries under the button "Actions", with what its caller was told.
    fn menu(test: impl FnOnce(Model, RwSignal<Vec<usize>>)) {
        Owner::new().with(|| {
            let chosen = RwSignal::new(Vec::new());
            let model = Model {
                count: NAMES.len(),
                on_choose: Callback::new(move |at| chosen.update(|chosen| chosen.push(at))),
                open: RwSignal::new(false),
            };
            test(model, chosen);
        });
    }

    fn html(model: Model, hidden: bool) -> String {
        let entries = NAMES.map(Entry::new).to_vec();
        menu_view(model, Entry::new("Actions"), entries, hidden.into())
            .to_html()
            .replace("<!>", "")
    }

    /// The opening tags of the buttons: that of the menu, then those of the entries.
    fn buttons(html: &str) -> Vec<&str> {
        html.split("<button ")
            .skip(1)
            .map(|rest| rest.split_once('>').expect("the tag ends").0)
            .collect()
    }

    #[test]
    fn menu_closed_shows_a_button_that_says_so() {
        menu(|model, _| {
            let html = html(model, false);
            let [button] = buttons(&html)[..] else {
                panic!("{html}");
            };
            assert!(button.contains(r#"aria-haspopup="true""#), "{button}");
            assert!(button.contains(r#"aria-expanded="false""#), "{button}");
            assert!(!button.contains("aria-controls"), "{button}");
            assert!(html.contains(">Actions</span>"), "{html}");
            assert!(!html.contains(r#"role="menu"#), "{html}");
        });
    }

    #[test]
    fn menu_open_has_a_named_list_with_the_entries_in_order() {
        menu(|model, _| {
            model.toggle();
            let html = html(model, false);
            let buttons = buttons(&html);
            let (button, entries) = buttons.split_first().expect("the button");
            assert!(button.contains(r#"aria-expanded="true""#), "{button}");
            let (_, list) = html.split_once(r#"<div role="menu""#).expect("the list");
            let (list, _) = list.split_once('>').expect("the tag ends");
            assert!(list.contains(r#"class="menu-list""#), "{list}");
            assert_eq!(attribute(button, "aria-controls"), attribute(list, "id"));
            assert_eq!(attribute(list, "aria-labelledby"), attribute(button, "id"));
            assert_eq!(entries.len(), 3, "{html}");
            for entry in entries {
                assert!(entry.contains(r#"role="menuitem""#), "{entry}");
                assert!(entry.contains(r#"tabindex="-1""#), "{entry}");
            }
            let places: Vec<_> = NAMES.iter().map(|name| html.find(name)).collect();
            assert!(places.is_sorted() && places[0].is_some(), "{html}");
        });
    }

    #[test]
    fn menu_shows_the_second_line_and_silent_initials() {
        Owner::new().with(|| {
            let html = view! {
                <Menu
                    label="Ana Duarte"
                    second="Owner"
                    initials="AD"
                    entries=vec![]
                    on_choose=|_| {}
                />
            }
            .to_html()
            .replace("<!>", "");
            assert!(html.contains(">Ana Duarte</span>"), "{html}");
            assert!(html.contains(">Owner</span>"), "{html}");
            let (mark, _) = html.split_once(">AD</span>").expect("the initials");
            assert!(mark.contains(r#"aria-hidden="true""#), "{html}");
        });
        menu(|model, _| {
            model.toggle();
            let entry = Entry::new("Sam Okoro").second("Member").initials("SO");
            let html = menu_view(model, Entry::new("Actions"), vec![entry], false.into())
                .to_html()
                .replace("<!>", "");
            for text in ["Sam Okoro", "Member"] {
                assert!(html.contains(&format!(">{text}</span>")), "{html}");
            }
            let (mark, _) = html.split_once(">SO</span>").expect("the initials");
            assert!(mark.contains(r#"aria-hidden="true""#), "{html}");
        });
    }

    #[test]
    fn menu_button_opens_with_enter_space_and_arrow_down() {
        for key in ["Enter", " ", "ArrowDown"] {
            menu(|model, chosen| {
                assert_eq!(model.key(key, false, None), Step::Used, "{key}");
                assert!(model.open.get_untracked(), "{key}");
                assert!(chosen.get_untracked().is_empty());
            });
        }
        menu(|model, _| {
            for key in ["Escape", "Tab", "ArrowUp", "a"] {
                assert_eq!(model.key(key, false, None), Step::Ignored, "{key}");
                assert!(!model.open.get_untracked(), "{key}");
            }
        });
    }

    #[test]
    fn menu_held_enter_or_space_does_nothing() {
        menu(|model, _| {
            for key in ["Enter", " "] {
                assert_eq!(model.key(key, true, None), Step::Used);
                assert!(!model.open.get_untracked());
                model.open.set(true);
                assert_eq!(model.key(key, true, Some(0)), Step::Used);
                assert!(model.open.get_untracked());
                model.open.set(false);
            }
        });
    }

    #[test]
    fn menu_arrow_keys_go_round_and_home_and_end_go_to_the_ends() {
        menu(|model, _| {
            model.toggle();
            for (key, at, next) in [
                ("ArrowDown", 0, 1),
                ("ArrowDown", 2, 0),
                ("ArrowUp", 2, 1),
                ("ArrowUp", 0, 2),
                ("Home", 2, 0),
                ("End", 0, 2),
            ] {
                assert_eq!(model.key(key, false, Some(at)), Step::Entry(next), "{key}");
                assert!(model.open.get_untracked());
            }
        });
    }

    #[test]
    fn menu_escape_and_tab_close_and_run_nothing() {
        for (key, step) in [("Escape", Step::Back), ("Tab", Step::On)] {
            menu(|model, chosen| {
                model.toggle();
                assert_eq!(model.key(key, false, Some(1)), step, "{key}");
                assert!(!model.open.get_untracked(), "{key}");
                assert!(chosen.get_untracked().is_empty());
            });
        }
    }

    #[test]
    fn menu_entry_runs_once_and_the_menu_closes() {
        menu(|model, chosen| {
            model.toggle();
            // The browser makes the click that follows.
            for key in ["Enter", " "] {
                assert_eq!(model.key(key, false, Some(1)), Step::Ignored);
            }
            model.choose(1);
            model.choose(1);
            assert!(!model.open.get_untracked());
            assert_eq!(chosen.get_untracked(), [1]);
        });
    }

    #[test]
    fn menu_without_entries_does_not_open() {
        menu(|model, _| {
            let model = Model { count: 0, ..model };
            model.toggle();
            assert_eq!(model.key("Enter", false, None), Step::Ignored);
            assert!(!model.open.get_untracked());
        });
    }

    #[test]
    fn menu_taken_from_the_page_ignores_the_focus_that_leaves_it() {
        let owner = Owner::new();
        let (model, root) = owner.with(|| {
            let model = Model {
                count: 1,
                on_choose: Callback::new(|_| {}),
                open: RwSignal::new(true),
            };
            (model, NodeRef::<html::Div>::new())
        });
        owner.cleanup();
        close_outside(model, root, None);
    }

    #[test]
    fn hidden_menu_is_not_rendered() {
        menu(|model, _| {
            model.toggle();
            let html = html(model, true);
            for absent in ["<button", "<div", "Actions", "Rename"] {
                assert!(!html.contains(absent), "{html}");
            }
        });
    }
}
