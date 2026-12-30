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
    i18n::{t, t_with},
    icons::Icon,
    Page,
};

#[component]
pub fn Gallery() -> impl IntoView {
    view! {
        <Page title=t("gallery.title")/>
        <h2>{t("gallery.button")}</h2>
        <ButtonExample caption="gallery.normal" label="gallery.save"/>
        <ButtonExample caption="gallery.loading" label="gallery.send" loading=true/>
        <ButtonExample caption="gallery.disabled" label="gallery.delete" disabled=true/>
        <ButtonExample caption="gallery.hidden" label="gallery.archive" hidden=true/>
        <h2>{t("gallery.dialog")}</h2>
        <NormalDialogExample/>
        <DialogExample
            caption="gallery.no-content"
            opener="gallery.no-content.open"
            heading="gallery.archive-report.title"
            text="gallery.archive-report.text"
            confirm_label="gallery.archive-report.confirm"
        />
        <DialogExample
            caption="gallery.loading"
            opener="gallery.send-request.open"
            heading="gallery.send-request.title"
            text="gallery.send-request.text"
            confirm_label="gallery.send-request.confirm"
            answer=Answer::Waits
        />
        <DialogExample
            caption="gallery.error"
            opener="gallery.remove-contact.open"
            heading="gallery.remove-contact.title"
            text="gallery.remove-contact.text"
            confirm_label="gallery.remove-contact.confirm"
            answer=Answer::Fails("gallery.remove-contact.error")
        />
        <HiddenDialogExample/>
        <h2>{t("gallery.nav-link")}</h2>
        <NavLinkExample
            caption="gallery.normal"
            href="/tasks"
            label="gallery.open-tasks"
            icon=Icon::CircleCheck
        />
        <NavLinkExample
            caption="gallery.current"
            href="/gallery"
            label="gallery.this-gallery"
            icon=Icon::Library
            current=true
        />
        <NavLinkExample
            caption="gallery.hidden"
            href="/reports"
            label="gallery.old-reports"
            icon=Icon::FileText
            hidden=true
        />
        <h2>{t("gallery.card")}</h2>
        <CardExample
            caption="gallery.content"
            heading="gallery.supplier"
            content="gallery.supplier.content"
        />
        <CardExample caption="gallery.empty" heading="gallery.contacts" empty="gallery.contacts.empty"/>
        <CardExample
            caption="gallery.loading"
            heading="gallery.contract"
            loading="gallery.contract.loading"
        />
        <CardExample caption="gallery.error" heading="gallery.reviews" error="gallery.reviews.error"/>
        <figure class="example">
            <figcaption>{t("gallery.with-table")}</figcaption>
            <Card title=t("gallery.supplier-risks.title")>
                <Table
                    name=t("gallery.supplier-risks")
                    columns=risk_columns()
                    rows=risk_rows()
                    empty_text=t("gallery.supplier-risks.empty")
                />
            </Card>
        </figure>
        <CardExample
            caption="gallery.hidden"
            heading="gallery.former-supplier"
            content="gallery.former-supplier.content"
            hidden=true
        />
        <h2>{t("gallery.badge")}</h2>
        <BadgeExample caption="gallery.neutral" text="gallery.draft" kind=BadgeKind::Neutral/>
        <BadgeExample caption="gallery.good" text="gallery.done" kind=BadgeKind::Good/>
        <BadgeExample caption="gallery.warning" text="gallery.due-soon" kind=BadgeKind::Warning/>
        <BadgeExample caption="gallery.bad" text="gallery.overdue" kind=BadgeKind::Bad/>
        <BadgeExample caption="gallery.hidden" text="gallery.withdrawn" hidden=true/>
        <h2>{t("gallery.table")}</h2>
        <TableExample caption="gallery.rows" name="gallery.open-risks" rows=risk_rows()/>
        <TableExample
            caption="gallery.empty"
            name="gallery.accepted-risks"
            empty_text="gallery.accepted-risks.empty"
        />
        <TableExample
            caption="gallery.loading"
            name="gallery.reviewed-risks"
            rows=risk_rows()
            loading="gallery.reviewed-risks.loading"
        />
        <TableExample
            caption="gallery.error"
            name="gallery.treated-risks"
            rows=risk_rows()
            error="gallery.treated-risks.error"
        />
        <WideTableExample/>
        <HiddenTableExample/>
        <h2>{t("gallery.text-field")}</h2>
        <SampleTextFieldExample/>
        <TextFieldExample
            caption="gallery.empty"
            label="gallery.field-empty"
            hint="gallery.field-empty.placeholder"
        />
        <TextFieldExample
            caption="gallery.with-message"
            label="gallery.field-message"
            text="gallery.field-message.value"
            message="gallery.field-message.message"
        />
        <TextFieldExample caption="gallery.loading" label="gallery.field-loading" loading=true/>
        <TextFieldExample
            caption="gallery.read-only"
            label="gallery.field-read-only"
            text="gallery.field-read-only.value"
            readonly=true
        />
        <TextFieldExample
            caption="gallery.disabled"
            label="gallery.field-disabled"
            text="gallery.field-disabled.value"
            disabled=true
        />
        <TextFieldExample caption="gallery.hidden" label="gallery.field-hidden" hidden=true/>
        <h2>{t("gallery.select")}</h2>
        <SelectExample
            caption="gallery.normal"
            label="gallery.owner"
            options=&[
                "gallery.person.ana",
                "gallery.person.banu",
                "gallery.person.joana",
                "gallery.person.emile",
                "gallery.person.sam",
            ]
            empty_text="gallery.owner.none"
        />
        <SelectExample
            caption="gallery.empty"
            label="gallery.deputy"
            options=&[]
            empty_text="gallery.deputy.none"
        />
        <SelectExample
            caption="gallery.loading"
            label="gallery.reviewer"
            options=&[]
            empty_text="gallery.reviewer.none"
            loading="gallery.reviewer.loading"
        />
        <SelectExample
            caption="gallery.error"
            label="gallery.approver"
            options=&[]
            empty_text="gallery.approver.none"
            error="gallery.approver.error"
        />
        <SelectExample
            caption="gallery.read-only"
            label="gallery.author"
            options=&["gallery.person.ana", "gallery.person.banu"]
            choice="gallery.person.banu"
            empty_text="gallery.author.none"
            readonly=true
        />
        <SelectExample
            caption="gallery.disabled"
            label="gallery.former-owner"
            options=&["gallery.person.ana", "gallery.person.sam"]
            choice="gallery.person.sam"
            empty_text="gallery.former-owner.none"
            disabled=true
        />
        <SelectExample
            caption="gallery.hidden"
            label="gallery.auditor"
            options=&["gallery.person.joana"]
            empty_text="gallery.auditor.none"
            hidden=true
        />
        <DialogSelectExample/>
        <h2>{t("gallery.banner")}</h2>
        <BannerExample
            caption="gallery.error"
            kind=MessageKind::Error
            text="gallery.banner.error"
            close_label="gallery.banner.error.close"
        />
        <BannerExample
            caption="gallery.success"
            kind=MessageKind::Success
            text="gallery.banner.success"
            close_label="gallery.banner.success.close"
        />
        <BannerExample
            caption="gallery.warning"
            kind=MessageKind::Warning
            text="gallery.banner.warning"
            close_label="gallery.banner.warning.close"
        />
        <BannerExample
            caption="gallery.info"
            kind=MessageKind::Info
            text="gallery.banner.info"
            close_label="gallery.banner.info.close"
        />
        <BannerExample
            caption="gallery.hidden"
            text="gallery.banner.hidden"
            close_label="gallery.banner.hidden.close"
            hidden=true
        />
        <h2>{t("gallery.toast")}</h2>
        <ToastExample/>
        <h2>{t("gallery.page-header")}</h2>
        <PageHeaderExamples/>
        <h2>{t("gallery.tabs")}</h2>
        <TabsExample
            caption="gallery.with-counts"
            name="gallery.supplier-records"
            tabs=&[("gallery.open", Some(3)), ("gallery.overdue", Some(12)), ("gallery.closed", Some(0))]
        />
        <TabsExample
            caption="gallery.without-counts"
            name="gallery.supplier-views"
            tabs=&[("gallery.details", None), ("gallery.contacts", None), ("gallery.history", None)]
        />
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <Tabs
                name=t("gallery.old-views")
                tabs=vec![Tab::new(t("gallery.old-details"))]
                selected=0
                on_select=|_| {}
                hidden=true
            />
        </figure>
        <h2>{t("gallery.empty-state")}</h2>
        <EmptyStateExamples/>
    }
}

