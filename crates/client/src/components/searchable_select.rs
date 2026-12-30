//! A searchable select: a field in which a person types to narrow a list of options and picks one.
//! Its states are described in `docs/components.md`.

use std::sync::atomic::{AtomicUsize, Ordering};

use leptos::{
    ev::{FocusEvent, KeyboardEvent, MouseEvent},
    prelude::*,
    text_prop::TextProp,
};
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, HtmlInputElement};

/// A field that picks one of the caller's options, narrowed by what is typed into it.
#[component]
pub fn SearchableSelect(
    /// The visible label, which is also the accessible name of the field and of the list.
    #[prop(into)]
    label: TextProp,
    /// The options, each a text of its own.
    #[prop(into)]
    options: Signal<Vec<String>>,
    /// The chosen option. The caller keeps it.
    #[prop(into)]
    value: Signal<Option<String>>,
    /// Runs once for each pick, with the picked option.
    #[prop(into)]
    on_pick: Callback<String>,
    /// Shown when no option matches, or there are none.
    #[prop(into)]
    empty_text: TextProp,
    /// Shown in place of the options while they are on their way.
    #[prop(into, optional)]
    loading: Signal<Option<String>>,
    /// Shown in place of the options when they could not be had.
    #[prop(into, optional)]
    error: Signal<Option<String>>,
    #[prop(into, optional)] readonly: Signal<bool>,
    #[prop(into, optional)] disabled: Signal<bool>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    let model = Model {
        options,
        value,
        on_pick,
        loading,
        error,
        readonly,
        disabled,
        open: RwSignal::new(false),
        typed: RwSignal::new(None),
        marked: RwSignal::new(None),
    };
    select_view(model, label, empty_text, hidden)
}

/// What the caller gave, and what the person has done with the select since.
#[derive(Clone, Copy)]
struct Model {
    options: Signal<Vec<String>>,
    value: Signal<Option<String>>,
    on_pick: Callback<String>,
    loading: Signal<Option<String>>,
    error: Signal<Option<String>>,
    readonly: Signal<bool>,
    disabled: Signal<bool>,
    open: RwSignal<bool>,
    /// What was typed since the list was last closed. Without it the field holds the choice.
    typed: RwSignal<Option<String>>,
    /// The place of the marked option among the shown ones.
    marked: RwSignal<Option<usize>>,
}

impl Model {
    /// Whether the choice cannot be changed.
    fn fixed(self) -> bool {
        self.readonly.get() || self.disabled.get()
    }

    fn is_open(self) -> bool {
        self.open.get() && !self.fixed()
    }

    /// The text in the field.
    fn text(self) -> String {
        let typed = self.typed.get().filter(|_| !self.fixed());
        typed.or_else(|| self.value.get()).unwrap_or_default()
    }

    /// The options that can be picked now, each with its place among all of the caller's.
    fn shown(self) -> Vec<(usize, String)> {
        if self.loading.read().is_some() || self.error.read().is_some() {
            return Vec::new();
        }
        matching(&self.options.read(), &self.typed.get().unwrap_or_default())
    }

    /// The place of the marked option among all of the caller's.
    fn active(self) -> Option<usize> {
        if !self.is_open() {
            return None;
        }
        let at = self.marked.get()?;
        self.shown().get(at).map(|(place, _)| *place)
    }

    /// Where the choice stands among the shown options.
    fn chosen(self) -> Option<usize> {
        let value = self.value.get()?;
        self.shown().iter().position(|(_, option)| *option == value)
    }

    /// Opens the list after a click. Says whether it did.
    fn click(self) -> bool {
        untrack(|| {
            if self.fixed() || self.open.get() {
                return false;
            }
            self.marked.set(self.chosen());
            self.open.set(true);
            true
        })
    }

    /// The person changed the text: the list opens with the options that contain it.
    fn type_text(self, text: String) {
        untrack(|| {
            if self.fixed() {
                return;
            }
            let searched = !text.is_empty();
            self.typed.set(Some(text));
            self.open.set(true);
            self.marked
                .set((searched && !self.shown().is_empty()).then_some(0));
        });
    }

