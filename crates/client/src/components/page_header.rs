//! The header of a page: its title, a description and actions. Its states are described in
//! `docs/components.md`.

use leptos::{html::H1, prelude::*, text_prop::TextProp};

/// A title, with what the page is about below it and what can be done with the page beside it.
#[component]
pub fn PageHeader(
    /// The title, a heading.
    #[prop(into)]
    title: TextProp,
    /// What the page is about, below the title.
    #[prop(into, optional)]
    description: Signal<Option<String>>,
    /// Not rendered at all.
    #[prop(into, optional)]
    hidden: Signal<bool>,
    /// Makes the title the heading of the page: the caller can give it the focus through this, and
    /// checks of the page find it as `title`.
    #[prop(optional)]
    heading: Option<NodeRef<H1>>,
    /// The actions, at the right.
    #[prop(optional)]
    children: Option<ChildrenFn>,
) -> impl IntoView {
    move || {
        let title = title.clone();
        let children = children.clone();
        (!hidden.get()).then(|| {
            let text = move || title.get();
            let title = match heading {
                Some(heading) => view! {
                    <h1 node_ref=heading class="page-header-title" tabindex="-1" data-test="title">
                        {text}
                    </h1>
                }
                .into_any(),
                None => view! { <h1 class="page-header-title">{text}</h1> }.into_any(),
            };
            view! {
                <div class="page-header">
                    <div class="page-header-text">
                        {title}
                        {move || {
                            description
                                .get()
                                .map(|text| view! { <p class="page-header-description">{text}</p> })
                        }}
                    </div>
                    {children
                        .map(|actions| view! { <div class="page-header-actions">{actions()}</div> })}
                </div>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::tachys::view::RenderHtml;

    /// The HTML of a header titled "Suppliers" in the given state.
    fn render(description: Option<&str>, actions: bool, hidden: bool) -> String {
        let owner = Owner::new();
        owner.with(|| {
            let description = description.map(String::from);
            let html = if actions {
                view! {
                    <PageHeader title="Suppliers" description=description hidden=hidden>
                        <span>"Export"</span>
                    </PageHeader>
                }
                .to_html()
            } else {
                view! { <PageHeader title="Suppliers" description=description hidden=hidden/> }
                    .to_html()
            };
            html.replace("<!>", "")
        })
    }

    #[test]
    fn page_header_shows_its_title_as_a_heading() {
        let html = render(None, false, false);
        assert!(html.contains(">Suppliers</h1>"), "{html}");
        assert!(!html.contains("<p"), "{html}");
        assert!(!html.contains("page-header-actions"), "{html}");
    }

    #[test]
    fn page_header_shows_the_callers_description() {
        let html = render(Some("Everyone you buy from"), false, false);
        assert!(html.contains(">Everyone you buy from</p>"), "{html}");
    }

    #[test]
    fn page_header_shows_the_callers_actions() {
        let html = render(None, true, false);
        assert!(html.contains("<span>Export</span>"), "{html}");
    }

    #[test]
    fn hidden_page_header_is_not_rendered() {
        let html = render(Some("Everyone you buy from"), true, true);
        for absent in ["<div", "Suppliers", "Everyone", "Export"] {
            assert!(!html.contains(absent), "{html}");
        }
    }
}
