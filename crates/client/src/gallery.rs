//! Every component of the library in every state that applies, for development.
//! Only built with the Cargo feature `gallery`.

use leptos::{prelude::*, text_prop::TextProp};

use crate::{
    components::{
        badge::{Badge, BadgeKind},
        banner::{Banner, MessageKind},
        button::Button,
        card::Card,
        dialog::Dialog,
        empty_state::EmptyState,
        nav_link::NavLink,
        page_header::PageHeader,
        searchable_select::SearchableSelect,
        table::Table,
        tabs::{Tab, Tabs},
        text_field::TextField,
        toast::{Toast, ToastStack},
    },
    icons::Icon,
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
        <h2>"Dialog"</h2>
        <NormalDialogExample/>
        <DialogExample
            caption="Without content"
            opener="Open dialog without content"
            title="Archive the report?"
            text="An archived report can be read but not changed."
            confirm_label="Archive report"
        />
        <DialogExample
            caption="Loading"
            opener="Open loading dialog"
            title="Send the request?"
            text="The supplier gets it at once."
            confirm_label="Send request"
            answer=Answer::Waits
        />
        <DialogExample
            caption="Error"
            opener="Open failing dialog"
            title="Remove the contact?"
            text="The contact gets no more messages."
            confirm_label="Remove contact"
            answer=Answer::Fails("The contact could not be removed")
        />
        <HiddenDialogExample/>
        <h2>"Navigation link"</h2>
        <NavLinkExample caption="Normal" href="/tasks" label="Open tasks" icon=Icon::CircleCheck/>
        <NavLinkExample
            caption="Current page"
            href="/gallery"
            label="This gallery"
            icon=Icon::Library
            current=true
        />
        <NavLinkExample
            caption="Hidden by the caller"
            href="/reports"
            label="Old reports"
            icon=Icon::FileText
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
        <h2>"Searchable select"</h2>
        <SelectExample
            caption="Normal"
            label="Owner"
            options=&["Ana Duarte", "Banu Kaya", "Joana Prins", "Émile Roy", "Sam Okoro"]
            empty_text="No person matches"
        />
        <SelectExample
            caption="Empty"
            label="Deputy"
            options=&[]
            empty_text="No person to choose yet"
        />
        <SelectExample
            caption="Loading"
            label="Reviewer"
            options=&[]
            empty_text="No reviewer matches"
            loading="Loading the people"
        />
        <SelectExample
            caption="Error"
            label="Approver"
            options=&[]
            empty_text="No approver matches"
            error="The people could not be loaded"
        />
        <SelectExample
            caption="Read only"
            label="Author"
            options=&["Ana Duarte", "Banu Kaya"]
            choice="Banu Kaya"
            empty_text="No author matches"
            readonly=true
        />
        <SelectExample
            caption="Disabled"
            label="Former owner"
            options=&["Ana Duarte", "Sam Okoro"]
            choice="Sam Okoro"
            empty_text="No former owner matches"
            disabled=true
        />
        <SelectExample
            caption="Hidden by the caller"
            label="Auditor"
            options=&["Joana Prins"]
            empty_text="No auditor matches"
            hidden=true
        />
        <DialogSelectExample/>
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
        <h2>"Page header"</h2>
        <PageHeaderExamples/>
        <h2>"Tabs"</h2>
        <TabsExample
            caption="With counts"
            name="Supplier records"
            tabs=&[("Open", Some(3)), ("Overdue", Some(12)), ("Closed", Some(0))]
        />
        <TabsExample
            caption="Without counts"
            name="Supplier views"
            tabs=&[("Details", None), ("Contacts", None), ("History", None)]
        />
        <figure class="example">
            <figcaption>"Hidden by the caller"</figcaption>
            <Tabs
                name="Old views"
                tabs=vec![Tab::new("Old details")]
                selected=0
                on_select=|_| {}
                hidden=true
            />
        </figure>
        <h2>"Empty state"</h2>
        <EmptyStateExamples/>
    }
}

