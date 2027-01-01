//! A table: column headings and rows, which can be sorted and searched when the caller asks. Its
//! states are described in `docs/components.md`.

use std::cmp::Ordering;

use leptos::{ev::MouseEvent, prelude::*, text_prop::TextProp};
use wasm_bindgen::JsCast;
use web_sys::Element;

/// What one cell says, for sorting and searching.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Sorts regardless of letter case.
    // No screen sorts or searches yet, so none makes a value.
    #[allow(dead_code)]
    Text(String),
    /// Sorts as a number. The search looks at its plain form, such as `10` or `2.5`.
    #[allow(dead_code)]
    Number(f64),
}

impl Value {
    fn contains(&self, lowercase: &str) -> bool {
        match self {
            Self::Text(text) => text.to_lowercase().contains(lowercase),
            Self::Number(number) => number.to_string().contains(lowercase),
        }
    }

    /// Numbers go before texts, when a column holds both.
    fn compare(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a.total_cmp(b),
            (Self::Text(a), Self::Text(b)) => a.to_lowercase().cmp(&b.to_lowercase()),
            (Self::Number(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Number(_)) => Ordering::Greater,
        }
    }
}

/// Which way the rows are sorted. A name in lower case is the value of `aria-sort`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Direction {
    Ascending,
    Descending,
}

/// The column the rows are sorted by, and which way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sort {
    /// The place of the column, from 0.
    pub column: usize,
    pub direction: Direction,
}

/// The texts of the search field of a table.
#[derive(Clone)]
pub struct Search {
    label: TextProp,
    placeholder: TextProp,
    no_match: TextProp,
}

impl Search {
    /// `label` is the accessible name of the field, `placeholder` what it shows while it is empty
    /// and `no_match` what the table says when no row matches.
    // No screen searches a table yet.
    #[cfg(any(feature = "gallery", test))]
    pub fn new(
        label: impl Into<TextProp>,
        placeholder: impl Into<TextProp>,
        no_match: impl Into<TextProp>,
    ) -> Self {
        Self {
            label: label.into(),
            placeholder: placeholder.into(),
            no_match: no_match.into(),
        }
    }
}

/// A table that scrolls within itself when it is wider than the space it has.
///
/// While `loading` or `error` holds a text, and when there are no rows, a text stands in place of
/// the rows. Loading goes before the error, the error before `empty_text`, and that before the
/// text for a search that matches no row.
#[component]
pub fn Table(
    /// The accessible name.
    #[prop(into)]
    name: TextProp,
    /// The column headings.
    columns: Vec<TextProp>,
    /// The cells of each row, one for each column. A cell can hold another component.
    #[prop(into)]
    rows: Signal<Vec<Vec<ViewFn>>>,
    /// Shown when there are no rows.
    #[prop(into)]
    empty_text: TextProp,
    /// The rows are on their way: the text that says so.
    #[prop(into, optional)]
    loading: Signal<Option<String>>,
    /// The rows could not be had: the text that says so.
    #[prop(into, optional)]
    error: Signal<Option<String>>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
    /// The places of the columns, from 0, whose heading sorts.
    #[prop(optional)]
    sortable: Vec<usize>,
    /// A search field above the table.
    #[prop(optional)]
    search: Option<Search>,
    /// What each cell says, for sorting and searching: in the order of `rows`.
    #[prop(into, optional)]
    values: Signal<Vec<Vec<Value>>>,
    /// How the rows are sorted. Given by a caller that wants to set or read it.
    #[prop(optional)]
    sorted: RwSignal<Option<Sort>>,
    /// The text in the search field. Given by a caller that wants to set or read it.
    #[prop(optional)]
    query: RwSignal<String>,
    /// Runs with the place of a row, in `rows`, that is clicked beside its controls. A cell
    /// holds a control that does the same for the keyboard.
    #[prop(optional)]
    on_row_press: Option<Callback<usize>>,
) -> impl IntoView {
    let searches = search.is_some();
    // Only a table that asks for sorting or searching differs from a plain one.
    let asks = searches || !sortable.is_empty();
    let no_match = search.as_ref().map(|search| search.no_match.clone());

    let columns_that_sort = sortable.clone();
    // The places of the rows to show, or the text that stands in place of them. One memo: a
    // body that read two, one made from the other, would miss changes.
    let content = Memo::new(move |_| {
        if let Some(text) = loading.get().or_else(|| error.get()) {
            return Err(text);
        }
        let query = if searches { query.get() } else { String::new() };
        let sort = sorted
            .get()
            .filter(|sort| columns_that_sort.contains(&sort.column));
        let count = rows.read().len();
        if count == 0 {
            return Err(empty_text.get().to_string());
        }
        let shown = values.with(|values| shown_rows(count, values, &query, sort));
        match &no_match {
            Some(no_match) if shown.is_empty() => Err(no_match.get().to_string()),
            _ => Ok(shown),
        }
    });

    move || {
        let name = name.clone();
        let table_name = name.clone();
        let headings = columns
            .iter()
            .cloned()
            .enumerate()
            .map(|(at, heading)| {
                if sortable.contains(&at) {
                    sort_heading(at, heading, sorted).into_any()
                } else {
                    view! { <th scope="col">{move || heading.get()}</th> }.into_any()
                }
            })
            .collect_view();
        (!hidden.get()).then(|| {
            let table = view! {
                // Focusable, so that the arrow keys can scroll it.
                <div
                    class="table-scroll"
                    tabindex="0"
                    role="group"
                    aria-label=move || name.get()
                >
                    <table
                        class="table"
                        data-controls=asks.then_some("")
                        aria-label=move || table_name.get()
                        aria-busy=move || loading.read().is_some().then_some("true")
                    >
                        <thead>
                            <tr>{headings}</tr>
                        </thead>
                        <tbody>
                            {move || content.with(|content| {
                                content
                                    .as_ref()
                                    .ok()
                                    .map(|places| body_rows(rows, places, on_row_press))
                            })}
                        </tbody>
                    </table>
                </div>
                {move || {
                    content.get().err().map(|text| view! { <p class="state">{text}</p> })
                }}
            };
            match search.clone() {
                // Together, so that the field keeps its distance wherever the table stands.
                Some(search) => view! {
                    <div class="table-searched">
                        <SearchField
                            label=search.label
                            placeholder=search.placeholder
                            value=query
                            on_input=move |text| query.set(text)
                        />
                        {table}
                    </div>
                }
                .into_any(),
                None => table.into_any(),
            }
        })
    }
}

