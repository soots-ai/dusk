//! A plain table: column headings and rows. Its states are described in `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

/// A table that scrolls within itself when it is wider than the space it has.
///
/// While `loading` or `error` holds a text, and when there are no rows, a text stands in place of
/// the rows. Loading goes before the error, and the error before `empty_text`.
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
) -> impl IntoView {
    let instead = Memo::new(move |_| {
        loading
            .get()
            .or_else(|| error.get())
            .or_else(|| rows.read().is_empty().then(|| empty_text.get().to_string()))
    });

    move || {
        let name = name.clone();
        let table_name = name.clone();
        let headings = columns
            .iter()
            .cloned()
            .map(|heading| view! { <th scope="col">{move || heading.get()}</th> })
            .collect_view();
        (!hidden.get()).then(|| {
            view! {
                // Focusable, so that the arrow keys can scroll it.
                <div
                    class="table-scroll"
                    tabindex="0"
                    role="group"
                    aria-label=move || name.get()
                >
                    <table
                        class="table"
                        aria-label=move || table_name.get()
                        aria-busy=move || loading.read().is_some().then_some("true")
                    >
                        <thead>
                            <tr>{headings}</tr>
                        </thead>
                        <tbody>
                            {move || { instead.read().is_none().then(|| body_rows(rows)) }}
                        </tbody>
                    </table>
                </div>
                {move || instead.get().map(|text| view! { <p class="state">{text}</p> })}
            }
        })
    }
}

fn body_rows(rows: Signal<Vec<Vec<ViewFn>>>) -> impl IntoView {
    rows.get()
        .into_iter()
        .map(|cells| {
            let cells = cells
                .into_iter()
                .map(|cell| view! { <td>{cell.run()}</td> })
                .collect_view();
            view! { <tr>{cells}</tr> }
        })
        .collect_view()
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
}