    /// Picks the shown option at this place, closes the list and tells the caller.
    fn pick(self, at: usize) {
        let picked = untrack(|| {
            let option = self.shown().into_iter().nth(at);
            option.filter(|_| !self.fixed())
        });
        if let Some((_, option)) = picked {
            self.close();
            self.on_pick.run(option);
        }
    }

    /// Closes the list and forgets what was typed. The choice stays.
    fn close(self) {
        self.open.set(false);
        self.typed.set(None);
        self.marked.set(None);
    }

    /// Handles a key. Says whether the select used it: nothing else may then act on it.
    fn key(self, key: &str) -> bool {
        untrack(|| {
            if self.fixed() {
                return false;
            }
            let open = self.open.get();
            match key {
                "ArrowDown" | "ArrowUp" => {
                    let up = key == "ArrowUp";
                    let count = self.shown().len();
                    let marked = self.marked.get().filter(|at| *at < count);
                    let next = match marked {
                        Some(at) if open && up => Some(at.saturating_sub(1)),
                        Some(at) if open => Some((at + 1).min(count - 1)),
                        // From no mark: the choice when the list opens, otherwise an end.
                        _ => self
                            .chosen()
                            .filter(|_| !open)
                            .or_else(|| count.checked_sub(1).map(|last| if up { last } else { 0 })),
                    };
                    self.marked.set(next);
                    self.open.set(true);
                    true
                }
                "Enter" if open => {
                    if let Some(at) = self.marked.get() {
                        self.pick(at);
                    }
                    true
                }
                "Escape" if open => {
                    self.close();
                    true
                }
                _ => false,
            }
        })
    }
}

/// The options that contain the typed text, whatever the letter case.
fn matching(options: &[String], typed: &str) -> Vec<(usize, String)> {
    let typed = typed.to_lowercase();
    options
        .iter()
        .enumerate()
        .filter(|(_, option)| option.to_lowercase().contains(&typed))
        .map(|(place, option)| (place, option.clone()))
        .collect()
}

