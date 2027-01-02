//! Every component of the library in every state that applies, for development.
//! Only built with the Cargo feature `gallery`.

use leptos::{prelude::*, text_prop::TextProp};

use crate::{
    components::{
        badge::{Badge, BadgeKind},
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        card::Card,
        checkbox::Checkbox,
        date_field::DateField,
        dialog::Dialog,
        empty_state::EmptyState,
        file_field::FileField,
        loading::Loading,
        menu::{Entry, Menu},
        nav_link::NavLink,
        page_header::PageHeader,
        page_help::{PageHelp, Part},
        person::Person,
        progress_bar::ProgressBar,
        searchable_select::SearchableSelect,
        select::Select,
        side_panel::{Back, SidePanel},
        table::{Search, SearchField, Table, Value},
        tabs::{Tab, Tabs},
        text_area::TextArea,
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
        <OpenerExample/>
        <ButtonExample caption="gallery.loading" label="gallery.send" loading=true/>
        <ButtonExample caption="gallery.disabled" label="gallery.delete" disabled=true/>
        <ButtonExample caption="gallery.hidden" label="gallery.archive" hidden=true/>
        <ButtonExample caption="gallery.filled" label="gallery.save"/>
        <ButtonExample caption="gallery.outlined" label="gallery.save" kind=ButtonKind::Outlined/>
        <ButtonExample caption="gallery.quiet" label="gallery.save" kind=ButtonKind::Quiet/>
        <ButtonExample caption="gallery.filled-small" label="gallery.save" small=true/>
        <ButtonExample
            caption="gallery.outlined-small"
            label="gallery.save"
            kind=ButtonKind::Outlined
            small=true
        />
        <ButtonExample
            caption="gallery.quiet-small"
            label="gallery.save"
            kind=ButtonKind::Quiet
            small=true
        />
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
        <CardHeadExamples/>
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
        <BadgeExample caption="gallery.information" text="gallery.in-progress" kind=BadgeKind::Info/>
        <BadgeExample caption="gallery.accent" text="gallery.chosen" kind=BadgeKind::Accent/>
        <BadgeExample
            caption="gallery.outlined"
            text="gallery.not-started"
            kind=BadgeKind::Outlined
        />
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
        <SupplierListExamples/>
        <SearchFieldExample/>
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
        <h2>{t("gallery.checkbox")}</h2>
        <CheckboxExamples/>
        <h2>{t("gallery.plain-select")}</h2>
        <CountrySelectExamples/>
        <h2>{t("gallery.text-area")}</h2>
        <TextAreaExamples/>
        <h2>{t("gallery.date-field")}</h2>
        <DateFieldExamples/>
        <h2>{t("gallery.file-field")}</h2>
        <FileFieldExamples/>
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
            icon=Icon::CircleCheck
        />
        <BannerExample
            caption="gallery.warning"
            kind=MessageKind::Warning
            text="gallery.banner.warning"
            close_label="gallery.banner.warning.close"
            icon=Icon::TriangleAlert
        />
        <BannerExample
            caption="gallery.info"
            kind=MessageKind::Info
            text="gallery.banner.info"
            close_label="gallery.banner.info.close"
            icon=Icon::Info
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
        <h2>{t("gallery.loading-state")}</h2>
        <LoadingExamples/>
        <h2>{t("gallery.side-panel")}</h2>
        <SidePanelExamples/>
        <h2>{t("gallery.page-help")}</h2>
        <PageHelpExamples/>
        <h2>{t("gallery.progress-bar")}</h2>
        <ProgressBarExample caption="gallery.nothing-done" name="gallery.supplier-checks" value=0/>
        <ProgressBarExample caption="gallery.partly-done" name="gallery.contract-reviews" value=40/>
        <ProgressBarExample caption="gallery.all-done" name="gallery.risk-treatment" value=100/>
        <ProgressBarExample
            caption="gallery.hidden"
            name="gallery.old-checks"
            value=60
            hidden=true
        />
        <h2>{t("gallery.person")}</h2>
        <PersonExample
            caption="gallery.short-name"
            name="gallery.person.ana"
            initials="gallery.initials.ana"
        />
        <PersonExample
            caption="gallery.long-name"
            name="gallery.person.maximiliana"
            initials="gallery.initials.maximiliana"
        />
        <PersonExample
            caption="gallery.hidden"
            name="gallery.person.pieter"
            initials="gallery.initials.pieter"
            hidden=true
        />
        <h2>{t("gallery.menu")}</h2>
        <MenuExamples/>
    }
}

