//! The drawer of one task: what it is, its notes, and what the person may do with it. The server
//! decides that again for every request.

use gloo_net::http::Request;
use leptos::{prelude::*, task::spawn_local, text_prop::TextProp};
use leptos_router::hooks::use_navigate;
use serde::Serialize;

use super::{
    data::{ask, load, moment, About, Detail, Failure, Note, Status, Tasks},
    page,
};
use crate::{
    areas::records,
    capability::{self, Capability},
    components::{
        banner::{Banner, MessageKind, Notice},
        button::{Button, ButtonKind},
        dialog::Dialog,
        person::Person,
        side_panel::SidePanel,
        text_area::TextArea,
        text_field::TextField,
    },
    i18n::{t, t_with},
    icons::Icon,
    page_states::{confirmed, confirmed_once, PageStates, Retry, State},
    sign_in::Unreachable,
};

/// What a request changes, which says where its failure is shown.
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Take,
    Status,
    Block,
    Note,
}

/// The body of a request to take the task: it says nothing.
#[derive(Serialize)]
struct Taking {}

#[derive(Serialize)]
struct Change<'a> {
    status: Status,
    blocker: &'a str,
}

#[derive(Serialize)]
struct NewNote {
    text: String,
}

#[derive(Clone, Copy)]
struct Drawer {
    address: StoredValue<String>,
    detail: RwSignal<Option<Result<Detail, Failure>>>,
    /// The list behind the drawer.
    tasks: Tasks,
    busy: RwSignal<bool>,
    failure: RwSignal<Option<(Action, Failure)>>,
    /// Whether the dialog that asks for the blocker is open.
    blocking: RwSignal<bool>,
    blocker: RwSignal<String>,
    note: RwSignal<String>,
    /// Whether the server has confirmed the session: until then nothing of the task shows.
    confirmed: Memo<bool>,
}

impl Drawer {
    /// Shows `detail` in the drawer and in the list.
    fn show(self, detail: Detail) {
        self.tasks.try_update(|tasks| {
            if let Some(Ok(tasks)) = tasks {
                if let Some(task) = tasks.iter_mut().find(|task| task.id == detail.task.id) {
                    *task = detail.task.clone();
                }
            }
        });
        let _ = self.detail.try_set(Some(Ok(detail)));
    }

    /// Sends one change and shows what the task is then.
    fn send(self, action: Action, request: Result<Request, gloo_net::Error>) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.failure.set(None);
        spawn_local(async move {
            let answer = ask::<Detail>(request).await;
            // The drawer may be closed by now.
            let _ = self.busy.try_set(false);
            match answer {
                Ok(detail) => {
                    self.show(detail);
                    match action {
                        Action::Block => {
                            let _ = self.blocking.try_set(false);
                        }
                        Action::Note => {
                            let _ = self.note.try_set(String::new());
                        }
                        Action::Take | Action::Status => {}
                    }
                }
                Err(why) => {
                    let _ = self.failure.try_set(Some((action, why)));
                    // The page no longer says what is so.
                    if matches!(why, Failure::NotAllowed | Failure::AlreadyOwned) {
                        let address = self.address.try_get_value();
                        if let Some(address) = address {
                            if let Ok(detail) = ask(Request::get(&address).build()).await {
                                self.show(detail);
                            }
                        }
                    }
                }
            }
        });
    }

    /// The address of one thing that can be done with the task.
    fn to(self, part: &str) -> String {
        format!("{}{part}", self.address.get_value())
    }

    fn take(self) {
        let request = Request::post(&self.to("/take")).json(&Taking {});
        self.send(Action::Take, request);
    }

    fn set(self, action: Action, status: Status, blocker: &str) {
        let request = Request::put(&self.to("/status")).json(&Change { status, blocker });
        self.send(action, request);
    }

    fn add_note(self) {
        let text = self.note.get_untracked();
        let request = Request::post(&self.to("/notes")).json(&NewNote { text });
        self.send(Action::Note, request);
    }

    /// What the task on screen says, once there is one and the session is confirmed.
    fn with<T>(self, read: impl FnOnce(&Detail) -> T) -> Option<T> {
        if !self.confirmed.get() {
            return None;
        }
        self.detail.with(|detail| match detail {
            Some(Ok(detail)) => Some(read(detail)),
            _ => None,
        })
    }

    /// Hides a button for a change of status unless the person may make one now, and the task
    /// has one of the statuses `from`.
    fn hidden_unless(self, from: &'static [Status]) -> Signal<bool> {
        Signal::derive(move || {
            !self
                .with(|detail| detail.may_change_status && from.contains(&detail.task.status))
                .unwrap_or(false)
        })
    }

    /// What the server said about the last request of this kind.
    fn said(self, actions: &'static [Action], about: &'static [Failure]) -> Signal<Option<String>> {
        Signal::derive(move || {
            self.failure
                .get()
                .filter(|(action, why)| actions.contains(action) && about.contains(why))
                .map(|(_, why)| t(why.key()))
        })
    }
}

