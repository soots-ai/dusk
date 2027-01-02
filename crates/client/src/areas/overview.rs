//! The overview, the start page: what needs attention, which is a backup passkey to add, an
//! unfinished setup of the organization, MFA that is turned off, invitations that are not limited
//! to its domains, no second administrator, expired invitations and the blocked tasks.

use leptos::prelude::*;
use leptos_router::{hooks::use_navigate, path};

use super::{
    organization::{self, OverviewSetup},
    procedure_confirmation,
    route,
    security_settings::{self, Warning as MfaWarning},
    tasks::data::{load, Failure, Status, Task},
    Area, Help, HelpPart, Link,
};
use crate::{
    components::{
        button::{Button, ButtonKind},
        card::Card,
    },
    i18n::{t, t_with},
    icons::Icon,
    invitation_domains::{self, Warning},
    needs_attention::{self, Answer},
    no_pack::NothingStarted,
    page_states::{PageStates, State},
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
    help: &[HELP],
    pages: || {
        vec![route(path!("/"), || {
            view! {
                <Page title=t("nav.overview")/>
                {organization::confirmation()}
                {procedure_confirmation()}
                <Overview/>
            }
        })]
    },
    ..Area::EMPTY
};

const HELP: Help = Help {
    page: "/",
    title: "nav.overview",
    intro: "overview.help.intro",
    parts: &[
        HelpPart::new(
            "overview.help.procedure.title",
            "overview.help.procedure.text",
        ),
        HelpPart::new(
            "overview.help.progress.title",
            "overview.help.progress.text",
        ),
        HelpPart::new(
            "overview.help.preparedness.title",
            "overview.help.preparedness.text",
        ),
        HelpPart::new(
            "overview.help.exposures.title",
            "overview.help.exposures.text",
        ),
        HelpPart::new("overview.help.missing.title", "overview.help.missing.text"),
        HelpPart::new(
            "overview.help.attention.title",
            "overview.help.attention.text",
        ),
        HelpPart::new("overview.help.actions.title", "overview.help.actions.text"),
        HelpPart::new(
            "overview.help.decisions.title",
            "overview.help.decisions.text",
        ),
        HelpPart::new("overview.help.changed.title", "overview.help.changed.text"),
    ],
};

