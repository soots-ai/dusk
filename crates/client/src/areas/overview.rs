//! The overview, the start page: what needs attention, which is so far the blocked tasks.

use leptos::prelude::*;
use leptos_router::{hooks::use_navigate, path};

use super::{
    organization, route,
    tasks::data::{load, Failure, Status, Task},
    Area, Link,
};
use crate::{
    components::{
        button::{Button, ButtonKind},
        card::Card,
    },
    i18n::{t, t_with},
    icons::Icon,
    Page,
};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/overview/en.json"),
        include_str!("../../locales/overview/nl.json"),
    ],
    link: Some(Link {
        href: "/",
        label: "nav.overview",
        icon: Icon::House,
    }),
    pages: || {
        vec![route(path!("/"), || {
            view! {
                <Page title=t("nav.overview")/>
                {organization::confirmation()}
                <NeedsAttention/>
            }
        })]
    },
    ..Area::EMPTY
};

/// The card with what is to be done: an unfinished setup and what is blocked.
#[component]
fn NeedsAttention() -> impl IntoView {
    let tasks = RwSignal::new(None::<Result<Vec<Task>, Failure>>);
    load("/api/tasks".to_string(), tasks);
    let blocked = Memo::new(move |_| {
        let mut tasks = tasks.get().and_then(Result::ok).unwrap_or_default();
        tasks.retain(|task| task.status == Status::blocked);
        tasks
    });
    let loading =
        Signal::derive(move || tasks.with(Option::is_none).then(|| t("overview.loading")));
    let failed = Signal::derive(move || {
        tasks
            .with(|tasks| matches!(tasks, Some(Err(_))))
            .then(|| t("overview.load-failed"))
    });
    let setup_due = organization::setup_due();
    let none = Signal::derive(move || {
        blocked
            .with(|blocked| blocked.is_empty() && !setup_due.get())
            .then(|| t("overview.attention.none"))
    });
    let count = Signal::derive(move || {
        let answered = tasks.with(|tasks| matches!(tasks, Some(Ok(_))));
        answered.then(
            || match blocked.with(Vec::len) + usize::from(setup_due.get()) {
                1 => t("overview.attention.one"),
                count => t_with("overview.attention.many", &[("count", &count.to_string())]),
            },
        )
    });
    // A person who may not see tasks has nothing here to attend to.
    let hidden = Signal::derive(move || {
        !setup_due.get() && tasks.with(|tasks| matches!(tasks, Some(Err(Failure::NotAllowed))))
    });
    let navigate = use_navigate();
    let to = navigate.clone();
    let open_setup = Callback::new(move |path: &'static str| to(path, Default::default()));
    let row = move |task: Task| {
        let navigate = navigate.clone();
        let page = format!("/tasks/{}", task.id);
        let detail = t_with(
            "overview.attention.detail",
            &[("title", &task.title), ("blocker", &task.blocker)],
        );
        view! {
            <li>
                <div class="attention-text">
                    {t("overview.attention.task")}
                    <span class="task-note">{detail}</span>
                </div>
                <Button
                    label=t("overview.attention.open")
                    icon=Icon::ArrowRight
                    kind=ButtonKind::Outlined
                    small=true
                    on_press=move |()| navigate(&page, Default::default())
                />
            </li>
        }
    };

    view! {
        <Card
            title=t("overview.attention.title")
            description=count
            loading=loading
            error=failed
            empty=none
            hidden=hidden
        >
            <ul class="attention">
                {setup_due.get().then(|| organization::setup_item(open_setup))}
                {blocked.get().into_iter().map(row.clone()).collect_view()}
            </ul>
        </Card>
    }
}