fn select_view(
    model: Model,
    label: TextProp,
    empty_text: TextProp,
    hidden: Signal<bool>,
) -> impl IntoView {
    // The label, the list and its options point to each other by these.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = StoredValue::new(format!(
        "searchable-select-{}",
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let part = move |name: &str| format!("{}-{name}", id.get_value());
    let option_id = move |place: usize| format!("{}-option-{place}", id.get_value());

    // The tests render to HTML without a browser: there is nothing to scroll there.
    if cfg!(target_arch = "wasm32") {
        Effect::new(move |_| {
            if let Some(place) = model.active() {
                let option = option_id(place);
                // Once the list is in the page.
                request_animation_frame(move || reveal(&option));
            }
        });
    }

    // A change opens or closes the list; what is in it follows on its own.
    let open = Memo::new(move |_| model.is_open());

    move || {
        let label = label.clone();
        let empty_text = empty_text.clone();
        (!hidden.get()).then(|| {
            let popup = move || {
                let state = model.loading.get().or_else(|| model.error.get());
                let shown = model.shown();
                if state.is_none() && !shown.is_empty() {
                    let options = shown
                        .into_iter()
                        .enumerate()
                        .map(|(at, (in_all, option))| {
                            view! {
                                <li
                                    class="select-option"
                                    role="option"
                                    id=option_id(in_all)
                                    aria-selected=move || {
                                        (model.marked.get() == Some(at)).to_string()
                                    }
                                    on:click=move |_| {
                                        model.pick(at);
                                        select_text(part("field"));
                                    }
                                >
                                    {option}
                                </li>
                            }
                        })
                        .collect_view();
                    view! {
                        <ul
                            class="select-popup"
                            role="listbox"
                            // A list that scrolls would otherwise be a Tab stop, which closes it on the way.
                            tabindex="-1"
                            id=part("list")
                            aria-labelledby=part("label")
                            // The field keeps the focus, so that the click can follow.
                            on:mousedown=|event: MouseEvent| event.prevent_default()
                        >
                            {options}
                        </ul>
                    }
                    .into_any()
                } else {
                    let empty_text = empty_text.clone();
                    view! {
                        <p
                            class="select-popup state"
                            role="status"
                            tabindex="-1"
                            on:mousedown=|event: MouseEvent| event.prevent_default()
                        >
                            {state.map_or_else(
                                || empty_text.get().into_any(),
                                IntoAny::into_any,
                            )}
                        </p>
                    }
                    .into_any()
                }
            };
            view! {
                <div class="field select">
                    <label class="field-label" id=part("label") for=part("field")>
                        {move || label.get()}
                    </label>
                    <div
                        class="field-box"
                        aria-busy=move || model.loading.read().is_some().then_some("true")
                    >
                        <input
                            type="text"
                            class="field-input"
                            role="combobox"
                            id=part("field")
                            autocomplete="off"
                            spellcheck="false"
                            aria-autocomplete="list"
                            aria-expanded=move || model.is_open().to_string()
                            aria-controls=move || {
                                (model.is_open() && !model.shown().is_empty()).then(|| part("list"))
                            }
                            aria-activedescendant=move || model.active().map(option_id)
                            value=untrack(|| model.text())
                            prop:value=move || model.text()
                            readonly=move || model.readonly.get()
                            disabled=move || model.disabled.get()
                            on:input=move |event| model.type_text(event_target_value(&event))
                            on:keydown=move |event: KeyboardEvent| {
                                if event.is_composing() {
                                    return;
                                }
                                let enter = event.key() == "Enter";
                                // A held Enter must not go on to submit a form after the pick.
                                if (enter && event.repeat()) || model.key(&event.key()) {
                                    event.prevent_default();
                                    event.stop_propagation();
                                    if enter {
                                        select_text(part("field"));
                                    }
                                }
                            }
                            on:click=move |event: MouseEvent| {
                                if model.click() {
                                    event_target::<HtmlInputElement>(&event).select();
                                }
                            }
                            on:blur=move |_: FocusEvent| model.close()
                        />
                    </div>
                    {move || open.get().then(|| popup.clone())}
                </div>
            }
        })
    }
}

/// Selects the text of the field, if it has the focus, so that typing starts a new search.
fn select_text(field: String) {
    // Once the new choice is in the field.
    request_animation_frame(move || {
        let focused = document()
            .active_element()
            .filter(|element| element.id() == field);
        if let Some(input) = focused.and_then(|element| element.dyn_into::<HtmlInputElement>().ok())
        {
            input.select();
        }
    });
}

