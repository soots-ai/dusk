//! Tabs: a row of names, one of them selected. Its states are described in `docs/components.md`.

use leptos::{ev::KeyboardEvent, prelude::*, text_prop::TextProp};
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

/// One tab of the caller's.
#[derive(Clone)]
pub struct Tab {
    label: TextProp,
    count: Signal<Option<u32>>,
}

impl Tab {
    /// A tab with this visible text, which is also its accessible name.
    pub fn new(label: impl Into<TextProp>) -> Self {
        Self {
            label: label.into(),
            count: None.into(),
        }
    }

    /// Shows a number after the text: how much there is behind the tab.
    pub fn count(mut self, count: impl Into<Signal<Option<u32>>>) -> Self {
        self.count = count.into();
        self
    }
}

/// A row of tabs. The caller keeps which one is selected and shows what belongs to it.
#[component]
pub fn Tabs(
    /// The accessible name of the row.
    #[prop(into)]
    name: TextProp,
    /// The tabs, in their order.
    tabs: Vec<Tab>,
    /// The place of the selected tab, from 0.
    #[prop(into)]
    selected: Signal<usize>,
    /// Runs when the person chooses a tab, with its place.
    #[prop(into)]
    on_select: Callback<usize>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    move || {
        let name = name.clone();
        let count = tabs.len();
        (!hidden.get()).then(|| {
            let buttons = tabs
                .iter()
                .cloned()
                .enumerate()
                .map(|(at, tab)| {
                    // A place past the end stands for the last tab: one tab can always be reached.
                    let current = move || selected.get().min(count - 1) == at;
                    let Tab {
                        label,
                        count: number,
                    } = tab;
                    let spoken = label.clone();
                    view! {
                        <button
                            type="button"
                            class="tab"
                            role="tab"
                            // Without it the text and the count are read as one word.
                            aria-label=move || {
                                number.get().map(|number| format!("{} {number}", spoken.get()))
                            }
                            aria-selected=move || current().to_string()
                            tabindex=move || if current() { "0" } else { "-1" }
                            on:click=move |_| on_select.run(at)
                            on:keydown=move |event: KeyboardEvent| {
                                // With these the key is the browser's: Alt and an arrow goes back.
                                if event.alt_key() || event.ctrl_key() || event.meta_key() {
                                    return;
                                }
                                if let Some(next) = key_down(&event.key(), at, count, on_select) {
                                    event.prevent_default();
                                    focus_tab(&event, next);
                                }
                            }
                        >
                            {move || label.get()}
                            {move || {
                                number
                                    .get()
                                    .map(|number| view! { <span class="tab-count">{number}</span> })
                            }}
                        </button>
                    }
                })
                .collect_view();
            view! {
                <div class="tabs" role="tablist" aria-label=move || name.get()>
                    {buttons}
                </div>
            }
        })
    }
}

/// Handles a key on the tab at `at` of `count`: the arrow keys, Home and End select another tab.
/// Returns its place.
fn key_down(key: &str, at: usize, count: usize, on_select: Callback<usize>) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let next = match key {
        "ArrowRight" if at < last => at + 1,
        "ArrowRight" | "Home" => 0,
        "ArrowLeft" if at > 0 => at - 1,
        "ArrowLeft" | "End" => last,
        _ => return None,
    };
    on_select.run(next);
    Some(next)
}