/// The page header with and without its description and its actions.
#[component]
fn PageHeaderExamples() -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{t("gallery.description-and-actions")}</figcaption>
            <PageHeader
                title=t("gallery.suppliers")
                description=Some(t("gallery.suppliers.description"))
            >
                <Button label=t("gallery.export") on_press=|()| {}/>
                <Button label=t("gallery.add-supplier") on_press=|()| {}/>
            </PageHeader>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.description-only")}</figcaption>
            <PageHeader
                title=t("gallery.contracts")
                description=Some(t("gallery.contracts.description"))
            />
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.one-action")}</figcaption>
            <PageHeader title=t("gallery.reviews")>
                <Button label=t("gallery.start-review") on_press=|()| {}/>
            </PageHeader>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.title-only")}</figcaption>
            <PageHeader title=t("gallery.exits")/>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <PageHeader
                title=t("gallery.old-suppliers")
                description=Some(t("gallery.old-suppliers.description"))
                hidden=true
            >
                <Button label=t("gallery.restore-supplier") on_press=|()| {}/>
            </PageHeader>
        </figure>
    }
}

/// A row of tabs, each with or without a count, and what its caller was last told. The texts are
/// keys of the language files.
#[component]
fn TabsExample(
    caption: &'static str,
    name: &'static str,
    tabs: &'static [(&'static str, Option<u32>)],
) -> impl IntoView {
    let selected = RwSignal::new(0_usize);
    let row = tabs
        .iter()
        .map(|&(label, count)| Tab::new(t(label)).count(count))
        .collect::<Vec<_>>();
    let chosen = move || tabs.get(selected.get()).map(|(label, _)| t(label));

    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <Tabs
                name=t(name)
                tabs=row
                selected=selected
                on_select=move |place| selected.set(place)
            />
            <p>{move || t_with("gallery.selected", &[("tab", &chosen().unwrap_or_default())])}</p>
        </figure>
    }
}