/// The value the caller of an example control holds, and how often it was told of one.
#[component]
fn Reported(#[prop(into)] value: Signal<String>, reports: RwSignal<u32>) -> impl IntoView {
    view! {
        <p>{move || t_with("gallery.value-is", &[("text", &value.get())])}</p>
        <p>{move || t_with("gallery.reports", &[("count", &reports.get().to_string())])}</p>
    }
}

/// The checkbox in each of its states.
#[component]
fn CheckboxExamples() -> impl IntoView {
    view! {
        <CheckboxExample caption="gallery.normal" label="gallery.notify-owner"/>
        <CheckboxExample
            caption="gallery.disabled"
            label="gallery.notify-auditor"
            on=true
            disabled=true
        />
        <CheckboxExample
            caption="gallery.read-only"
            label="gallery.notify-sponsor"
            on=true
            readonly=true
        />
        <CheckboxExample
            caption="gallery.error"
            label="gallery.accept-terms"
            message="gallery.accept-terms.message"
        />
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <Checkbox
                label=t("gallery.notify-board")
                value=false
                on_change=|_| {}
                hidden=true
            />
        </figure>
    }
}

/// One state of the checkbox. The texts are keys of the language files.
#[component]
fn CheckboxExample(
    caption: &'static str,
    label: &'static str,
    #[prop(optional)] on: bool,
    #[prop(optional)] message: Option<&'static str>,
    #[prop(optional)] readonly: bool,
    #[prop(optional)] disabled: bool,
) -> impl IntoView {
    let value = RwSignal::new(on);
    let reports = RwSignal::new(0_u32);
    let shown = Signal::derive(move || {
        t(if value.get() {
            "gallery.on"
        } else {
            "gallery.off"
        })
    });

    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <Checkbox
                label=t(label)
                value=value
                on_change=move |on: bool| {
                    reports.update(|count| *count += 1);
                    value.set(on);
                }
                message=message.map(t)
                readonly=readonly
                readonly_text=readonly.then(|| t("gallery.cannot-change"))
                disabled=disabled
            />
            <Reported value=shown reports=reports/>
        </figure>
    }
}

/// The options of the example selects.
const COUNTRIES: [&str; 3] = [
    "gallery.country.belgium",
    "gallery.country.germany",
    "gallery.country.portugal",
];

/// The select in each of its states.
#[component]
fn CountrySelectExamples() -> impl IntoView {
    view! {
        <CountrySelectExample
            caption="gallery.normal"
            label="gallery.country"
            choice="gallery.country.belgium"
        />
        <CountrySelectExample
            caption="gallery.disabled"
            label="gallery.old-country"
            choice="gallery.country.germany"
            disabled=true
        />
        <CountrySelectExample
            caption="gallery.read-only"
            label="gallery.home-country"
            choice="gallery.country.portugal"
            readonly=true
        />
        <CountrySelectExample
            caption="gallery.error"
            label="gallery.delivery-country"
            choice="gallery.country.belgium"
            message="gallery.delivery-country.message"
        />
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <Select
                label=t("gallery.former-country")
                options=texts(&COUNTRIES)
                value={None::<String>}
                on_change=|_| {}
                hidden=true
            />
        </figure>
    }
}

/// One state of the select. The texts and the choice are keys of the language files.
#[component]
fn CountrySelectExample(
    caption: &'static str,
    label: &'static str,
    choice: &'static str,
    #[prop(optional)] message: Option<&'static str>,
    #[prop(optional)] readonly: bool,
    #[prop(optional)] disabled: bool,
) -> impl IntoView {
    let value = RwSignal::new(Some(t(choice)));
    let reports = RwSignal::new(0_u32);
    let shown = Signal::derive(move || value.get().unwrap_or_else(|| t("gallery.no-choice")));

    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <Select
                label=t(label)
                options=texts(&COUNTRIES)
                value=value
                on_change=move |option: String| {
                    reports.update(|count| *count += 1);
                    value.set(Some(option));
                }
                message=message.map(t)
                readonly=readonly
                readonly_text=readonly.then(|| t("gallery.cannot-change"))
                disabled=disabled
            />
            <Reported value=shown reports=reports/>
        </figure>
    }
}

