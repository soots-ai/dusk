//! The page of one procedure, at its own address.

use std::collections::BTreeMap;

use leptos::prelude::*;
use leptos_router::hooks::use_params_map;
use serde::Deserialize;

use super::{
    super::{packs::described, tasks::data::day},
    confirmation, fetch, Trouble,
};
use crate::{
    components::{card::Card, empty_state::EmptyState},
    i18n::{t, t_with},
    icons::Icon,
    page_states::{load, PageStates, State},
    Page,
};

/// The texts of the pack, by the code of their language.
type Words = BTreeMap<String, String>;

#[derive(Clone, Deserialize)]
struct Procedure {
    name: String,
    version: String,
    /// The email address.
    owner: String,
    sponsor: Option<String>,
    /// The day in UTC, as `YYYY-MM-DD`.
    started_on: String,
    plan: Plan,
}

#[derive(Clone, Deserialize)]
struct Plan {
    phases: Vec<Phase>,
    work_packages: Vec<WorkPackage>,
}

#[derive(Clone, Deserialize)]
struct Phase {
    id: String,
    title: Words,
}

#[derive(Clone, Deserialize)]
struct WorkPackage {
    phase: Option<String>,
    title: Words,
}

#[component]
pub fn Opened() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| params.with(|params| params.get("name").unwrap_or_default()));
    // A page of its own for each procedure that the address names.
    move || {
        let id = id.get();
        view! { <One id=id/> }
    }
}

#[component]
fn One(id: String) -> impl IntoView {
    let procedure = RwSignal::new(None::<Result<Procedure, Trouble>>);
    let id = String::from(js_sys::encode_uri_component(&id));
    let address = StoredValue::new(format!("/api/procedures/{id}"));
    let retry = load(move || fetch::<Procedure>(address.get_value()), procedure);
    let state = Signal::derive(move || {
        procedure.with(|procedure| match procedure {
            None => State::Loading,
            Some(Ok(_)) => State::Ready,
            Some(Err(Trouble::Failed)) => State::Failed,
            Some(Err(_)) => State::Empty,
        })
    });
    let ready = Memo::new(move |_| state.get() == State::Ready);

    view! {
        {move || {
            let found = ready.get().then(|| procedure.get_untracked()).flatten();
            match found {
                Some(Ok(procedure)) => shown(procedure).into_any(),
                _ => {
                    view! {
                        <Page title=t("procedures.one.title")/>
                        <PageStates
                            state=state
                            on_retry=retry.run
                            retrying=retry.busy
                            empty=unknown
                        />
                    }
                        .into_any()
                }
            }
        }}
        {confirmation()}
    }
}

/// What shows for an address that names no procedure that the person may view.
fn unknown() -> impl IntoView {
    view! {
        <EmptyState
            icon=Icon::ListChecks
            title=t("procedures.one.unknown.title")
            text=t("procedures.one.unknown.text")
        />
    }
}

/// The facts of the procedure, and its work packages by phase.
fn shown(procedure: Procedure) -> impl IntoView {
    let Procedure {
        name,
        version,
        owner,
        sponsor,
        started_on,
        plan,
    } = procedure;
    let description = t_with("procedures.one.version", &[("value", &version)]);
    let sponsor = sponsor.unwrap_or_else(|| t("procedures.sponsor.none"));
    let facts = StoredValue::new([
        ("procedures.one.owner", owner),
        ("procedures.one.sponsor", sponsor),
        ("procedures.one.started-on", day(&started_on)),
    ]);
    let facts = move || {
        facts
            .get_value()
            .into_iter()
            .map(|(key, value)| {
                view! {
                    <div>
                        <dt>{t(key)}</dt>
                        <dd>{value}</dd>
                    </div>
                }
            })
            .collect_view()
    };
    let packages = |phase: Option<&str>| {
        plan.work_packages
            .iter()
            .filter(|package| package.phase.as_deref() == phase)
            .map(|package| described(&package.title))
            .collect::<Vec<_>>()
    };
    let listed = |title: String, packages: Vec<String>| {
        let items = move || {
            let packages = packages.clone().into_iter();
            packages
                .map(|package| view! { <li>{package}</li> })
                .collect_view()
        };
        view! {
            <Card title=title>
                <ul class="package-list">{items()}</ul>
            </Card>
        }
    };
    let phases = plan
        .phases
        .iter()
        .map(|phase| listed(described(&phase.title), packages(Some(&phase.id))))
        .collect_view();
    let loose = packages(None);
    let loose = (!loose.is_empty()).then(|| listed(t("procedures.one.packages"), loose));

    view! {
        <Page title=name description=description/>
        <div class="procedures">
            <Card title=t("procedures.one.about")>
                <dl class="start-review">{facts()}</dl>
            </Card>
            {loose}
            {phases}
        </div>
    }
}
