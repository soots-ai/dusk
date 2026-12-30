//! Every component of the library in every state that applies, for development.
//! Only built with the Cargo feature `gallery`.

use leptos::{prelude::*, text_prop::TextProp};

use crate::{
    components::{
        badge::{Badge, BadgeKind},
        button::Button,
        card::Card,
        nav_link::NavLink,
        table::Table,
    },
    Page,
};

#[component]
pub fn Gallery() -> impl IntoView {
    view! {
        <Page title="Gallery"/>
        <h2>"Button"</h2>
        <ButtonExample caption="Normal" label="Save"/>
        <ButtonExample caption="Loading" label="Send" loading=true/>
        <ButtonExample caption="Disabled" label="Delete" disabled=true/>
        <ButtonExample caption="Hidden by the caller" label="Archive" hidden=true/>
        <h2>"Navigation link"</h2>
        <NavLinkExample caption="Normal" href="/tasks" label="Open tasks"/>
        <NavLinkExample caption="Current page" href="/gallery" label="This gallery" current=true/>
        <NavLinkExample
            caption="Hidden by the caller"
            href="/reports"
            label="Old reports"
            hidden=true
        />
        <h2>"Card"</h2>
        <CardExample
            caption="Content"
            title="Supplier"
            content="Hosting and support, renewed each year"
        />
        <CardExample caption="Empty" title="Contacts" empty="No contact yet"/>
        <CardExample caption="Loading" title="Contract" loading="Loading the contract"/>
        <CardExample caption="Error" title="Reviews" error="The reviews could not be loaded"/>
        <figure class="example">
            <figcaption>"With a table"</figcaption>
            <Card title="Risks of the supplier">
                <Table
                    name="Supplier risks"
                    columns=vec!["Risk".into(), "Status".into()]
                    rows=risk_rows()
                    empty_text="No risks of the supplier"
                />
            </Card>
        </figure>
        <CardExample
            caption="Hidden by the caller"
            title="Former supplier"
            content="Ended when the service moved"
            hidden=true
        />
        <h2>"Badge"</h2>
        <BadgeExample caption="Neutral" text="Draft" kind=BadgeKind::Neutral/>
        <BadgeExample caption="Good" text="Done" kind=BadgeKind::Good/>
        <BadgeExample caption="Warning" text="Due soon" kind=BadgeKind::Warning/>
        <BadgeExample caption="Bad" text="Overdue" kind=BadgeKind::Bad/>
        <BadgeExample caption="Hidden by the caller" text="Withdrawn" hidden=true/>
        <h2>"Table"</h2>
        <TableExample caption="Rows" name="Open risks" rows=risk_rows()/>
        <TableExample caption="Empty" name="Accepted risks" empty_text="No accepted risks"/>
        <TableExample
            caption="Loading"
            name="Reviewed risks"
            rows=risk_rows()
            loading="Loading the risks"
        />
        <TableExample
            caption="Error"
            name="Treated risks"
            rows=risk_rows()
            error="The risks could not be loaded"
        />
        <WideTableExample/>
        <HiddenTableExample/>
    }
}

/// One state of the navigation link, on the surface of the navigation.
#[component]
fn NavLinkExample(
    caption: &'static str,
    href: &'static str,
    label: &'static str,
    #[prop(optional)] current: bool,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{caption}</figcaption>
            <div class="nav-ground">
                <NavLink href=href label=label current=current hidden=hidden/>
            </div>
        </figure>
    }
}

/// One state of the button, with how often it was activated.
#[component]
fn ButtonExample(
    caption: &'static str,
    #[prop(into)] label: TextProp,
    #[prop(optional)] loading: bool,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    let activations = RwSignal::new(0_u32);

    view! {
        <figure class="example">
            <figcaption>{caption}</figcaption>
            <Button
                label=label
                on_press=move |()| activations.update(|count| *count += 1)
                loading=loading
                disabled=disabled
                hidden=hidden
            />
            <p>"Activations: " {activations}</p>
        </figure>
    }
}

/// One state of the card. Without a state text it shows its content.
#[component]
fn CardExample(
    caption: &'static str,
    title: &'static str,
    #[prop(optional)] content: &'static str,
    #[prop(optional)] loading: Option<&'static str>,
    #[prop(optional)] error: Option<&'static str>,
    #[prop(optional)] empty: Option<&'static str>,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{caption}</figcaption>
            <Card
                title=title
                loading=loading.map(String::from)
                error=error.map(String::from)
                empty=empty.map(String::from)
                hidden=hidden
            >
                <p>{content}</p>
            </Card>
        </figure>
    }
}

/// One kind or state of the badge.
#[component]
fn BadgeExample(
    caption: &'static str,
    text: &'static str,
    #[prop(optional)] kind: BadgeKind,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{caption}</figcaption>
            <Badge text=text kind=kind hidden=hidden/>
        </figure>
    }
}

/// A cell that holds only text.
fn cell(text: &'static str) -> ViewFn {
    ViewFn::from(move || text)
}

/// Two risks, each with its status as a badge.
fn risk_rows() -> Vec<Vec<ViewFn>> {
    [
        ("Loss of the main supplier", "Treated", BadgeKind::Good),
        ("Late security patches", "Open", BadgeKind::Warning),
    ]
    .into_iter()
    .map(|(risk, status, kind)| {
        vec![
            cell(risk),
            ViewFn::from(move || view! { <Badge text=status kind=kind/> }),
        ]
    })
    .collect()
}

/// One state of the table.
#[component]
fn TableExample(
    caption: &'static str,
    name: &'static str,
    #[prop(optional)] rows: Vec<Vec<ViewFn>>,
    #[prop(default = "No risks")] empty_text: &'static str,
    #[prop(optional)] loading: Option<&'static str>,
    #[prop(optional)] error: Option<&'static str>,
) -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{caption}</figcaption>
            <Table
                name=name
                columns=vec!["Risk".into(), "Status".into()]
                rows=rows
                empty_text=empty_text
                loading=loading.map(String::from)
                error=error.map(String::from)
            />
        </figure>
    }
}

/// A table with more columns than a page has room for.
#[component]
fn WideTableExample() -> impl IntoView {
    let columns = [
        "Reference of the entry",
        "Person who is responsible",
        "Department or team",
        "Date of the last review",
        "Date of the next review",
        "Likelihood before treatment",
        "Impact before treatment",
        "Likelihood after treatment",
        "Impact after treatment",
    ];
    let row = [
        "R-014",
        "Sam Okoro",
        "Operations",
        "2026-03-02",
        "2027-03-02",
        "Possible",
        "Severe",
        "Unlikely",
        "Moderate",
    ];

    view! {
        <figure class="example">
            <figcaption>"Wider than the page"</figcaption>
            <Table
                name="Risk register"
                columns=columns.into_iter().map(TextProp::from).collect()
                rows=vec![row.into_iter().map(cell).collect()]
                empty_text="No entries"
            />
        </figure>
    }
}

/// Its texts appear nowhere else, so that it shows if any of them reaches the page.
#[component]
fn HiddenTableExample() -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>"Hidden by the caller"</figcaption>
            <Table
                name="Retired codes"
                columns=vec!["Former code".into(), "Retired on".into()]
                rows=vec![vec![cell("X-900"), cell("2019-04-01")]]
                empty_text="Nothing was retired"
                hidden=true
            />
        </figure>
    }
}