/// The text area in each of its states.
#[component]
fn TextAreaExamples() -> impl IntoView {
    view! {
        <TextAreaExample caption="gallery.normal" label="gallery.notes"/>
        <TextAreaExample
            caption="gallery.disabled"
            label="gallery.old-notes"
            text="gallery.old-notes.value"
            disabled=true
        />
        <TextAreaExample
            caption="gallery.read-only"
            label="gallery.agreed-notes"
            text="gallery.agreed-notes.value"
            readonly=true
        />
        <TextAreaExample
            caption="gallery.error"
            label="gallery.change-reason"
            text="gallery.change-reason.value"
            message="gallery.change-reason.message"
        />
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <TextArea
                label=t("gallery.former-notes")
                value=String::new()
                on_input=|_| {}
                hidden=true
            />
        </figure>
    }
}

/// One state of the text area. The texts are keys of the language files.
#[component]
fn TextAreaExample(
    caption: &'static str,
    label: &'static str,
    #[prop(optional)] text: Option<&'static str>,
    #[prop(optional)] message: Option<&'static str>,
    #[prop(optional)] readonly: bool,
    #[prop(optional)] disabled: bool,
) -> impl IntoView {
    let value = RwSignal::new(text.map(t).unwrap_or_default());
    let reports = RwSignal::new(0_u32);

    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <TextArea
                label=t(label)
                value=value
                on_input=move |text: String| {
                    reports.update(|count| *count += 1);
                    value.set(text);
                }
                message=message.map(t)
                readonly=readonly
                disabled=disabled
            />
            <Reported value=value reports=reports/>
        </figure>
    }
}

/// The date field in each of its states.
#[component]
fn DateFieldExamples() -> impl IntoView {
    view! {
        <DateFieldExample caption="gallery.normal" label="gallery.start-date" date="2026-03-14"/>
        <DateFieldExample
            caption="gallery.disabled"
            label="gallery.old-end-date"
            date="2025-12-31"
            disabled=true
        />
        <DateFieldExample
            caption="gallery.read-only"
            label="gallery.signing-date"
            date="2026-01-15"
            readonly=true
        />
        <DateFieldExample
            caption="gallery.error"
            label="gallery.end-date"
            date="2026-02-01"
            message="gallery.end-date.message"
        />
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <DateField
                label=t("gallery.former-date")
                value=String::new()
                on_input=|_| {}
                hidden=true
            />
        </figure>
    }
}

/// One state of the date field. The texts are keys of the language files.
#[component]
fn DateFieldExample(
    caption: &'static str,
    label: &'static str,
    date: &'static str,
    #[prop(optional)] message: Option<&'static str>,
    #[prop(optional)] readonly: bool,
    #[prop(optional)] disabled: bool,
) -> impl IntoView {
    let value = RwSignal::new(date.to_string());
    let reports = RwSignal::new(0_u32);

    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <DateField
                label=t(label)
                value=value
                on_input=move |date: String| {
                    reports.update(|count| *count += 1);
                    value.set(date);
                }
                message=message.map(t)
                readonly=readonly
                readonly_text=readonly.then(|| t("gallery.cannot-change"))
                disabled=disabled
            />
            <Reported value=value reports=reports/>
        </figure>
    }
}

/// The file field in each of its states.
#[component]
fn FileFieldExamples() -> impl IntoView {
    view! {
        <FileFieldExample caption="gallery.normal" label="gallery.contract-file"/>
        <FileFieldExample
            caption="gallery.disabled"
            label="gallery.old-contract-file"
            file="gallery.old-contract-file.value"
            disabled=true
        />
        <FileFieldExample
            caption="gallery.read-only"
            label="gallery.signed-contract-file"
            file="gallery.signed-contract-file.value"
            readonly=true
        />
        <FileFieldExample
            caption="gallery.error"
            label="gallery.certificate-file"
            message="gallery.certificate-file.message"
        />
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <FileField
                label=t("gallery.former-contract-file")
                button_text=t("gallery.choose-file")
                empty_text=t("gallery.no-file")
                value={None::<String>}
                on_pick=|_| {}
                hidden=true
            />
        </figure>
    }
}

