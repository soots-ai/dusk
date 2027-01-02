//! `/tasks`: the list, split into mine, the team's and the unassigned ones. `/tasks/<id>` opens
//! the drawer of one.

use leptos::{prelude::*, text_prop::TextProp};
use leptos_router::hooks::use_location;

use super::{
    add::AddForm,
    data::{day, load, Status, Task, Tasks as Loaded},
    panel::Panel,
};
use crate::{
    capability::Capability,
    components::{
        badge::{Badge, BadgeKind},
        button::{Button, ButtonKind},
        empty_state::EmptyState,
        table::Table,
        tabs::{Tab, Tabs},
    },
    i18n::t,
    icons::Icon,
    no_pack::NothingStarted,
    page_states::{PageStates, State},
    Page,
};

/// Which tasks the list holds, in the order of the tabs.
#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Mine,
    Team,
    Unassigned,
}

impl Scope {
    const ALL: [Self; 3] = [Self::Mine, Self::Team, Self::Unassigned];

    fn key(self) -> &'static str {
        match self {
            Self::Mine => "tasks.mine",
            Self::Team => "tasks.team",
            Self::Unassigned => "tasks.unassigned",
        }
    }

    fn holds(self, task: &Task) -> bool {
        match self {
            Self::Mine => task.mine,
            Self::Team => true,
            Self::Unassigned => task.owner.is_none(),
        }
    }
}

pub fn status_badge(status: Status) -> impl IntoView {
    let kind = match status {
        Status::open => BadgeKind::Outlined,
        Status::blocked => BadgeKind::Bad,
        Status::done => BadgeKind::Good,
        Status::cancelled => BadgeKind::Neutral,
    };
    view! { <Badge text=t(status.key()) kind=kind/> }
}

/// The owner of a task, or that it has none.
pub fn owner(owner: Option<String>) -> impl IntoView {
    match owner {
        Some(owner) => owner.into_any(),
        None => view! { <Badge text=t("tasks.unassigned") kind=BadgeKind::Warning/> }.into_any(),
    }
}

pub fn due(due: Option<&str>) -> String {
    due.map_or_else(|| t("tasks.no-date"), day)
}

/// Once a procedure is started and there is no task.
fn no_tasks() -> impl IntoView {
    view! {
        <EmptyState
            icon=Icon::CircleCheck
            title=t("tasks.empty.started.title")
            text=t("tasks.empty.started.text")
        />
    }
}

fn cells(task: Task, open: RwSignal<Option<String>>) -> Vec<ViewFn> {
    let Task {
        id,
        title,
        kind,
        status,
        blocker,
        owner: owned_by,
        due: due_on,
        ..
    } = task;
    let name = ViewFn::from(move || {
        let id = id.clone();
        view! {
            <span class="record-name">
                <Button
                    label=title.clone()
                    kind=ButtonKind::Quiet
                    on_press=move |()| open.set(Some(id.clone()))
                />
            </span>
            <span class="task-note">{t(kind.key())}</span>
        }
    });
    vec![
        name,
        ViewFn::from(move || owner(owned_by.clone())),
        ViewFn::from(move || due(due_on.as_deref())),
        ViewFn::from(move || {
            let blocker = (status == Status::blocked).then(|| blocker.clone());
            view! {
                {status_badge(status)}
                {blocker.map(|blocker| view! { <span class="task-note">{blocker}</span> })}
            }
        }),
    ]
}

#[component]
pub fn Tasks() -> impl IntoView {
    let tasks: Loaded = RwSignal::new(None);
    let retry = load("/api/tasks".to_string(), tasks);
    let state =
        Signal::derive(move || tasks.with(|tasks| State::of(tasks.as_ref(), Vec::is_empty)));
    let adding = RwSignal::new(false);
    // The task in the drawer. The Overview names one in the address.
    let open = RwSignal::new(use_location().pathname.with_untracked(|path| {
        let id = path.strip_prefix("/tasks/").filter(|id| !id.is_empty());
        id.map(str::to_string)
    }));
    let scope = RwSignal::new(Scope::Mine);
    let completed = RwSignal::new(false);

    let rows = Signal::derive(move || {
        let (scope, completed) = (scope.get(), completed.get());
        tasks
            .get()
            .and_then(Result::ok)
            .unwrap_or_default()
            .into_iter()
            .filter(|task| scope.holds(task) && (completed || !task.status.completed()))
            .map(|task| cells(task, open))
            .collect::<Vec<_>>()
    });
    let tabs = Scope::ALL
        .into_iter()
        .map(|scope| {
            let count = Signal::derive(move || {
                tasks.with(|tasks| match tasks {
                    Some(Ok(tasks)) => u32::try_from(
                        tasks
                            .iter()
                            .filter(|task| scope.holds(task) && !task.status.completed())
                            .count(),
                    )
                    .ok(),
                    _ => None,
                })
            });
            Tab::new(t(scope.key())).count(count)
        })
        .collect::<Vec<_>>();
    let selected = Signal::derive(move || {
        let scope = scope.get();
        Scope::ALL
            .iter()
            .position(|other| *other == scope)
            .unwrap_or(0)
    });
    let columns: Vec<TextProp> = [
        "tasks.column.task",
        "tasks.column.owner",
        "tasks.column.due",
        "tasks.column.status",
    ]
    .into_iter()
    .map(|key| t(key).into())
    .collect();
    let empty = TextProp::from(move || {
        t(if scope.get() == Scope::Mine {
            "tasks.empty.mine"
        } else {
            "tasks.empty.other"
        })
    });
    // Here, not in the form: a task can be saved after its form is closed.
    let added = Callback::new(move |task: Task| {
        adding.set(false);
        tasks.update(|tasks| {
            if let Some(Ok(tasks)) = tasks {
                tasks.push(task);
            }
        });
    });
    let completed_label = TextProp::from(move || {
        t(if completed.get() {
            "tasks.hide-completed"
        } else {
            "tasks.show-completed"
        })
    });

    view! {
        <Page
            title=t("nav.tasks")
            actions=move || {
                view! {
                    <Button
                        label=t("tasks.new")
                        icon=Icon::Plus
                        capability=Capability::EditRecords
                        hidden=Signal::derive(move || !state.get().answered())
                        on_press=move |()| adding.set(true)
                    />
                }
            }
        />
        <PageStates
            state=state
            on_retry=retry.run
            retrying=retry.busy
            empty=|| view! { <NothingStarted started=ViewFn::from(no_tasks)/> }
        >
            <div class="task-bar">
                <Tabs
                    name=t("tasks.scope")
                    tabs=tabs.clone()
                    selected=selected
                    on_select=move |at: usize| {
                        if let Some(chosen) = Scope::ALL.get(at) {
                            scope.set(*chosen);
                        }
                    }
                />
                <Button
                    label=completed_label.clone()
                    kind=ButtonKind::Quiet
                    small=true
                    on_press=move |()| completed.update(|completed| *completed = !*completed)
                />
            </div>
            <Table name=t("nav.tasks") columns=columns.clone() rows=rows empty_text=empty.clone()/>
        </PageStates>
        {move || {
            adding
                .get()
                .then(|| {
                    view! {
                        <AddForm
                            on_close=Callback::new(move |()| adding.set(false))
                            on_added=added
                        />
                    }
                })
        }}
        {move || {
            open.get()
                .map(|id| {
                    view! {
                        <Panel id=id tasks=tasks on_close=Callback::new(move |()| open.set(None))/>
                    }
                })
        }}
    }
}