/// Gives the focus to the tab at `place` in the row where the key was pressed.
fn focus_tab(event: &KeyboardEvent, place: usize) {
    let tab = event_target::<HtmlElement>(event)
        .parent_element()
        .and_then(|row| row.children().item(u32::try_from(place).ok()?))
        .and_then(|tab| tab.dyn_into::<HtmlElement>().ok());
    if let Some(tab) = tab {
        // Fails only for an element that cannot take the focus, which a button can.
        let _ = tab.focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    /// The HTML of the tabs "Open", with a count of 3, and "Closed", without one.
    fn render(selected: usize, hidden: bool) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! {
                <Tabs
                    name="Records"
                    tabs=vec![Tab::new("Open").count(Some(3)), Tab::new("Closed")]
                    selected=selected
                    on_select=|_| {}
                    hidden=hidden
                />
            }
            .to_html()
            .replace("<!>", "")
        })
    }

    /// Each tab as its opening tag and what stands inside it.
    fn tabs(html: &str) -> Vec<(&str, &str)> {
        html.split("<button ")
            .skip(1)
            .map(|rest| {
                let (tag, rest) = rest.split_once('>').expect("the tag ends");
                let (inner, _) = rest.split_once("</button>").expect("the tab ends");
                (tag, inner)
            })
            .collect()
    }

    /// For each tab, whether it is marked as selected and whether Tab reaches it.
    fn marks(html: &str) -> Vec<(bool, bool)> {
        tabs(html)
            .into_iter()
            .map(|(tag, _)| {
                (
                    tag.contains(r#"aria-selected="true""#),
                    tag.contains(r#"tabindex="0""#),
                )
            })
            .collect()
    }

    /// Where a key on the tab at `at` of three leads, and what the caller is told.
    fn press(key: &str, at: usize) -> (Option<usize>, Vec<usize>) {
        let owner = Owner::new();
        owner.with(|| {
            let told = RwSignal::new(Vec::new());
            let on_select = Callback::new(move |place| told.update(|told| told.push(place)));
            let next = key_down(key, at, 3, on_select);
            (next, told.get_untracked())
        })
    }

    #[test]
    fn tabs_are_a_named_list_with_the_callers_labels_and_counts() {
        let html = render(0, false);
        assert!(html.contains(r#"role="tablist""#), "{html}");
        assert!(html.contains(r#"aria-label="Records""#), "{html}");
        let tabs = tabs(&html);
        assert_eq!(tabs.len(), 2, "{html}");
        assert!(tabs.iter().all(|(tag, _)| tag.contains(r#"role="tab""#)));
        assert!(tabs[0].0.contains(r#"aria-label="Open 3""#), "{html}");
        assert!(!tabs[1].0.contains("aria-label"), "{html}");
        assert!(tabs[0].1.starts_with("Open<span"), "{html}");
        assert!(tabs[0].1.ends_with(">3</span>"), "{html}");
        assert_eq!(tabs[1].1, "Closed");
    }

    #[test]
    fn only_the_selected_tab_is_marked_and_reached_with_tab() {
        assert_eq!(marks(&render(0, false)), [(true, true), (false, false)]);
        assert_eq!(marks(&render(1, false)), [(false, false), (true, true)]);
        assert_eq!(marks(&render(7, false)), [(false, false), (true, true)]);
    }

    #[test]
    fn hidden_tabs_are_not_rendered() {
        let html = render(0, true);
        for absent in ["<div", "<button", "Records", "Open", "Closed"] {
            assert!(!html.contains(absent), "{html}");
        }
    }

    #[test]
    fn arrow_right_selects_the_next_tab_and_goes_round() {
        assert_eq!(press("ArrowRight", 0), (Some(1), vec![1]));
        assert_eq!(press("ArrowRight", 2), (Some(0), vec![0]));
    }

    #[test]
    fn arrow_left_selects_the_tab_before_and_goes_round() {
        assert_eq!(press("ArrowLeft", 2), (Some(1), vec![1]));
        assert_eq!(press("ArrowLeft", 0), (Some(2), vec![2]));
    }

    #[test]
    fn home_and_end_select_the_ends_and_other_keys_are_left_alone() {
        assert_eq!(press("Home", 2), (Some(0), vec![0]));
        assert_eq!(press("End", 0), (Some(2), vec![2]));
        for key in ["Enter", " ", "Tab", "ArrowDown", "a"] {
            assert_eq!(press(key, 1), (None, vec![]), "{key}");
        }
    }
}