/// The page header with and without its description and its actions.
#[component]
fn PageHeaderExamples() -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>"Description and actions"</figcaption>
            <PageHeader
                title="Suppliers"
                description=Some("Everyone you buy services from".to_string())
            >
                <Button label="Export" on_press=|()| {}/>
                <Button label="Add supplier" on_press=|()| {}/>
            </PageHeader>
        </figure>
        <figure class="example">
            <figcaption>"Description only"</figcaption>
            <PageHeader
                title="Contracts"
                description=Some("What was agreed with each supplier".to_string())
            />
        </figure>
        <figure class="example">
            <figcaption>"One action only"</figcaption>
            <PageHeader title="Reviews">
                <Button label="Start review" on_press=|()| {}/>
            </PageHeader>
        </figure>
        <figure class="example">
            <figcaption>"Title only"</figcaption>
            <PageHeader title="Exits"/>
        </figure>
        <figure class="example">
            <figcaption>"Hidden by the caller"</figcaption>
            <PageHeader
                title="Old suppliers"
                description=Some("Suppliers of earlier years".to_string())
                hidden=true
            >
                <Button label="Restore supplier" on_press=|()| {}/>
            </PageHeader>
        </figure>
    }
}

/// A row of tabs, each with or without a count, and what its caller was last told.
#[component]
fn TabsExample(
    caption: &'static str,
    name: &'static str,
    tabs: &'static [(&'static str, Option<u32>)],
) -> impl IntoView {
    let selected = RwSignal::new(0_usize);
    let row = tabs
        .iter()
        .map(|&(label, count)| Tab::new(label).count(count))
        .collect::<Vec<_>>();

    view! {
        <figure class="example">
            <figcaption>{caption}</figcaption>
            <Tabs
                name=name
                tabs=row
                selected=selected
                on_select=move |place| selected.set(place)
            />
            <p>"Selected: " {move || tabs.get(selected.get()).map(|(label, _)| *label)}</p>
        </figure>
    }
}

/// The empty state with and without its action.
#[component]
fn EmptyStateExamples() -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>"With an action"</figcaption>
            <EmptyState
                icon=Icon::Package
                title="No suppliers yet"
                text="Add the first one to start."
            >
                <Button label="Add first supplier" on_press=|()| {}/>
            </EmptyState>
        </figure>
        <figure class="example">
            <figcaption>"Without an action"</figcaption>
            <EmptyState
                icon=Icon::FileText
                title="No contracts yet"
                text="Contracts appear here."
            />
        </figure>
        <figure class="example">
            <figcaption>"Hidden by the caller"</figcaption>
            <EmptyState
                icon=Icon::Package
                title="No old suppliers"
                text="Suppliers of earlier years appear here."
                hidden=true
            />
        </figure>
    }
}