/// One state of the file field. The texts and the file name are keys of the language files.
#[component]
fn FileFieldExample(
    caption: &'static str,
    label: &'static str,
    #[prop(optional)] file: Option<&'static str>,
    #[prop(optional)] message: Option<&'static str>,
    #[prop(optional)] readonly: bool,
    #[prop(optional)] disabled: bool,
) -> impl IntoView {
    let name = RwSignal::new(file.map(t));
    // Known for a file that was chosen here.
    let size = RwSignal::new(None::<f64>);
    let reports = RwSignal::new(0_u32);
    let shown = Signal::derive(move || match (name.get(), size.get()) {
        (Some(name), Some(size)) => t_with(
            "gallery.file-size",
            &[("text", &name), ("count", &size.to_string())],
        ),
        (Some(name), None) => name,
        (None, _) => t("gallery.no-choice"),
    });

    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <FileField
                label=t(label)
                button_text=t("gallery.choose-file")
                empty_text=t("gallery.no-file")
                value=name
                on_pick=move |file: web_sys::File| {
                    reports.update(|count| *count += 1);
                    name.set(Some(file.name()));
                    size.set(Some(file.size()));
                }
                message=message.map(t)
                readonly=readonly
                readonly_text=readonly.then(|| t("gallery.cannot-change"))
                disabled=disabled
            />
            <Reported value=shown reports=reports/>
        </figure>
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

/// The loading state, shown and hidden.
#[component]
fn LoadingExamples() -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{t("gallery.loading-state")}</figcaption>
            <Loading text=t("gallery.loading-suppliers")/>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <Loading text=t("gallery.loading-suppliers") hidden=true/>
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
    #[prop(optional)] kind: ButtonKind,
    #[prop(optional)] small: bool,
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
                kind=kind
                small=small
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

/// The cards that say more below the title or hold an action in their head.
#[component]
fn CardHeadExamples() -> impl IntoView {
    let planned = RwSignal::new(0_u32);

    view! {
        <figure class="example">
            <figcaption>{t("gallery.description-and-actions")}</figcaption>
            <Card
                title=t("gallery.audit.title")
                description=Some(t("gallery.audit.description"))
                action=move || {
                    view! {
                        <Button
                            label=t("gallery.audit.plan")
                            on_press=move |()| planned.update(|count| *count += 1)
                            kind=ButtonKind::Outlined
                        />
                    }
                }
            >
                <p>{t("gallery.audit.content")}</p>
            </Card>
            <p>{move || t_with("gallery.audit.planned", &[("count", &planned.get().to_string())])}</p>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.description-only")}</figcaption>
            <Card
                title=t("gallery.notes-card.title")
                description=Some(t("gallery.notes-card.description"))
            >
                <p>{t("gallery.notes-card.content")}</p>
            </Card>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.one-action")}</figcaption>
            <Card
                title=t("gallery.files-card.title")
                action=|| {
                    view! {
                        <Button
                            label=t("gallery.files-card.add")
                            on_press=|()| {}
                            kind=ButtonKind::Outlined
                        />
                    }
                }
            >
                <p>{t("gallery.files-card.content")}</p>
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

/// A button whose picture follows what it has opened.
#[component]
fn OpenerExample() -> impl IntoView {
    let open = RwSignal::new(false);
    let icon = Signal::derive(move || {
        Some(if open.get() {
            Icon::ChevronUp
        } else {
            Icon::SlidersHorizontal
        })
    });

    view! {
        <figure class="example">
            <figcaption>{t("gallery.changing-icon")}</figcaption>
            <Button
                label=t("gallery.options")
                icon=icon
                kind=ButtonKind::Outlined
                attr:aria-expanded=move || open.get().to_string()
                on_press=move |()| open.update(|open| *open = !*open)
            />
        </figure>
    }
}

/// A search field whose caller does the search.
#[component]
fn SearchFieldExample() -> impl IntoView {
    let query = RwSignal::new(String::new());

    view! {
        <figure class="example">
            <figcaption>{t("gallery.search-alone")}</figcaption>
            <SearchField
                label=t("gallery.list.search")
                placeholder=t("gallery.list.search")
                value=query
                on_input=move |text| query.set(text)
            />
            <p>{move || query.get()}</p>
        </figure>
    }
}

/// The suppliers of the example list: the name, how many systems, the status and its kind.
const SUPPLIERS: [(&str, u32, &str, BadgeKind); 5] = [
    (
        "gallery.list.delta",
        10,
        "gallery.list.approved",
        BadgeKind::Good,
    ),
    (
        "gallery.list.beta",
        2,
        "gallery.list.approved",
        BadgeKind::Good,
    ),
    (
        "gallery.list.cedar",
        10,
        "gallery.list.hosting-review",
        BadgeKind::Warning,
    ),
    (
        "gallery.list.acme",
        9,
        "gallery.list.on-trial",
        BadgeKind::Neutral,
    ),
    (
        "gallery.list.beta-capital",
        100,
        "gallery.list.on-trial",
        BadgeKind::Neutral,
    ),
];

/// The table that sorts and searches: with rows, without rows and hidden by its caller.
#[component]
fn SupplierListExamples() -> impl IntoView {
    view! {
        <SupplierListExample
            caption="gallery.sorted-searched"
            name="gallery.list"
            search="gallery.list.search"
            suppliers=&SUPPLIERS
        />
        <SupplierListExample
            caption="gallery.searched-empty"
            name="gallery.new-list"
            search="gallery.new-list.search"
            suppliers=&[]
        />
        <SupplierListExample
            caption="gallery.hidden"
            name="gallery.old-list"
            search="gallery.old-list.search"
            suppliers=&SUPPLIERS
            hidden=true
        />
    }
}

/// One state of the table with sorting and searching. The texts are keys of the language files.
#[component]
fn SupplierListExample(
    caption: &'static str,
    name: &'static str,
    search: &'static str,
    suppliers: &'static [(&'static str, u32, &'static str, BadgeKind)],
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    let rows: Vec<Vec<ViewFn>> = suppliers
        .iter()
        .map(|&(supplier, systems, status, kind)| {
            vec![
                cell(t(supplier)),
                cell(systems.to_string()),
                ViewFn::from(move || view! { <Badge text=t(status) kind=kind/> }),
            ]
        })
        .collect();
    let values: Vec<Vec<Value>> = suppliers
        .iter()
        .map(|&(supplier, systems, status, _)| {
            vec![
                Value::Text(t(supplier)),
                Value::Number(systems.into()),
                Value::Text(t(status)),
            ]
        })
        .collect();

    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <Table
                name=t(name)
                columns=vec![
                    t("gallery.supplier").into(),
                    t("gallery.systems").into(),
                    t("gallery.status").into(),
                ]
                rows=rows
                empty_text=t("gallery.no-suppliers")
                sortable=vec![0, 1]
                search=Search::new(t(search), t("gallery.search"), t("gallery.list.none"))
                values=values
                hidden=hidden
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
    #[prop(optional)] icon: Option<Icon>,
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
                nostrip:icon=icon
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

/// The side panel: one that shows one thing after another, one with only a title and a body, and
/// one that its caller keeps closed.
#[component]
fn SidePanelExamples() -> impl IntoView {
    view! {
        <SupplierPanelExample/>
        <NoticePanelExample/>
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <SidePanel
                open=false
                title=t("gallery.old-supplier.title")
                close_label=t("gallery.close-panel")
                on_close=|()| {}
            >
                <p>{t("gallery.old-supplier.text")}</p>
            </SidePanel>
        </figure>
    }
}

/// What the panel of the supplier shows.
#[derive(Clone, Copy)]
enum Shown {
    Supplier,
    Contract,
    Owner,
}

/// A panel that leads from a supplier to its contract and on to the owner, and back.
#[component]
fn SupplierPanelExample() -> impl IntoView {
    let open = RwSignal::new(false);
    let shown = RwSignal::new(Shown::Supplier);
    let note = RwSignal::new(String::new());
    let title = move || match shown.get() {
        Shown::Supplier => t("gallery.acme.title"),
        Shown::Contract => t("gallery.hosting-contract.title"),
        Shown::Owner => t("gallery.service-owner.title"),
    };
    let description = Signal::derive(move || {
        Some(match shown.get() {
            Shown::Supplier => t("gallery.acme.description"),
            Shown::Contract => t("gallery.hosting-contract.description"),
            Shown::Owner => t("gallery.service-owner.description"),
        })
    });
    let back = Signal::derive(move || match shown.get() {
        Shown::Supplier => None,
        Shown::Contract => Some(Back::new(t("gallery.acme.back"))),
        Shown::Owner => Some(
            Back::new(t("gallery.hosting-contract.back"))
                .steps(t_with("gallery.steps-back", &[("count", "2")])),
        ),
    });
    let footer = ViewFn::from(move || {
        view! {
            <Button
                label=t("gallery.acme.archive")
                on_press=|()| {}
                kind=ButtonKind::Outlined
            />
            <Button label=t("gallery.acme.done") on_press=move |()| open.set(false)/>
        }
    });

    view! {
        <figure class="example">
            <figcaption>{t("gallery.with-back-trail")}</figcaption>
            <Button
                label=t("gallery.acme.open")
                on_press=move |()| {
                    shown.set(Shown::Supplier);
                    open.set(true);
                }
            />
            <SidePanel
                open=open
                title=title
                description=description
                close_label=t("gallery.close-panel")
                on_close=move |()| open.set(false)
                back=back
                on_back=Callback::new(move |()| {
                    shown
                        .update(|shown| {
                            *shown = match shown {
                                Shown::Owner => Shown::Contract,
                                Shown::Contract | Shown::Supplier => Shown::Supplier,
                            };
                        });
                })
                footer=footer
            >
                {move || match shown.get() {
                    Shown::Supplier => {
                        view! {
                            <TextField
                                label=t("gallery.note")
                                value=note
                                on_input=move |text: String| note.set(text)
                            />
                            <Button
                                label=t("gallery.hosting-contract.show")
                                on_press=move |()| shown.set(Shown::Contract)
                            />
                        }
                            .into_any()
                    }
                    Shown::Contract => {
                        view! {
                            <Button
                                label=t("gallery.service-owner.show")
                                on_press=move |()| shown.set(Shown::Owner)
                            />
                            <div>
                                {(1..=40)
                                    .map(|clause| {
                                        let clause = clause.to_string();
                                        view! {
                                            <p>{t_with("gallery.clause", &[("count", &clause)])}</p>
                                        }
                                    })
                                    .collect_view()}
                            </div>
                        }
                            .into_any()
                    }
                    Shown::Owner => view! { <p>{t("gallery.service-owner.text")}</p> }.into_any(),
                }}
            </SidePanel>
        </figure>
    }
}

/// The page help: with parts, without them and one that its caller hides. Each one that shows
/// stands in an area of its own.
#[component]
fn PageHelpExamples() -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{t("gallery.with-parts")}</figcaption>
            <div class="help-area">
                <PageHelp
                    name=t("gallery.help-suppliers")
                    title=t("gallery.help-suppliers.title")
                    intro=t("gallery.help-suppliers.intro")
                    close_label=t("gallery.close-help")
                    parts=vec![
                        Part::new(
                            t("gallery.help-suppliers.contracts"),
                            t("gallery.help-suppliers.contracts.text"),
                        ),
                        Part::new(
                            t("gallery.help-suppliers.checks"),
                            t("gallery.help-suppliers.checks.text"),
                        ),
                    ]
                />
            </div>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.without-parts")}</figcaption>
            <div class="help-area">
                <PageHelp
                    name=t("gallery.help-reports")
                    title=t("gallery.help-reports.title")
                    intro=t("gallery.help-reports.intro")
                    close_label=t("gallery.close-help")
                />
            </div>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <PageHelp
                name=t("gallery.old-help")
                title=t("gallery.old-help.title")
                intro=t("gallery.old-help.intro")
                close_label=t("gallery.close-help")
                hidden=true
            />
        </figure>
    }
}

/// One state of the progress bar. `caption` and `name` are keys of the language files.
#[component]
fn ProgressBarExample(
    caption: &'static str,
    name: &'static str,
    value: i32,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <ProgressBar name=t(name) value=value hidden=hidden/>
        </figure>
    }
}

/// One state of the person. The texts are keys of the language files.
#[component]
fn PersonExample(
    caption: &'static str,
    name: &'static str,
    initials: &'static str,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <Person name=t(name) initials=t(initials) hidden=hidden/>
        </figure>
    }
}

