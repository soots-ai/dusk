//! Every component of the library in every state that applies, for development.
//! Only built with the Cargo feature `gallery`.

use leptos::{prelude::*, text_prop::TextProp};

use crate::{
    components::{
        badge::{Badge, BadgeKind},
        banner::{Banner, MessageKind},
        button::Button,
        card::Card,
        nav_link::NavLink,
        table::Table,
        text_field::TextField,
        toast::{Toast, ToastStack},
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
        <h2>"Text field"</h2>
        <SampleTextFieldExample/>
        <TextFieldExample
            caption="Empty"
            label="Field empty"
            placeholder="Nothing typed yet"
        />
        <TextFieldExample
            caption="With a validation message"
            label="Field with message"
            text="Wrong value"
            message="This value is not valid"
        />
        <TextFieldExample caption="Loading" label="Field loading" loading=true/>
        <TextFieldExample caption="Read only" label="Field read only" text="Fixed text" readonly=true/>
        <TextFieldExample caption="Disabled" label="Field disabled" text="Old text" disabled=true/>
        <TextFieldExample caption="Hidden by the caller" label="Field hidden" hidden=true/>
        <h2>"Banner"</h2>
        <BannerExample
            caption="Error"
            kind=MessageKind::Error
            text="Error banner text"
            close_label="Close error banner"
        />
        <BannerExample
            caption="Success"
            kind=MessageKind::Success
            text="Success banner text"
            close_label="Close success banner"
        />
        <BannerExample
            caption="Warning"
            kind=MessageKind::Warning
            text="Warning banner text"
            close_label="Close warning banner"
        />
        <BannerExample
            caption="Info"
            kind=MessageKind::Info
            text="Info banner text"
            close_label="Close info banner"
        />
        <BannerExample
            caption="Hidden by the caller"
            text="Hidden banner text"
            close_label="Close hidden banner"
            hidden=true
        />
        <h2>"Toast"</h2>
        <ToastExample/>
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

/// A field that shows what its caller got.
#[component]
fn SampleTextFieldExample() -> impl IntoView {
    let value = RwSignal::new("Initial text".to_string());
    let received = RwSignal::new(String::new());

    view! {
        <figure class="example">
            <figcaption>"Value"</figcaption>
            <TextField
                label="Field sample"
                value=value
                on_input=move |text: String| {
                    received.set(text.clone());
                    value.set(text);
                }
            />
            <p>"Received: " {received}</p>
        </figure>
    }
}

/// One state of the text field.
#[component]
fn TextFieldExample(
    caption: &'static str,
    label: &'static str,
    #[prop(optional)] text: &'static str,
    #[prop(optional)] placeholder: &'static str,
    #[prop(optional)] message: Option<&'static str>,
    #[prop(optional)] loading: bool,
    #[prop(optional)] readonly: bool,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    let value = RwSignal::new(text.to_string());

    view! {
        <figure class="example">
            <figcaption>{caption}</figcaption>
            <TextField
                label=label
                value=value
                on_input=move |text: String| value.set(text)
                placeholder=placeholder
                message=message.map(String::from)
                loading=loading
                readonly=readonly
                disabled=disabled
                hidden=hidden
            />
        </figure>
    }
}

/// One kind or state of the banner. Its caller hides it when it is closed.
#[component]
fn BannerExample(
    caption: &'static str,
    text: &'static str,
    close_label: &'static str,
    #[prop(optional)] kind: MessageKind,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    let closed = RwSignal::new(hidden);

    view! {
        <figure class="example">
            <figcaption>{caption}</figcaption>
            <Banner
                text=text
                kind=kind
                close_label=close_label
                on_close=move |()| closed.set(true)
                hidden=closed
            />
        </figure>
    }
}

/// The toasts that the buttons make appear and remove, and one that stays hidden.
#[component]
fn ToastExample() -> impl IntoView {
    let error = RwSignal::new(false);
    let info = RwSignal::new(false);

    view! {
        <figure class="example">
            <figcaption>"Shown on request"</figcaption>
            <Button label="Show error toast" on_press=move |()| error.set(true)/>
            <Button label="Show info toast" on_press=move |()| info.set(true)/>
            <Button
                label="Remove toasts"
                on_press=move |()| {
                    error.set(false);
                    info.set(false);
                }
            />
            <ToastStack>
                <Show when=move || error.get()>
                    <Toast
                        text="Error toast text"
                        kind=MessageKind::Error
                        close_label="Close error toast"
                        on_close=move |()| error.set(false)
                    />
                </Show>
                <Show when=move || info.get()>
                    <Toast
                        text="Info toast text"
                        close_label="Close info toast"
                        on_close=move |()| info.set(false)
                    />
                </Show>
                <Toast
                    text="Hidden toast text"
                    close_label="Close hidden toast"
                    on_close=|()| {}
                    hidden=true
                />
            </ToastStack>
        </figure>
    }
}