/// One state of the navigation link, on the surface of the navigation.
#[component]
fn NavLinkExample(
    caption: &'static str,
    href: &'static str,
    label: &'static str,
    icon: Icon,
    #[prop(optional)] current: bool,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{caption}</figcaption>
            <div class="nav-ground">
                <NavLink href=href label=label icon=icon current=current hidden=hidden/>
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

/// The dialog with form content, closed by a confirmation.
#[component]
fn NormalDialogExample() -> impl IntoView {
    let open = RwSignal::new(false);
    let confirmations = RwSignal::new(0_u32);
    let reason = RwSignal::new(String::new());

    view! {
        <figure class="example">
            <figcaption>"Normal"</figcaption>
            <Button label="Open normal dialog" on_press=move |()| open.set(true)/>
            <p>"Confirmed: " {confirmations}</p>
            <Dialog
                open=open
                title="Delete the supplier?"
                text="Its contacts are deleted too. This cannot be undone."
                confirm_label="Delete supplier"
                cancel_label="Keep supplier"
                on_confirm=move |()| {
                    confirmations.update(|count| *count += 1);
                    open.set(false);
                }
                on_cancel=move |()| open.set(false)
            >
                <TextField
                    label="Reason"
                    value=reason
                    on_input=move |text: String| reason.set(text)
                />
            </Dialog>
        </figure>
    }
}

/// What the caller of an example dialog does with a confirmation.
#[derive(Clone, Copy, Default)]
enum Answer {
    /// Closes the dialog.
    #[default]
    Closes,
    /// Starts work that does not end.
    Waits,
    /// Fails at once, with this text.
    Fails(&'static str),
}

/// One state of the dialog without form content, with how often it was confirmed.
#[component]
fn DialogExample(
    caption: &'static str,
    opener: &'static str,
    title: &'static str,
    text: &'static str,
    confirm_label: &'static str,
    #[prop(optional)] answer: Answer,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let confirmations = RwSignal::new(0_u32);
    let loading = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);

    view! {
        <figure class="example">
            <figcaption>{caption}</figcaption>
            <Button
                label=opener
                on_press=move |()| {
                    error.set(None);
                    open.set(true);
                }
            />
            <p>"Confirmed: " {confirmations}</p>
            <Dialog
                open=open
                title=title
                text=text
                confirm_label=confirm_label
                cancel_label="Cancel"
                on_confirm=move |()| {
                    confirmations.update(|count| *count += 1);
                    match answer {
                        Answer::Closes => open.set(false),
                        Answer::Waits => loading.set(true),
                        Answer::Fails(message) => error.set(Some(message.to_string())),
                    }
                }
                on_cancel=move |()| open.set(false)
                loading=loading
                error=error
            />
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

/// One state of the searchable select, with its choice and how often it told of one.
#[component]
fn SelectExample(
    caption: &'static str,
    label: &'static str,
    options: &'static [&'static str],
    empty_text: &'static str,
    #[prop(optional)] choice: Option<&'static str>,
    #[prop(optional)] loading: Option<&'static str>,
    #[prop(optional)] error: Option<&'static str>,
    #[prop(optional)] readonly: bool,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    let value = RwSignal::new(choice.map(String::from));
    let picks = RwSignal::new(0_u32);

    view! {
        <figure class="example">
            <figcaption>{caption}</figcaption>
            <SearchableSelect
                label=label
                options=owned(options)
                value=value
                on_pick=move |option: String| {
                    picks.update(|count| *count += 1);
                    value.set(Some(option));
                }
                empty_text=empty_text
                loading=loading.map(String::from)
                error=error.map(String::from)
                readonly=readonly
                disabled=disabled
                hidden=hidden
            />
            <Choice value=value picks=picks/>
        </figure>
    }
}

/// The searchable select inside a dialog, which the list must not be cut off by.
#[component]
fn DialogSelectExample() -> impl IntoView {
    let open = RwSignal::new(false);
    let value = RwSignal::new(None::<String>);
    let picks = RwSignal::new(0_u32);

    view! {
        <figure class="example">
            <figcaption>"Inside a dialog"</figcaption>
            <Button label="Open dialog with a select" on_press=move |()| open.set(true)/>
            <Choice value=value picks=picks/>
            <Dialog
                open=open
                title="Assign an owner?"
                text="The new owner is told of it."
                confirm_label="Assign owner"
                cancel_label="Cancel"
                on_confirm=move |()| open.set(false)
                on_cancel=move |()| open.set(false)
            >
                <SearchableSelect
                    label="New owner"
                    options=owned(&["Ana Duarte", "Banu Kaya", "Joana Prins"])
                    value=value
                    on_pick=move |option: String| {
                        picks.update(|count| *count += 1);
                        value.set(Some(option));
                    }
                    empty_text="No new owner matches"
                />
            </Dialog>
        </figure>
    }
}

/// What the caller of an example select has been told.
#[component]
fn Choice(value: RwSignal<Option<String>>, picks: RwSignal<u32>) -> impl IntoView {
    view! {
        <p>"Choice: " {move || value.get().unwrap_or_else(|| "none".to_string())}</p>
        <p>"Picks: " {picks}</p>
    }
}

fn owned(options: &[&str]) -> Vec<String> {
    options.iter().map(|option| option.to_string()).collect()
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

/// A dialog that its caller does not open: nothing of it is on the page.
#[component]
fn HiddenDialogExample() -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>"Hidden by the caller"</figcaption>
            <Dialog
                open=false
                title="Unopened dialog"
                text="Unopened dialog text"
                confirm_label="Confirm unopened"
                cancel_label="Cancel unopened"
                on_confirm=|()| {}
                on_cancel=|()| {}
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
            <figcaption>"Error"</figcaption>
            <Button label="Show error toast" on_press=move |()| error.set(true)/>
        </figure>
        <figure class="example">
            <figcaption>"Shown on request"</figcaption>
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
            </ToastStack>
        </figure>
        <figure class="example">
            <figcaption>"Hidden by the caller"</figcaption>
            <Toast
                text="Hidden toast text"
                close_label="Close hidden toast"
                on_close=|()| {}
                hidden=true
            />
        </figure>
    }
}