#[component]
pub fn Panel(id: String, tasks: Tasks, on_close: Callback<()>) -> impl IntoView {
    let address = format!(
        "/api/tasks/{}",
        String::from(js_sys::encode_uri_component(&id))
    );
    let drawer = Drawer {
        address: StoredValue::new(address.clone()),
        detail: RwSignal::new(None),
        tasks,
        busy: RwSignal::new(false),
        failure: RwSignal::new(None),
        blocking: RwSignal::new(false),
        blocker: RwSignal::new(String::new()),
        note: RwSignal::new(String::new()),
        confirmed: confirmed(),
    };
    let retry = load(address, drawer.detail);
    let opened = confirmed_once();
    let title = TextProp::from(move || {
        drawer
            .with(|detail| detail.task.title.clone())
            .unwrap_or_else(|| t("nav.tasks"))
    });

    view! {
        <SidePanel
            open=opened
            title=title
            close_label=t("tasks.close")
            on_close=on_close
            footer=Some(ViewFn::from(move || footer(drawer, on_close)))
        >
            {body(drawer, retry)}
        </SidePanel>
    }
}

fn footer(drawer: Drawer, on_close: Callback<()>) -> impl IntoView {
    use Status::{blocked, cancelled, done, open};

    let busy = drawer.busy;
    let change = move |status| drawer.set(Action::Status, status, "");
    let unowned = Signal::derive(move || {
        !drawer
            .with(|detail| detail.task.owner.is_none())
            .unwrap_or(false)
    });
    view! {
        <Button
            label=t("tasks.mark-done")
            icon=Icon::Check
            kind=ButtonKind::Outlined
            capability=Capability::EditRecords
            hidden=drawer.hidden_unless(&[open, blocked])
            loading=busy
            on_press=move |()| change(done)
        />
        <Button
            label=t("tasks.reopen")
            icon=Icon::RotateCcw
            kind=ButtonKind::Outlined
            capability=Capability::EditRecords
            hidden=drawer.hidden_unless(&[done, cancelled])
            loading=busy
            on_press=move |()| change(open)
        />
        <Button
            label=t("tasks.blocked")
            icon=Icon::OctagonAlert
            kind=ButtonKind::Quiet
            capability=Capability::EditRecords
            hidden=drawer.hidden_unless(&[open])
            loading=busy
            on_press=move |()| {
                drawer.failure.set(None);
                drawer.blocker.set(String::new());
                drawer.blocking.set(true);
            }
        />
        <Button
            label=t("tasks.unblock")
            kind=ButtonKind::Quiet
            capability=Capability::EditRecords
            hidden=drawer.hidden_unless(&[blocked])
            loading=busy
            on_press=move |()| change(open)
        />
        <Button
            label=t("tasks.cancel-task")
            kind=ButtonKind::Quiet
            capability=Capability::EditRecords
            hidden=drawer.hidden_unless(&[open, blocked])
            loading=busy
            on_press=move |()| change(cancelled)
        />
        <Button
            label=t("tasks.take")
            icon=Icon::Hand
            kind=ButtonKind::Outlined
            capability=Capability::EditRecords
            hidden=unowned
            loading=busy
            on_press=move |()| drawer.take()
        />
        <Button label=t("tasks.close") on_press=on_close/>
    }
}