/// A field to search a table with. A table with a search has one; a caller that does the search
/// itself puts one where it wants it.
#[component]
pub fn SearchField(
    /// The accessible name.
    #[prop(into)]
    label: TextProp,
    /// Shown while the field is empty.
    #[prop(into)]
    placeholder: TextProp,
    /// The text in the field. The caller keeps it.
    #[prop(into)]
    value: Signal<String>,
    /// Runs with the whole text after each change the person makes.
    #[prop(into)]
    on_input: Callback<String>,
) -> impl IntoView {
    view! {
        <input
            type="search"
            class="field-input table-search"
            autocomplete="off"
            aria-label=move || label.get()
            placeholder=move || placeholder.get()
            value=value.get_untracked()
            prop:value=move || value.get()
            on:input=move |event| on_input.run(event_target_value(&event))
        />
    }
}

/// The heading of a column that sorts: a button with a mark that says how.
fn sort_heading(at: usize, heading: TextProp, sorted: RwSignal<Option<Sort>>) -> impl IntoView {
    // Whether the rows are sorted by this column, and then whether descending.
    let direction = move || {
        sorted
            .get()
            .filter(|sort| sort.column == at)
            .map(|sort| sort.direction)
    };
    view! {
        <th
            scope="col"
            aria-sort=move || direction().map(|way| format!("{way:?}").to_ascii_lowercase())
        >
            <button
                type="button"
                class="thsort"
                on:click=move |_| sorted.update(|sort| *sort = Some(next_sort(*sort, at)))
            >
                {move || heading.get()}
                <span aria-hidden="true">
                    {move || match direction() {
                        None => "↕",
                        Some(Direction::Ascending) => "↑",
                        Some(Direction::Descending) => "↓",
                    }}
                </span>
            </button>
        </th>
    }
}

/// The order after the heading of `column` is activated: ascending, or descending when the rows
/// are already sorted ascending by it.
fn next_sort(now: Option<Sort>, column: usize) -> Sort {
    let ascending = Sort {
        column,
        direction: Direction::Ascending,
    };
    if now == Some(ascending) {
        Sort {
            direction: Direction::Descending,
            ..ascending
        }
    } else {
        ascending
    }
}