/// The empty state with and without its action.
#[component]
fn EmptyStateExamples() -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{t("gallery.with-action")}</figcaption>
            <EmptyState
                icon=Icon::Package
                title=t("gallery.no-suppliers")
                text=t("gallery.no-suppliers.text")
            >
                <Button label=t("gallery.add-first-supplier") on_press=|()| {}/>
            </EmptyState>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.without-action")}</figcaption>
            <EmptyState
                icon=Icon::FileText
                title=t("gallery.no-contracts")
                text=t("gallery.no-contracts.text")
            />
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <EmptyState
                icon=Icon::Package
                title=t("gallery.no-old-suppliers")
                text=t("gallery.no-old-suppliers.text")
                hidden=true
            />
        </figure>
    }
}

/// One state of the navigation link, on the surface of the navigation. `caption` and `label` are
/// keys of the language files.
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
            <figcaption>{t(caption)}</figcaption>
            <div class="nav-ground">
                <NavLink href=href label=t(label) icon=icon current=current hidden=hidden/>
            </div>
        </figure>
    }
}

/// One state of the button, with how often it was activated. `caption` and `label` are keys of
/// the language files.
#[component]
fn ButtonExample(
    caption: &'static str,
    label: &'static str,
    #[prop(optional)] loading: bool,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    let activations = RwSignal::new(0_u32);

    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <Button
                label=t(label)
                on_press=move |()| activations.update(|count| *count += 1)
                loading=loading
                disabled=disabled
                hidden=hidden
            />
            <p>
                {move || {
                    t_with("gallery.activations", &[("count", &activations.get().to_string())])
                }}
            </p>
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
            <figcaption>{t("gallery.normal")}</figcaption>
            <Button label=t("gallery.delete-supplier.open") on_press=move |()| open.set(true)/>
            <Confirmed count=confirmations/>
            <Dialog
                open=open
                title=t("gallery.delete-supplier.title")
                text=t("gallery.delete-supplier.text")
                confirm_label=t("gallery.delete-supplier.confirm")
                cancel_label=t("gallery.delete-supplier.cancel")
                on_confirm=move |()| {
                    confirmations.update(|count| *count += 1);
                    open.set(false);
                }
                on_cancel=move |()| open.set(false)
            >
                <TextField
                    label=t("gallery.reason")
                    value=reason
                    on_input=move |text: String| reason.set(text)
                />
            </Dialog>
        </figure>
    }
}