/// A panel with a title and a body only.
#[component]
fn NoticePanelExample() -> impl IntoView {
    let open = RwSignal::new(false);

    view! {
        <figure class="example">
            <figcaption>{t("gallery.title-and-body")}</figcaption>
            <Button label=t("gallery.notice.open") on_press=move |()| open.set(true)/>
            <SidePanel
                open=open
                title=t("gallery.notice.title")
                close_label=t("gallery.close-panel")
                on_close=move |()| open.set(false)
            >
                <p>{t("gallery.notice.text")}</p>
            </SidePanel>
        </figure>
    }
}

/// What the caller of an example menu keeps: the text of the entry that last ran, and how often
/// one ran.
#[derive(Clone, Copy)]
struct Ran {
    last: RwSignal<Option<&'static str>>,
    runs: RwSignal<u32>,
}

impl Ran {
    fn new() -> Self {
        Self {
            last: RwSignal::new(None),
            runs: RwSignal::new(0),
        }
    }

    /// Notes that the entry with this text ran.
    fn note(self, entry: &'static str) {
        self.last.set(Some(entry));
        self.runs.update(|count| *count += 1);
    }
}

#[component]
fn Chosen(ran: Ran) -> impl IntoView {
    let last = move || t(ran.last.get().unwrap_or("gallery.nothing-chosen"));

    view! {
        <p>{move || t_with("gallery.chosen", &[("choice", &last())])}</p>
        <p>{move || t_with("gallery.runs", &[("count", &ran.runs.get().to_string())])}</p>
    }
}

