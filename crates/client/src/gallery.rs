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
    i18n::{t, t_with},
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
        <h2>{t("gallery.nav-link")}</h2>
        <NavLinkExample caption="gallery.normal" href="/tasks" label="gallery.open-tasks"/>
        <NavLinkExample
            caption="gallery.current"
            href="/gallery"
            label="gallery.this-gallery"
            current=true
        />
        <NavLinkExample
            caption="gallery.hidden"
            href="/reports"
            label="gallery.old-reports"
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
    }
}

/// One state of the navigation link, on the surface of the navigation. `caption` and `label` are
/// keys of the language files.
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
            <figcaption>{t(caption)}</figcaption>
            <div class="nav-ground">
                <NavLink href=href label=t(label) current=current hidden=hidden/>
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