/// How often an example dialog was confirmed.
#[component]
fn Confirmed(count: RwSignal<u32>) -> impl IntoView {
    view! {
        <p>{move || t_with("gallery.confirmed", &[("count", &count.get().to_string())])}</p>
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
    /// Fails at once, with the text of this key.
    Fails(&'static str),
}

/// One state of the dialog without form content, with how often it was confirmed. The texts are
/// keys of the language files.
#[component]
fn DialogExample(
    caption: &'static str,
    opener: &'static str,
    heading: &'static str,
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
            <figcaption>{t(caption)}</figcaption>
            <Button
                label=t(opener)
                on_press=move |()| {
                    error.set(None);
                    open.set(true);
                }
            />
            <Confirmed count=confirmations/>
            <Dialog
                open=open
                title=t(heading)
                text=t(text)
                confirm_label=t(confirm_label)
                cancel_label=t("gallery.cancel")
                on_confirm=move |()| {
                    confirmations.update(|count| *count += 1);
                    match answer {
                        Answer::Closes => open.set(false),
                        Answer::Waits => loading.set(true),
                        Answer::Fails(message) => error.set(Some(t(message))),
                    }
                }
                on_cancel=move |()| open.set(false)
                loading=loading
                error=error
            />
        </figure>
    }
}

/// One state of the card. Without a state text it shows its content. The texts are keys of the
/// language files.
#[component]
fn CardExample(
    caption: &'static str,
    heading: &'static str,
    #[prop(optional)] content: Option<&'static str>,
    #[prop(optional)] loading: Option<&'static str>,
    #[prop(optional)] error: Option<&'static str>,
    #[prop(optional)] empty: Option<&'static str>,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <Card
                title=t(heading)
                loading=loading.map(t)
                error=error.map(t)
                empty=empty.map(t)
                hidden=hidden
            >
                <p>{content.map(t)}</p>
            </Card>
        </figure>
    }
}

/// One kind or state of the badge. `caption` and `text` are keys of the language files.
#[component]
fn BadgeExample(
    caption: &'static str,
    text: &'static str,
    #[prop(optional)] kind: BadgeKind,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <Badge text=t(text) kind=kind hidden=hidden/>
        </figure>
    }
}

/// A cell that holds only text.
fn cell(text: String) -> ViewFn {
    ViewFn::from(move || text.clone())
}

fn risk_columns() -> Vec<TextProp> {
    vec![t("gallery.risk").into(), t("gallery.status").into()]
}

