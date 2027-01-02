//! The form that adds a task.

use gloo_net::http::Request;
use leptos::{prelude::*, task::spawn_local};
use serde::{Deserialize, Serialize};

use super::data::{ask, load, Failure, Kind, Task};
use crate::{
    components::{date_field::DateField, dialog::Dialog, select::Select, text_field::TextField},
    i18n::t,
};

#[derive(Clone, Deserialize)]
struct Person {
    id: String,
    email: String,
}

/// Who a task can be for, and who asks.
#[derive(Clone, Deserialize)]
struct Owners {
    me: String,
    people: Vec<Person>,
}

#[derive(Serialize)]
struct Draft {
    title: String,
    kind: Kind,
    owner: Option<String>,
    due: Option<String>,
}

#[component]
pub fn AddForm(on_close: Callback<()>, on_added: Callback<Task>) -> impl IntoView {
    let owners = RwSignal::new(None::<Result<Owners, Failure>>);
    load("/api/tasks/owners".to_string(), owners);
    let title = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let kind = RwSignal::new(Kind::investigate);
    // The id of the chosen person, or nobody. Until something is chosen it is who asks.
    let chosen = RwSignal::new(None::<Option<String>>);
    let failure = RwSignal::new(None::<Failure>);
    let saving = RwSignal::new(false);

    let people = move || {
        owners
            .get()
            .and_then(Result::ok)
            .map(|owners| owners.people)
            .unwrap_or_default()
    };
    let owner = move || {
        chosen.get().unwrap_or_else(|| {
            let owners = owners.get().and_then(Result::ok)?;
            let me = owners
                .people
                .iter()
                .find(|person| person.email == owners.me);
            me.map(|person| person.id.clone())
        })
    };
    let owner_options = Signal::derive(move || {
        std::iter::once(t("tasks.unassigned"))
            .chain(people().into_iter().map(|person| person.email))
            .collect::<Vec<_>>()
    });
    let owner_value = Signal::derive(move || {
        let owner = owner();
        let person = people()
            .into_iter()
            .find(|person| owner.as_ref() == Some(&person.id));
        Some(person.map_or_else(|| t("tasks.unassigned"), |person| person.email))
    });
    let choose_owner = move |email: String| {
        let person = people().into_iter().find(|person| person.email == email);
        chosen.set(Some(person.map(|person| person.id)));
    };
    let kinds = Signal::derive(|| Kind::ALL.map(|kind| t(kind.key())).to_vec());
    let kind_value = Signal::derive(move || Some(t(kind.get().key())));
    let choose_kind = move |name: String| {
        if let Some(chosen) = Kind::ALL.into_iter().find(|kind| t(kind.key()) == name) {
            kind.set(chosen);
        }
    };

    let save = move |()| {
        let draft = Draft {
            title: title.get_untracked(),
            kind: kind.get_untracked(),
            owner: untrack(owner),
            due: Some(date.get_untracked()).filter(|date| !date.is_empty()),
        };
        saving.set(true);
        failure.set(None);
        spawn_local(async move {
            let request = Request::post("/api/tasks").json(&draft);
            // The form or its page may be gone by the time the answer is here.
            match ask::<Task>(request).await {
                Ok(task) => {
                    let _ = on_added.try_run(task);
                }
                Err(why) => {
                    let _ = saving.try_set(false);
                    let _ = failure.try_set(Some(why));
                }
            }
        });
    };
    let title_message = Signal::derive(move || {
        failure
            .get()
            .filter(|why| matches!(why, Failure::TitleRequired | Failure::TitleTooLong))
            .map(|why| t(why.key()))
    });
    let error = Signal::derive(move || {
        if owners.with(|owners| matches!(owners, Some(Err(_)))) {
            return Some(t("tasks.load-failed"));
        }
        failure
            .get()
            .filter(|why| !matches!(why, Failure::TitleRequired | Failure::TitleTooLong))
            .map(|why| t(why.key()))
    });
    // Without the people nobody knows who the task is for: nothing is saved until they are here.
    let busy = Signal::derive(move || {
        saving.get() || !owners.with(|owners| matches!(owners, Some(Ok(_))))
    });

    view! {
        <Dialog
            open=true
            title=t("tasks.new")
            text=t("tasks.form.text")
            confirm_label=t("tasks.save")
            cancel_label=t("tasks.cancel")
            on_confirm=save
            on_cancel=on_close
            loading=busy
            error=error
            children=ChildrenFn::to_children(move || {
                view! {
                    <TextField
                        label=t("tasks.field.title")
                        placeholder=t("tasks.field.title-example")
                        value=title
                        on_input=move |text| title.set(text)
                        message=title_message
                    />
                    <Select
                        label=t("tasks.field.owner")
                        options=owner_options
                        value=owner_value
                        on_change=choose_owner
                    />
                    <DateField
                        label=t("tasks.field.due")
                        value=date
                        on_input=move |text| date.set(text)
                    />
                    <Select
                        label=t("tasks.field.kind")
                        options=kinds
                        value=kind_value
                        on_change=choose_kind
                    />
                }
            })
        />
    }
}