fn body(drawer: Drawer, retry: Retry) -> impl IntoView {
    let state = Signal::derive(move || {
        drawer
            .detail
            .with(|detail| State::of(detail.as_ref(), |_| false))
    });
    let writes = capability::permitted(Some(Capability::EditRecords));
    let cannot_write = Signal::derive(move || !writes.get() || drawer.with(|_| ()).is_none());

    // Shown in the drawer; what is about a field is shown at the field.
    let refused = drawer.said(
        &[Action::Take, Action::Status, Action::Note],
        &[
            Failure::NotAllowed,
            Failure::AlreadyOwned,
            Failure::Unusable,
        ],
    );
    let no_refusal = Signal::derive(move || refused.read().is_none());
    let note_message = drawer.said(
        &[Action::Note],
        &[Failure::NoteRequired, Failure::NoteTooLong],
    );
    let blocker_message = drawer.said(
        &[Action::Block],
        &[Failure::BlockerRequired, Failure::BlockerTooLong],
    );
    let blocker_error = drawer.said(&[Action::Block], &[Failure::NotAllowed, Failure::Unusable]);
    let navigate = use_navigate();
    let open_finding = Callback::new(move |id: String| {
        let to = format!(
            "/registers?tab=findings&record={}",
            String::from(js_sys::encode_uri_component(&id))
        );
        records::enter(&navigate, &to);
    });

    view! {
        <Banner
            text=move || refused.get().unwrap_or_default()
            kind=MessageKind::Error
            close_label=t("tasks.dismiss")
            on_close=move |()| drawer.failure.set(None)
            hidden=no_refusal
        />
        <Unreachable/>
        <div>
            <PageStates
                state=state
                on_retry=retry.run
                retrying=retry.busy
                children=ChildrenFn::to_children(move || {
                    move || {
                        let detail = drawer.detail.get().and_then(Result::ok);
                        detail.map(|detail| facts(detail, open_finding))
                    }
                })
            />
        </div>
        <TextArea
            label=t("tasks.notes.field")
            value=drawer.note
            on_input=move |text| drawer.note.set(text)
            message=note_message
            hidden=cannot_write
        />
        <Button
            label=t("tasks.notes.add")
            kind=ButtonKind::Outlined
            small=true
            capability=Capability::EditRecords
            hidden=cannot_write
            loading=drawer.busy
            on_press=move |()| drawer.add_note()
        />
        <Dialog
            open=drawer.blocking
            title=t("tasks.blocker.title")
            text=t("tasks.blocker.text")
            confirm_label=t("tasks.save")
            cancel_label=t("tasks.cancel")
            loading=drawer.busy
            error=blocker_error
            on_cancel=move |()| drawer.blocking.set(false)
            on_confirm=move |()| {
                let blocker = drawer.blocker.get_untracked();
                drawer.set(Action::Block, Status::blocked, &blocker);
            }
            children=ChildrenFn::to_children(move || {
                view! {
                    <TextField
                        label=t("tasks.blocker.field")
                        placeholder=t("tasks.blocker.example")
                        value=drawer.blocker
                        on_input=move |text| drawer.blocker.set(text)
                        message=blocker_message
                    />
                }
            })
        />
    }
}

/// What the task follows up, which opens it.
fn about(about: Option<About>, open_finding: Callback<String>) -> Option<impl IntoView> {
    let body = match about {
        None => view! { <p class="muted">{t("tasks.about.none")}</p> }.into_any(),
        Some(About::Hidden) => return None,
        Some(About::Finding {
            id,
            safeguard,
            result,
        }) => view! {
            <ul class="record-links">
                <li>
                    <span class="record-link">
                        <Button
                            label=result.name(&safeguard)
                            kind=ButtonKind::Quiet
                            attr:data-kind-name=t("findings.kind")
                            on_press=move |()| open_finding.run(id.clone())
                        />
                    </span>
                </li>
            </ul>
        }
        .into_any(),
    };
    Some(view! {
        <h3 class="task-section">{t("tasks.about")}</h3>
        {body}
    })
}

/// What the task is, what it follows up, and its notes.
fn facts(detail: Detail, open_finding: Callback<String>) -> impl IntoView {
    let about = about(detail.about, open_finding);
    let task = detail.task;
    let due = t_with(
        "tasks.meta.due",
        &[("date", &page::due(task.due.as_deref()))],
    );
    let owner = match &task.owner {
        Some(owner) => t_with("tasks.meta.owner", &[("name", owner)]).into_any(),
        None => page::owner(None).into_any(),
    };
    let blocker =
        (task.status == Status::blocked).then(|| view! { <Notice text=task.blocker.clone()/> });
    let notes = if detail.notes.is_empty() {
        view! { <p class="muted">{t("tasks.notes.none")}</p> }.into_any()
    } else {
        view! { <ul class="notes">{detail.notes.into_iter().map(note).collect_view()}</ul> }
            .into_any()
    };
    view! {
        <p class="task-meta">
            {page::status_badge(task.status)} <span>{t(task.kind.key())}</span> <span>{owner}</span>
            <span>{due}</span>
        </p>
        {blocker}
        {about}
        <h3 class="task-section">{t("tasks.notes")}</h3>
        {notes}
    }
}

/// One note: who wrote it, when and what.
fn note(note: Note) -> impl IntoView {
    // The mark shows the first letters of the address.
    let initials: String = note
        .author
        .chars()
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    view! {
        <li>
            <Person name=note.author initials=initials/>
            <span class="task-note">{moment(note.added_at)}</span>
            <p class="note-text">{note.text}</p>
        </li>
    }
}