/// The places of the rows to show, out of `count`: those in which some cell contains `query`, in
/// the order of `sort`. Rows with equal values keep the caller's order, also when descending.
fn shown_rows(count: usize, values: &[Vec<Value>], query: &str, sort: Option<Sort>) -> Vec<usize> {
    let query = query.to_lowercase();
    let mut places: Vec<usize> = (0..count)
        .filter(|&at| {
            query.is_empty()
                || values
                    .get(at)
                    .is_some_and(|row| row.iter().any(|value| value.contains(&query)))
        })
        .collect();
    if let Some(Sort { column, direction }) = sort {
        let value = |at: usize| values.get(at).and_then(|row| row.get(column));
        places.sort_by(|&a, &b| {
            let order = match (value(a), value(b)) {
                (Some(a), Some(b)) => a.compare(b),
                (a, b) => a.is_some().cmp(&b.is_some()),
            };
            if direction == Direction::Descending {
                order.reverse()
            } else {
                order
            }
        });
    }
    places
}

fn body_rows(
    rows: Signal<Vec<Vec<ViewFn>>>,
    places: &[usize],
    on_row_press: Option<Callback<usize>>,
) -> impl IntoView {
    let rows = rows.get();
    places
        .iter()
        .filter_map(|&at| Some((at, rows.get(at)?)))
        .map(|(at, cells)| {
            let cells = cells
                .iter()
                .map(|cell| view! { <td>{cell.run()}</td> })
                .collect_view();
            match on_row_press {
                Some(press) => view! {
                    <tr
                        data-opens=""
                        on:click=move |event| {
                            if !on_control(&event) {
                                press.run(at);
                            }
                        }
                    >
                        {cells}
                    </tr>
                }
                .into_any(),
                None => view! { <tr>{cells}</tr> }.into_any(),
            }
        })
        .collect_view()
}

