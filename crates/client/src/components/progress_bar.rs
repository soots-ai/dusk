//! A progress bar: how far something is. Its states are described in `docs/components.md`.

use leptos::{prelude::*, text_prop::TextProp};

/// A bar whose filled part is the share that is done. It only shows a value.
#[component]
pub fn ProgressBar(
    /// The accessible name: what the bar is about. It is not shown.
    #[prop(into)]
    name: TextProp,
    /// From 0 to 100. Below 0 shows as 0 and above 100 as 100.
    #[prop(into)]
    value: Signal<i32>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
) -> impl IntoView {
    move || {
        let name = name.clone();
        let share = move || value.get().clamp(0, 100);
        (!hidden.get()).then(|| {
            view! {
                <div
                    class="progress"
                    role="progressbar"
                    aria-label=move || name.get()
                    aria-valuemin="0"
                    aria-valuemax="100"
                    aria-valuenow=move || share().to_string()
                >
                    // Set through the style object: the page's policy refuses a `style` text.
                    <span class="progress-fill" style:width=move || format!("{}%", share())></span>
                </div>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    /// The HTML of a progress bar named "Supplier checks".
    fn render(value: i32, hidden: bool) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! { <ProgressBar name="Supplier checks" value=value hidden=hidden/> }.to_html()
        })
    }

    #[test]
    fn progress_bar_has_the_callers_name_and_exposes_its_value() {
        let html = render(40, false);
        for part in [
            r#"role="progressbar""#,
            r#"aria-label="Supplier checks""#,
            r#"aria-valuemin="0""#,
            r#"aria-valuemax="100""#,
            r#"aria-valuenow="40""#,
            r#"style="width:40%;""#,
        ] {
            assert!(html.contains(part), "{part} in {html}");
        }
    }

    #[test]
    fn progress_bar_keeps_its_value_from_0_to_100() {
        for (value, shown) in [(-20, 0), (0, 0), (100, 100), (150, 100)] {
            let html = render(value, false);
            assert!(
                html.contains(&format!(r#"aria-valuenow="{shown}""#)),
                "{value}: {html}"
            );
            assert!(
                html.contains(&format!(r#"style="width:{shown}%;""#)),
                "{value}: {html}"
            );
        }
    }

    #[test]
    fn hidden_progress_bar_is_not_rendered() {
        let html = render(60, true);
        for absent in ["<div", "<span", "Supplier checks"] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