/// The drop down menu: of texts only, with people, in a side panel and one that its caller hides.
#[component]
fn MenuExamples() -> impl IntoView {
    const FILE: [&str; 3] = ["gallery.rename", "gallery.duplicate", "gallery.archive"];
    const PEOPLE: [(&str, &str, &str); 2] = [
        (
            "gallery.person.marit",
            "gallery.role.marit",
            "gallery.initials.marit",
        ),
        (
            "gallery.person.hanna",
            "gallery.role.hanna",
            "gallery.initials.hanna",
        ),
    ];
    const ORDER: [&str; 2] = ["gallery.print", "gallery.cancel-order"];
    let file = Ran::new();
    let person = Ran::new();
    let order = Ran::new();
    let open = RwSignal::new(false);

    view! {
        <figure class="example">
            <figcaption>{t("gallery.normal")}</figcaption>
            <Menu
                label=t("gallery.actions")
                entries=FILE.map(|key| Entry::new(t(key))).to_vec()
                on_choose=move |at: usize| file.note(FILE[at])
            />
            <Chosen ran=file/>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.with-person")}</figcaption>
            <Menu
                label=t("gallery.person.tessa")
                second=t("gallery.role.tessa")
                initials=t("gallery.initials.tessa")
                entries=PEOPLE
                    .map(|(name, role, initials)| {
                        Entry::new(t(name)).second(t(role)).initials(t(initials))
                    })
                    .to_vec()
                on_choose=move |at: usize| person.note(PEOPLE[at].0)
            />
            <Chosen ran=person/>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.in-side-panel")}</figcaption>
            <Button label=t("gallery.order.open") on_press=move |()| open.set(true)/>
            <SidePanel
                open=open
                title=t("gallery.order.title")
                close_label=t("gallery.close-panel")
                on_close=move |()| open.set(false)
            >
                <Menu
                    label=t("gallery.order.actions")
                    entries=ORDER.map(|key| Entry::new(t(key))).to_vec()
                    on_choose=move |at: usize| order.note(ORDER[at])
                />
                <Button label=t("gallery.order.show") on_press=|()| {}/>
                <Chosen ran=order/>
            </SidePanel>
        </figure>
        <figure class="example">
            <figcaption>{t("gallery.hidden")}</figcaption>
            <Menu
                label=t("gallery.old-actions")
                entries=vec![Entry::new(t("gallery.rename"))]
                on_choose=|_| {}
                hidden=true
            />
        </figure>
    }
}