/// What the overview shows below its heading: what needs attention, when something does, and that
/// there is no procedure pack. It shows once every answer is in.
#[component]
fn Overview() -> impl IntoView {
    let tasks = RwSignal::new(None::<Result<Vec<Task>, Failure>>);
    let tasks_retry = load("/api/tasks".to_string(), tasks);
    let (passkeys, passkeys_retry) = passkeys::count();
    let (setup, setup_retry) = organization::overview_setup();
    let (limit, limit_retry) = invitation_domains::warning();
    let (mfa, mfa_retry) = security_settings::warning();
    let (people, people_retry) = needs_attention::ask();

    let waiting = Memo::new(move |_| {
        tasks.with(Option::is_none)
            || passkeys.get() == Count::Asking
            || setup.get() == OverviewSetup::Asking
            || limit.get() == Warning::Asking
            || mfa.get() == MfaWarning::Asking
            || people.get() == Answer::Asking
    });
    // A person who may not see tasks has none of those to attend to.
    let tasks_failed = move || {
        tasks.with(|tasks| matches!(tasks, Some(Err(failure)) if *failure != Failure::NotAllowed))
    };
    let failed = Memo::new(move |_| {
        tasks_failed()
            || passkeys.get() == Count::Failed
            || setup.get() == OverviewSetup::Unknown
            || limit.get() == Warning::Unknown
            || mfa.get() == MfaWarning::Unknown
            || people.get() == Answer::Unknown
    });
    let state = Signal::derive(move || match waiting.get() {
        true => State::Loading,
        false => State::Ready,
    });
    let rest = Signal::derive(move || match failed.get() {
        true => State::Failed,
        false => State::Empty,
    });
    // Only what failed is asked again.
    let retry = Callback::new(move |()| {
        if untrack(tasks_failed) {
            tasks_retry.run.run(());
        }
        if passkeys.get_untracked() == Count::Failed {
            passkeys_retry.run.run(());
        }
        if setup.get_untracked() == OverviewSetup::Unknown {
            setup_retry.run.run(());
        }
        if limit.get_untracked() == Warning::Unknown {
            limit_retry.run.run(());
        }
        if mfa.get_untracked() == MfaWarning::Unknown {
            mfa_retry.run.run(());
        }
        if people.get_untracked() == Answer::Unknown {
            people_retry.run.run(());
        }
    });
    let retrying = Signal::derive(move || {
        [
            tasks_retry,
            passkeys_retry,
            setup_retry,
            limit_retry,
            mfa_retry,
            people_retry,
        ]
        .iter()
            .any(|retry| retry.busy.get())
    });

    let blocked = Memo::new(move |_| {
        let mut tasks = tasks.get().and_then(Result::ok).unwrap_or_default();
        tasks.retain(|task| task.status == Status::blocked);
        tasks
    });
    let backup = Memo::new(move |_| passkeys.get() == Count::Known(1));
    let setup_due = Memo::new(move |_| setup.get() == OverviewSetup::Due);
    let unlimited = Memo::new(move |_| limit.get() == Warning::Unlimited);
    let mfa_off = Memo::new(move |_| mfa.get() == MfaWarning::Off);
    let found = Memo::new(move |_| match people.get() {
        Answer::Known(found) => found,
        Answer::Asking | Answer::Unknown => Default::default(),
    });
    let second = Memo::new(move |_| found.get().second_administrator);
    let expired = Memo::new(move |_| found.get().expired_invitations);
    let entries = Memo::new(move |_| {
        blocked.with(Vec::len)
            + usize::from(backup.get())
            + usize::from(setup_due.get())
            + usize::from(mfa_off.get())
            + usize::from(unlimited.get())
            + found.get().entries()
    });
    // No number is said while a part of it is not known.
    let count = Signal::derive(move || {
        let known = !tasks_failed()
            && matches!(passkeys.get(), Count::Known(_))
            && setup.get() != OverviewSetup::Unknown
            && limit.get() != Warning::Unknown
            && mfa.get() != MfaWarning::Unknown
            && people.get() != Answer::Unknown;
        known.then(|| match entries.get() {
            1 => t("overview.attention.one"),
            count => t_with("overview.attention.many", &[("count", &count.to_string())]),
        })
    });
    let none = Signal::derive(move || entries.get() == 0);
    let navigate = use_navigate();
    let to = navigate.clone();
    let open_setup = Callback::new(move |path: &'static str| to(path, Default::default()));
    let to = navigate.clone();
    let open_mfa = Callback::new(move |path: &'static str| to(path, Default::default()));
    let to = navigate.clone();
    let open_limit = Callback::new(move |path: &'static str| to(path, Default::default()));
    let to = navigate.clone();
    let open_people = Callback::new(move |path: &'static str| to(path, Default::default()));
    let open_task = Callback::new(move |page: String| navigate(&page, Default::default()));
    let row = move |task: Task| {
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
                    on_press=move |()| open_task.run(page.clone())
                />
            </li>
        }
    };

    view! {
        <PageStates state=state>
            <div class="needs-attention" data-entries=move || (entries.get() > 0).then_some("")>
                <Card title=t("overview.attention.title") description=count hidden=none>
                    <ul class="attention">
                        {move || backup.get().then(|| view! { <BackupEntry/> })}
                        {move || setup_due.get().then(|| organization::setup_item(open_setup))}
                        {move || mfa_off.get().then(|| security_settings::warning_item(open_mfa))}
                        {move || {
                            unlimited.get().then(|| invitation_domains::warning_item(open_limit))
                        }}
                        {move || {
                            second
                                .get()
                                .map(|second| needs_attention::second_item(second, open_people))
                        }}
                        {move || {
                            (expired.get() > 0)
                                .then(|| needs_attention::expired_item(expired.get(), open_people))
                        }}
                        {move || blocked.get().into_iter().map(row).collect_view()}
                    </ul>
                </Card>
            </div>
            <PageStates
                state=rest
                on_retry=retry
                retrying=retrying
                empty=|| view! { <NothingStarted/> }
            />
        </PageStates>
    }
}