/// Two risks, each with its status as a badge.
fn risk_rows() -> Vec<Vec<ViewFn>> {
    [
        ("gallery.risk.supplier", "gallery.treated", BadgeKind::Good),
        ("gallery.risk.patches", "gallery.open", BadgeKind::Warning),
    ]
    .into_iter()
    .map(|(risk, status, kind)| {
        vec![
            cell(t(risk)),
            ViewFn::from(move || view! { <Badge text=t(status) kind=kind/> }),
        ]
    })
    .collect()
}

/// One state of the table. The texts are keys of the language files.
#[component]
fn TableExample(
    caption: &'static str,
    name: &'static str,
    #[prop(optional)] rows: Vec<Vec<ViewFn>>,
    #[prop(default = "gallery.no-risks")] empty_text: &'static str,
    #[prop(optional)] loading: Option<&'static str>,
    #[prop(optional)] error: Option<&'static str>,
) -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <Table
                name=t(name)
                columns=risk_columns()
                rows=rows
                empty_text=t(empty_text)
                loading=loading.map(t)
                error=error.map(t)
            />
        </figure>
    }
}

/// A table with more columns than a page has room for.
#[component]
fn WideTableExample() -> impl IntoView {
    let columns = [
        "gallery.wide.reference",
        "gallery.wide.person",
        "gallery.wide.department",
        "gallery.wide.last-review",
        "gallery.wide.next-review",
        "gallery.wide.likelihood-before",
        "gallery.wide.impact-before",
        "gallery.wide.likelihood-after",
        "gallery.wide.impact-after",
    ];
    let row = vec![
        cell(t("gallery.wide.entry")),
        cell(t("gallery.wide.owner")),
        cell(t("gallery.wide.operations")),
        cell("2026-03-02".into()),
        cell("2027-03-02".into()),
        cell(t("gallery.wide.possible")),
        cell(t("gallery.wide.severe")),
        cell(t("gallery.wide.unlikely")),
        cell(t("gallery.wide.moderate")),
    ];

    view! {
        <figure class="example">
            <figcaption>{t("gallery.wide")}</figcaption>
            <Table
                name=t("gallery.register")
                columns=columns.into_iter().map(|key| t(key).into()).collect()
                rows=vec![row]
                empty_text=t("gallery.register.empty")
            />
        </figure>
    }
}

/// Its texts appear nowhere else, so that it shows if any of them reaches the page.
#[component]
fn HiddenTableExample() -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <Table
                name=t("gallery.retired")
                columns=vec![t("gallery.retired.code").into(), t("gallery.retired.date").into()]
                rows=vec![vec![cell(t("gallery.retired.entry")), cell("2019-04-01".into())]]
                empty_text=t("gallery.retired.empty")
                hidden=true
            />
        </figure>
    }
}

/// A field that shows what its caller got.
#[component]
fn SampleTextFieldExample() -> impl IntoView {
    let value = RwSignal::new(t("gallery.initial-text"));
    let received = RwSignal::new(String::new());

    view! {
        <figure class="example">
            <figcaption>{t("gallery.value")}</figcaption>
            <TextField
                label=t("gallery.field-sample")
                value=value
                on_input=move |text: String| {
                    received.set(text.clone());
                    value.set(text);
                }
            />
            <p>{move || t_with("gallery.received", &[("text", &received.get())])}</p>
        </figure>
    }
}

/// One state of the text field. The texts are keys of the language files.
#[component]
fn TextFieldExample(
    caption: &'static str,
    label: &'static str,
    #[prop(optional)] text: Option<&'static str>,
    #[prop(optional)] hint: Option<&'static str>,
    #[prop(optional)] message: Option<&'static str>,
    #[prop(optional)] loading: bool,
    #[prop(optional)] readonly: bool,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    let value = RwSignal::new(text.map(t).unwrap_or_default());

    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <TextField
                label=t(label)
                value=value
                on_input=move |text: String| value.set(text)
                placeholder=hint.map(t).unwrap_or_default()
                message=message.map(t)
                loading=loading
                readonly=readonly
                disabled=disabled
                hidden=hidden
            />
        </figure>
    }
}