/// Whether the click was on something that does its own work.
fn on_control(event: &MouseEvent) -> bool {
    event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .is_some_and(|target| {
            // A control, or what it holds.
            target
                .matches("a, a *, button, button *, input, select, textarea, label, label *")
                .unwrap_or(false)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    /// Two rows of two cells: "R1" "Open" and "R2" "Closed".
    fn two_rows() -> Vec<Vec<ViewFn>> {
        [["R1", "Open"], ["R2", "Closed"]]
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|text| ViewFn::from(move || text))
                    .collect()
            })
            .collect()
    }

    /// The HTML of a table named "Risks", with the columns "Code" and "State".
    fn render(
        rows: Vec<Vec<ViewFn>>,
        loading: Option<&str>,
        error: Option<&str>,
        hidden: bool,
    ) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! {
                <Table
                    name="Risks"
                    columns=vec!["Code".into(), "State".into()]
                    rows=rows
                    empty_text="No risks"
                    loading=loading.map(String::from)
                    error=error.map(String::from)
                    hidden=hidden
                />
            }
            .to_html()
            .replace("<!>", "")
        })
    }

    /// What is between `<tbody>` and `</tbody>`.
    fn body(html: &str) -> &str {
        let (_, rest) = html.split_once("<tbody>").expect("a table body");
        rest.split_once("</tbody>").expect("the body ends").0
    }

    /// Checks the name and the headings, and that `text` stands in place of the rows.
    fn shows_instead_of_rows(html: &str, text: &str) {
        assert!(html.contains(r#"aria-label="Risks""#), "{html}");
        assert_eq!(html.matches(r#"<th scope="col""#).count(), 2, "{html}");
        assert!(!body(html).contains("<tr"), "{html}");
        assert!(html.contains(&format!(">{text}</p>")), "{html}");
    }

    #[test]
    fn table_shows_the_callers_headings_and_rows_under_its_name() {
        let html = render(two_rows(), None, None, false);
        let (_, table) = html.split_once("<table").expect("a table");
        let (tag, _) = table.split_once('>').expect("the tag ends");
        assert!(tag.contains(r#"aria-label="Risks""#), "{tag}");
        for heading in [">Code</th>", ">State</th>"] {
            assert!(html.contains(heading), "{html}");
        }
        assert_eq!(
            body(&html),
            "<tr><td>R1</td><td>Open</td></tr><tr><td>R2</td><td>Closed</td></tr>"
        );
        assert!(!html.contains("No risks"), "{html}");
        assert!(!html.contains("aria-busy"), "{html}");
    }

    #[test]
    fn table_without_rows_shows_the_callers_empty_text() {
        let html = render(Vec::new(), None, None, false);
        shows_instead_of_rows(&html, "No risks");
        assert!(!html.contains("aria-busy"), "{html}");
    }

    #[test]
    fn loading_table_shows_the_callers_loading_text_and_says_it_is_busy() {
        let html = render(two_rows(), Some("Loading"), None, false);
        shows_instead_of_rows(&html, "Loading");
        assert!(html.contains(r#"aria-busy="true""#), "{html}");
    }

    #[test]
    fn failed_table_shows_the_callers_error_text() {
        let html = render(two_rows(), None, Some("Not available"), false);
        shows_instead_of_rows(&html, "Not available");
        assert!(!html.contains("aria-busy"), "{html}");
    }

    #[test]
    fn table_scrolls_in_a_named_element_that_tab_reaches() {
        let html = render(two_rows(), None, None, false);
        let (tag, inside) = html.split_once('>').expect("the tag ends");
        assert!(tag.contains(r#"class="table-scroll""#), "{tag}");
        assert!(tag.contains(r#"tabindex="0""#), "{tag}");
        assert!(tag.contains(r#"aria-label="Risks""#), "{tag}");
        assert!(inside.starts_with("<table"), "{inside}");
    }

    #[test]
    fn hidden_table_is_not_rendered() {
        let html = render(two_rows(), None, None, true);
        for absent in ["<div", "<table", "Risks", "Code", "R1"] {
            assert!(!html.contains(absent), "{html}");
        }
    }

    /// Rows of a name, a number of systems and a status, in the caller's order.
    const SUPPLIERS: [(&str, u8, &str); 5] = [
        ("Delta", 10, "Approved"),
        ("beta", 2, "Approved"),
        ("Cedar", 10, "Hosting review"),
        ("acme", 9, "On trial"),
        ("Beta", 100, "On trial"),
    ];
    fn sort(column: usize, descending: bool) -> Sort {
        let direction = if descending {
            Direction::Descending
        } else {
            Direction::Ascending
        };
        Sort { column, direction }
    }

    /// The HTML of a table of [`SUPPLIERS`] in which the first two columns sort and a search
    /// field stands above, after sorting and typing as given.
    fn render_suppliers(
        count: usize,
        sorted: Option<(usize, bool)>,
        query: &str,
        hidden: bool,
    ) -> String {
        let owner = Owner::new();
        owner.with(|| {
            let suppliers = SUPPLIERS.into_iter().take(count);
            let rows: Vec<Vec<ViewFn>> = suppliers
                .clone()
                .map(|(name, systems, status)| {
                    [name.to_string(), systems.to_string(), status.to_string()]
                        .into_iter()
                        .map(|text| ViewFn::from(move || text.clone()))
                        .collect()
                })
                .collect();
            let values: Vec<Vec<Value>> = suppliers
                .map(|(name, systems, status)| {
                    vec![
                        Value::Text(name.into()),
                        Value::Number(systems.into()),
                        Value::Text(status.into()),
                    ]
                })
                .collect();
            let sorted = sorted.map(|(column, descending)| sort(column, descending));
            view! {
                <Table
                    name="Suppliers"
                    columns=vec!["Supplier".into(), "Systems".into(), "Status".into()]
                    rows=rows
                    empty_text="No suppliers"
                    sortable=vec![0, 1]
                    search=Search::new("Search suppliers", "Search", "Nothing matches")
                    values=values
                    sorted=RwSignal::new(sorted)
                    query=RwSignal::new(query.to_string())
                    hidden=hidden
                />
            }
            .to_html()
            .replace("<!>", "")
        })
    }

    /// The first cell of each row, in the order shown.
    fn names(html: &str) -> Vec<&str> {
        body(html)
            .split("<tr><td>")
            .skip(1)
            .map(|row| row.split_once("</td>").expect("the cell ends").0)
            .collect()
    }

    /// The opening tag of each column heading and what stands inside it.
    fn headings(html: &str) -> Vec<(&str, &str)> {
        html.split(r#"<th scope="col""#)
            .skip(1)
            .map(|rest| {
                let (tag, rest) = rest.split_once('>').expect("the tag ends");
                let (inner, _) = rest.split_once("</th>").expect("the heading ends");
                (tag, inner)
            })
            .collect()
    }

    /// What `sorted` shows: the names, and the mark and `aria-sort` of each heading that sorts.
    fn assert_sorted(sorted: Option<(usize, bool)>, expected: [&str; 5]) {
        let html = render_suppliers(5, sorted, "", false);
        assert_eq!(names(&html), expected, "{sorted:?}");
        let headings = headings(&html);
        assert_eq!(headings.len(), 3, "{html}");
        for (at, (tag, inner)) in headings.iter().take(2).enumerate() {
            let (mark, aria) = match sorted {
                Some((column, false)) if column == at => ("↑", Some("ascending")),
                Some((column, true)) if column == at => ("↓", Some("descending")),
                _ => ("↕", None),
            };
            assert!(inner.starts_with("<button"), "{inner}");
            assert!(inner.contains(r#"type="button""#), "{inner}");
            assert!(inner.contains(&format!(">{mark}</span>")), "{inner}");
            assert!(inner.contains(r#"aria-hidden="true""#), "{inner}");
            match aria {
                Some(aria) => assert!(tag.contains(&format!(r#"aria-sort="{aria}""#)), "{tag}"),
                None => assert!(!tag.contains("aria-sort"), "{tag}"),
            }
        }
        assert_eq!(headings[2].1, "Status");
        assert!(!headings[2].0.contains("aria-sort"), "{html}");
    }

    #[test]
    fn unsorted_table_keeps_the_callers_order() {
        assert_sorted(None, ["Delta", "beta", "Cedar", "acme", "Beta"]);
    }

    #[test]
    fn texts_sort_regardless_of_letter_case() {
        assert_sorted(Some((0, false)), ["acme", "beta", "Beta", "Cedar", "Delta"]);
        assert_sorted(Some((0, true)), ["Delta", "Cedar", "beta", "Beta", "acme"]);
    }

    #[test]
    fn numbers_sort_as_numbers_and_equal_rows_keep_their_order_both_ways() {
        assert_sorted(Some((1, false)), ["beta", "acme", "Delta", "Cedar", "Beta"]);
        assert_sorted(Some((1, true)), ["Beta", "Delta", "Cedar", "acme", "beta"]);
    }

    #[test]
    fn a_heading_starts_ascending_then_turns_round() {
        assert_eq!(next_sort(None, 0), sort(0, false));
        assert_eq!(next_sort(Some(sort(0, false)), 0), sort(0, true));
        assert_eq!(next_sort(Some(sort(0, true)), 0), sort(0, false));
        assert_eq!(next_sort(Some(sort(0, false)), 1), sort(1, false));
        assert_eq!(next_sort(Some(sort(0, true)), 1), sort(1, false));
    }

    #[test]
    fn search_keeps_the_rows_in_which_a_cell_contains_the_text_whatever_the_case() {
        let found = |query: &str| {
            let html = render_suppliers(5, None, query, false);
            names(&html).join(" ")
        };
        assert_eq!(found("HOSTING"), "Cedar");
        assert_eq!(found("del"), "Delta");
        assert_eq!(found("10"), "Delta Cedar Beta");
        assert_eq!(found("beta"), "beta Beta");
    }

    #[test]
    fn a_search_stays_sorted() {
        let html = render_suppliers(5, Some((1, true)), "on", false);
        assert_eq!(names(&html), ["Beta", "acme"]);
    }

    #[test]
    fn search_that_matches_no_row_shows_its_own_text() {
        // The words of two neighbouring cells, never of one.
        let html = render_suppliers(5, None, "Delta 10", false);
        assert!(names(&html).is_empty(), "{html}");
        assert!(html.contains(">Nothing matches</p>"), "{html}");
        assert!(!html.contains("No suppliers"), "{html}");

        let html = render_suppliers(0, None, "x", false);
        assert!(html.contains(">No suppliers</p>"), "{html}");
        assert!(!html.contains("Nothing matches"), "{html}");
    }

    #[test]
    fn search_field_is_named_and_holds_what_was_typed() {
        let html = render_suppliers(5, None, "del", false);
        let (_, rest) = html.split_once("<input ").expect("a search field");
        let (tag, _) = rest.split_once('>').expect("the tag ends");
        for part in [
            r#"type="search""#,
            r#"aria-label="Search suppliers""#,
            r#"placeholder="Search""#,
            r#"value="del""#,
        ] {
            assert!(tag.contains(part), "{tag}");
        }
    }

    #[test]
    fn hidden_table_renders_no_search_field() {
        let html = render_suppliers(5, None, "", true);
        for absent in ["<input", "<table", "Suppliers", "Search"] {
            assert!(!html.contains(absent), "{html}");
        }
    }

    #[test]
    fn search_field_on_its_own_holds_the_callers_text_and_names() {
        let owner = Owner::new();
        let html = owner.with(|| {
            view! {
                <SearchField
                    label="Search risks"
                    placeholder="Code or state"
                    value="open".to_string()
                    on_input=|_: String| {}
                />
            }
            .to_html()
        });
        for part in [
            r#"type="search""#,
            r#"aria-label="Search risks""#,
            r#"placeholder="Code or state""#,
            r#"value="open""#,
        ] {
            assert!(html.contains(part), "{html}");
        }
    }

    #[test]
    fn table_that_asks_for_neither_has_no_control() {
        let html = render(two_rows(), None, None, false);
        for absent in ["<input", "<button", "aria-sort", "data-controls"] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