/// Scrolls the list, if needed, so that the option with this id can be seen.
fn reveal(option: &str) {
    let Some(option) = document()
        .get_element_by_id(option)
        .and_then(|element| element.dyn_into::<HtmlElement>().ok())
    else {
        return;
    };
    let Some(list) = option.parent_element() else {
        return;
    };
    let top = option.offset_top();
    let bottom = top + option.offset_height();
    if top < list.scroll_top() {
        list.set_scroll_top(top);
    } else if bottom > list.scroll_top() + list.client_height() {
        list.set_scroll_top(bottom - list.client_height());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    // In two parts, so that renaming the attribute in this file cannot rename what is expected.
    const ACTIVE: &str = concat!("aria-", "activedescendant");

    const PEOPLE: [&str; 5] = [
        "Ana Duarte",
        "Banu Kaya",
        "Joana Prins",
        "Émile Roy",
        "Sam Okoro",
    ];

    #[derive(Default)]
    struct State {
        no_options: bool,
        value: Option<&'static str>,
        loading: Option<&'static str>,
        error: Option<&'static str>,
        readonly: bool,
        disabled: bool,
        hidden: bool,
    }

    /// A select labelled "Owner" in one state, with what its caller was told.
    struct Select {
        model: Model,
        picked: RwSignal<Vec<String>>,
        hidden: bool,
    }

    impl Select {
        fn html(&self) -> String {
            select_view(
                self.model,
                "Owner".into(),
                "Nobody found".into(),
                self.hidden.into(),
            )
            .to_html()
            .replace("<!>", "")
        }

        fn press(&self, keys: &[&str]) {
            for key in keys {
                self.model.key(key);
            }
        }

        fn picked(&self) -> Vec<String> {
            self.picked.get_untracked()
        }

        fn text(&self) -> String {
            untrack(|| self.model.text())
        }

        /// The texts of the options in the list.
        fn options(&self) -> Vec<String> {
            let html = self.html();
            html.split("<li ")
                .skip(1)
                .map(|rest| {
                    let (_, rest) = rest.split_once('>').expect("the tag ends");
                    let (text, _) = rest.split_once("</li>").expect("it ends");
                    text.to_string()
                })
                .collect()
        }

        /// The text of the marked option: the one that the field points to.
        fn marked(&self) -> Option<String> {
            let html = self.html();
            let id = attribute(tag(&html, "input"), ACTIVE)?.to_string();
            let option = &html[html
                .find(&format!("id=\"{id}\""))
                .unwrap_or_else(|| panic!("no option {id} in {html}"))..];
            let (tag, rest) = option.split_once('>').expect("the tag ends");
            assert!(tag.contains(r#"aria-selected="true""#), "{html}");
            assert_eq!(html.matches(r#"aria-selected="true""#).count(), 1, "{html}");
            rest.split_once("</li>").map(|(text, _)| text.to_string())
        }
    }

    /// Runs `test` on a select whose caller keeps each picked option as the choice.
    fn select(state: State, test: impl FnOnce(Select)) {
        let owner = Owner::new();
        owner.with(|| {
            let value = RwSignal::new(state.value.map(String::from));
            let picked = RwSignal::new(Vec::new());
            let options: Vec<String> = if state.no_options {
                Vec::new()
            } else {
                PEOPLE.map(String::from).to_vec()
            };
            let model = Model {
                options: Signal::stored(options),
                value: value.into(),
                on_pick: Callback::new(move |option: String| {
                    value.set(Some(option.clone()));
                    picked.update(|picked| picked.push(option));
                }),
                loading: Signal::stored(state.loading.map(String::from)),
                error: Signal::stored(state.error.map(String::from)),
                readonly: state.readonly.into(),
                disabled: state.disabled.into(),
                open: RwSignal::new(false),
                typed: RwSignal::new(None),
                marked: RwSignal::new(None),
            };
            test(Select {
                model,
                picked,
                hidden: state.hidden,
            });
        });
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

    /// The HTML of the component as a caller writes it, with its list closed.
    fn component(state: State) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! {
                <SearchableSelect
                    label="Owner"
                    options=PEOPLE.map(String::from).to_vec()
                    value=state.value.map(String::from)
                    on_pick=|_: String| {}
                    empty_text="Nobody found"
                    loading=state.loading.map(String::from)
                    error=state.error.map(String::from)
                    readonly=state.readonly
                    disabled=state.disabled
                    hidden=state.hidden
                />
            }
            .to_html()
            .replace("<!>", "")
        })
    }

    #[test]
    fn searchable_select_component_shows_the_state_its_caller_gives() {
        let chosen = || State {
            value: Some("Sam Okoro"),
            ..State::default()
        };
        let html = component(chosen());
        let input = tag(&html, "input");
        assert_eq!(attribute(input, "value"), Some("Sam Okoro"));
        assert!(!has(input, "readonly"), "{input}");
        assert!(!has(input, "disabled"), "{input}");
        assert!(!html.contains("aria-busy"), "{html}");

        let html = component(State {
            readonly: true,
            ..chosen()
        });
        assert!(has(tag(&html, "input"), "readonly"), "{html}");

        let html = component(State {
            disabled: true,
            ..chosen()
        });
        assert!(has(tag(&html, "input"), "disabled"), "{html}");

        let html = component(State {
            loading: Some("Fetching people"),
            ..chosen()
        });
        assert!(html.contains(r#"aria-busy="true""#), "{html}");

        let html = component(State {
            hidden: true,
            ..chosen()
        });
        for absent in ["<input", "<label", "Owner", "Sam Okoro"] {
            assert!(!html.contains(absent), "{html}");
        }
    }

    #[test]
    fn searchable_select_closed_shows_the_choice_under_the_callers_label() {
        let state = State {
            value: Some("Banu Kaya"),
            ..State::default()
        };
        select(state, |select| {
            let html = select.html();
            let input = tag(&html, "input");
            assert_eq!(attribute(input, "role"), Some("combobox"));
            assert_eq!(attribute(input, "value"), Some("Banu Kaya"));
            assert_eq!(attribute(input, "aria-expanded"), Some("false"));
            assert_eq!(
                attribute(tag(&html, "label"), "for"),
                attribute(input, "id")
            );
            assert!(html.contains(">Owner</label>"), "{html}");
            for name in [ACTIVE, "aria-controls", "readonly", "disabled"] {
                assert!(!has(input, name), "{name} in {input}");
            }
            for absent in ["<ul", "<li", "aria-busy", "Nobody found"] {
                assert!(!html.contains(absent), "{html}");
            }
        });
    }

    #[test]
    fn searchable_select_open_names_its_list_and_shows_the_options_in_order() {
        select(State::default(), |select| {
            select.press(&["ArrowDown"]);
            let html = select.html();
            let input = tag(&html, "input");
            let list = tag(&html, "ul");
            assert_eq!(attribute(input, "aria-expanded"), Some("true"));
            assert_eq!(attribute(list, "role"), Some("listbox"));
            assert_eq!(attribute(list, "tabindex"), Some("-1"));
            assert_eq!(attribute(input, "aria-controls"), attribute(list, "id"));
            assert_eq!(
                attribute(list, "aria-labelledby"),
                attribute(tag(&html, "label"), "id")
            );
            assert_eq!(html.matches(r#"role="option""#).count(), 5, "{html}");
            assert_eq!(select.options(), PEOPLE);
        });
    }

    #[test]
    fn searchable_select_typing_narrows_the_options_whatever_the_letter_case() {
        select(State::default(), |select| {
            for (typed, shown) in [
                ("ANA", vec!["Ana Duarte", "Joana Prins"]),
                ("émILE", vec!["Émile Roy"]),
                ("u k", vec!["Banu Kaya"]),
                ("a k", vec![]),
                ("", PEOPLE.to_vec()),
            ] {
                select.model.type_text(typed.to_string());
                assert_eq!(select.options(), shown, "{typed}");
                assert_eq!(select.text(), typed);
            }
        });
    }

    #[test]
    fn searchable_select_with_no_match_shows_the_callers_empty_text() {
        for (no_options, typed) in [(false, "qqqq"), (true, "")] {
            let state = State {
                no_options,
                ..State::default()
            };
            select(state, |select| {
                select.model.type_text(typed.to_string());
                select.press(&["ArrowDown", "Enter"]);
                let html = select.html();
                assert!(html.contains(">Nobody found</p>"), "{html}");
                assert!(!html.contains("<li"), "{html}");
                assert!(!has(tag(&html, "input"), ACTIVE), "{html}");
                assert!(select.picked().is_empty());
            });
        }
    }

    #[test]
    fn searchable_select_loading_and_error_show_the_callers_text_and_no_option() {
        for (loading, error, text) in [
            (Some("Fetching people"), None, "Fetching people"),
            (None, Some("No people to be had"), "No people to be had"),
        ] {
            let state = State {
                loading,
                error,
                ..State::default()
            };
            select(state, |select| {
                select.press(&["ArrowDown", "Enter"]);
                let html = select.html();
                assert!(html.contains(&format!(">{text}</p>")), "{html}");
                assert!(!html.contains("<li"), "{html}");
                assert!(!html.contains("Nobody found"), "{html}");
                assert_eq!(
                    html.contains(r#"aria-busy="true""#),
                    loading.is_some(),
                    "{html}"
                );
                assert!(select.picked().is_empty());
            });
        }
    }

    #[test]
    fn searchable_select_read_only_and_disabled_cannot_change_the_choice() {
        for (readonly, disabled) in [(true, false), (false, true)] {
            let state = State {
                value: Some("Sam Okoro"),
                readonly,
                disabled,
                ..State::default()
            };
            select(state, |select| {
                select.press(&["ArrowDown", "ArrowUp", "Enter"]);
                assert!(!select.model.click());
                select.model.type_text("a".to_string());
                // Also a list that was open before the state came.
                select.model.open.set(true);
                select.model.pick(0);

                let html = select.html();
                let input = tag(&html, "input");
                assert_eq!(has(input, "readonly"), readonly, "{input}");
                assert_eq!(has(input, "disabled"), disabled, "{input}");
                assert_eq!(attribute(input, "value"), Some("Sam Okoro"));
                assert_eq!(attribute(input, "aria-expanded"), Some("false"));
                assert!(!html.contains("<ul"), "{html}");
                assert!(select.picked().is_empty());
            });
        }
    }

    #[test]
    fn searchable_select_hidden_is_not_rendered() {
        let state = State {
            value: Some("Sam Okoro"),
            hidden: true,
            ..State::default()
        };
        select(state, |select| {
            let html = select.html();
            for absent in ["<input", "<label", "combobox", "Owner", "Sam Okoro"] {
                assert!(!html.contains(absent), "{html}");
            }
        });
    }

    #[test]
    fn searchable_select_arrow_keys_open_the_list_and_move_the_mark() {
        select(State::default(), |select| {
            for (key, marked) in [
                ("ArrowDown", "Ana Duarte"),
                ("ArrowDown", "Banu Kaya"),
                ("ArrowUp", "Ana Duarte"),
                ("ArrowUp", "Ana Duarte"),
            ] {
                select.press(&[key]);
                assert_eq!(select.marked().as_deref(), Some(marked), "{key}");
            }
            select.press(&["ArrowDown"; 9]);
            assert_eq!(select.marked().as_deref(), Some("Sam Okoro"));
        });
        select(State::default(), |select| {
            select.press(&["ArrowUp"]);
            assert_eq!(select.marked().as_deref(), Some("Sam Okoro"));
        });
        let state = State {
            value: Some("Joana Prins"),
            ..State::default()
        };
        select(state, |select| {
            select.press(&["ArrowDown"]);
            assert_eq!(select.marked().as_deref(), Some("Joana Prins"));
        });
    }

    #[test]
    fn searchable_select_enter_picks_the_marked_option_and_tells_the_caller_once() {
        select(State::default(), |select| {
            select.model.type_text("ana".to_string());
            select.press(&["ArrowDown"]);
            assert_eq!(select.marked().as_deref(), Some("Joana Prins"));
            assert!(select.model.key("Enter"));
            assert_eq!(select.picked(), ["Joana Prins"]);
            assert_eq!(select.text(), "Joana Prins");
            assert!(!select.html().contains("<ul"));
            // The list is closed, so Enter is for the form again.
            assert!(!select.model.key("Enter"));
            assert_eq!(select.picked().len(), 1);
            select.press(&["ArrowDown"]);
            assert_eq!(select.options(), PEOPLE);
        });
    }

    #[test]
    fn searchable_select_escape_closes_the_list_and_keeps_the_choice() {
        let state = State {
            value: Some("Banu Kaya"),
            ..State::default()
        };
        select(state, |select| {
            // With the list closed the key is left to what surrounds the select.
            assert!(!select.model.key("Escape"));
            select.model.type_text("sam".to_string());
            select.press(&["ArrowDown"]);
            assert!(select.model.key("Escape"));
            let html = select.html();
            assert!(!html.contains("<ul"), "{html}");
            assert_eq!(
                attribute(tag(&html, "input"), "aria-expanded"),
                Some("false")
            );
            assert_eq!(select.text(), "Banu Kaya");
            assert!(select.picked().is_empty());
        });
    }

    #[test]
    fn searchable_select_click_opens_the_list_and_picks() {
        select(State::default(), |select| {
            assert!(select.model.click());
            assert_eq!(select.options(), PEOPLE);
            select.model.pick(4);
            assert_eq!(select.picked(), ["Sam Okoro"]);
            assert!(!select.html().contains("<ul"));
        });
    }
}