/// One state of the searchable select, with its choice and how often it told of one. The texts,
/// the options and the choice are keys of the language files.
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
    let value = RwSignal::new(choice.map(t));
    let picks = RwSignal::new(0_u32);

    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <SearchableSelect
                label=t(label)
                options=texts(options)
                value=value
                on_pick=move |option: String| {
                    picks.update(|count| *count += 1);
                    value.set(Some(option));
                }
                empty_text=t(empty_text)
                loading=loading.map(t)
                error=error.map(t)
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
            <figcaption>{t("gallery.in-dialog")}</figcaption>
            <Button label=t("gallery.assign.open") on_press=move |()| open.set(true)/>
            <Choice value=value picks=picks/>
            <Dialog
                open=open
                title=t("gallery.assign.title")
                text=t("gallery.assign.text")
                confirm_label=t("gallery.assign.confirm")
                cancel_label=t("gallery.cancel")
                on_confirm=move |()| open.set(false)
                on_cancel=move |()| open.set(false)
            >
                <SearchableSelect
                    label=t("gallery.new-owner")
                    options=texts(&[
                        "gallery.person.ana",
                        "gallery.person.banu",
                        "gallery.person.joana",
                    ])
                    value=value
                    on_pick=move |option: String| {
                        picks.update(|count| *count += 1);
                        value.set(Some(option));
                    }
                    empty_text=t("gallery.new-owner.none")
                />
            </Dialog>
        </figure>
    }
}

/// What the caller of an example select has been told.
#[component]
fn Choice(value: RwSignal<Option<String>>, picks: RwSignal<u32>) -> impl IntoView {
    let choice = move || value.get().unwrap_or_else(|| t("gallery.no-choice"));

    view! {
        <p>{move || t_with("gallery.choice", &[("choice", &choice())])}</p>
        <p>{move || t_with("gallery.picks", &[("count", &picks.get().to_string())])}</p>
    }
}

/// The texts of these keys.
fn texts(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|key| t(key)).collect()
}

/// One kind or state of the banner. Its caller hides it when it is closed. The texts are keys of
/// the language files.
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
            <figcaption>{t(caption)}</figcaption>
            <Banner
                text=t(text)
                kind=kind
                close_label=t(close_label)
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
            <figcaption>{t("gallery.hidden")}</figcaption>
            <Dialog
                open=false
                title=t("gallery.unopened.title")
                text=t("gallery.unopened.text")
                confirm_label=t("gallery.unopened.confirm")
                cancel_label=t("gallery.unopened.cancel")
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
            <figcaption>{t("gallery.error")}</figcaption>
            <Button label=t("gallery.toast.error.show") on_press=move |()| error.set(true)/>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.on-request")}</figcaption>
            <Button label=t("gallery.toast.info.show") on_press=move |()| info.set(true)/>
            <Button
                label=t("gallery.toast.remove")
                on_press=move |()| {
                    error.set(false);
                    info.set(false);
                }
            />
            <ToastStack>
                <Show when=move || error.get()>
                    <Toast
                        text=t("gallery.toast.error")
                        kind=MessageKind::Error
                        close_label=t("gallery.toast.error.close")
                        on_close=move |()| error.set(false)
                    />
                </Show>
                <Show when=move || info.get()>
                    <Toast
                        text=t("gallery.toast.info")
                        close_label=t("gallery.toast.info.close")
                        on_close=move |()| info.set(false)
                    />
                </Show>
            </ToastStack>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <Toast
                text=t("gallery.toast.hidden")
                close_label=t("gallery.toast.hidden.close")
                on_close=|()| {}
                hidden=true
            />
        </figure>
    }
}
