//! The overview, the start page: what needs attention, which is a backup passkey to add and the
//! blocked tasks.

use leptos::prelude::*;
use leptos_router::{hooks::use_navigate, path};

use super::{
    route,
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
    passkeys::{self, BackupEntry, Count},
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
                <NeedsAttention/>
            }
        })]
    },
    ..Area::EMPTY
};

/// The card with what needs attention.
#[component]
fn NeedsAttention() -> impl IntoView {
    let tasks = RwSignal::new(None::<Result<Vec<Task>, Failure>>);
    load("/api/tasks".to_string(), tasks);
    let blocked = Memo::new(move |_| {
        let mut tasks = tasks.get().and_then(Result::ok).unwrap_or_default();
        tasks.retain(|task| task.status == Status::blocked);
        tasks
    });
    let passkeys = passkeys::count();
    let backup = Memo::new(move |_| passkeys.get() == Count::Known(1));
    let entries = Memo::new(move |_| blocked.with(Vec::len) + usize::from(backup.get()));
    let failed = Memo::new(move |_| tasks.with(|tasks| matches!(tasks, Some(Err(_)))));
    // An entry shows without waiting for the other answer, and also when the tasks could not be
    // had.
    let loading = Signal::derive(move || {
        let waiting = tasks.with(Option::is_none) || passkeys.get() == Count::Asking;
        (waiting && !failed.get() && entries.get() == 0).then(|| t("overview.loading"))
    });
    let error =
        Signal::derive(move || (failed.get() && !backup.get()).then(|| t("overview.load-failed")));
    let none = Signal::derive(move || (entries.get() == 0).then(|| t("overview.attention.none")));
    // No number is said while a part of it is not known. A person who may not see tasks has none
    // of those to attend to.
    let count = Signal::derive(move || {
        let known = tasks.with(|tasks| matches!(tasks, Some(Ok(_) | Err(Failure::NotAllowed))))
            && matches!(passkeys.get(), Count::Known(_));
        known.then(|| match entries.get() {
            1 => t("overview.attention.one"),
            count => t_with("overview.attention.many", &[("count", &count.to_string())]),
        })
    });
    let hidden = Signal::derive(move || {
        tasks.with(|tasks| matches!(tasks, Some(Err(Failure::NotAllowed)))) && !backup.get()
    });
    let navigate = use_navigate();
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
        <div class="needs-attention" data-entries=move || (entries.get() > 0).then_some("")>
            <Card
                title=t("overview.attention.title")
                description=count
                loading=loading
                error=error
                empty=none
                hidden=hidden
            >
                <ul class="attention">
                    {backup.get().then(|| view! { <BackupEntry/> })}
                    {blocked.get().into_iter().map(row.clone()).collect_view()}
                </ul>
                {(failed.get() && backup.get())
                    .then(|| view! { <p class="state">{t("overview.load-failed")}</p> })}
            </Card>
        </div>
    }
}
