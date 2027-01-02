//! The form that adds a task.

use gloo_net::http::Request;
use leptos::{prelude::*, task::spawn_local, text_prop::TextProp};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use super::data::{ask, Failure, Kind};
use crate::{
    components::{date_field::DateField, dialog::Dialog, select::Select, text_field::TextField},
    i18n::t,
    page_states::{PageData, State},
};

#[derive(Clone, Deserialize)]
struct Person {
    id: String,
    email: String,
}

/// Who a task can be for, and who asks.
#[derive(Deserialize)]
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

/// The form of a new task. It is saved at `address`, which answers with `Saved`.
#[component]
pub fn AddForm<Saved>(
    address: String,
    on_close: Callback<()>,
    on_added: Callback<Saved>,
    /// Runs when the server does not save it.
    #[prop(optional)]
    on_refused: Option<Callback<Failure>>,
) -> impl IntoView
where
    Saved: DeserializeOwned + 'static,
{
    let address = StoredValue::new(address);
    let owners = PageData::<Owners>::get("/api/tasks/owners");
    let retry = owners.retry();
    let asked = owners.state(|_| false);
    let failed = Memo::new(move |_| asked.get() == State::Failed);
    let title = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let kind = RwSignal::new(Kind::investigate);
    // The id of the chosen person, or nobody. Until something is chosen it is who asks.
    let chosen = RwSignal::new(None::<Option<String>>);
    let failure = RwSignal::new(None::<Failure>);
    let saving = RwSignal::new(false);

    let people = move || {
        owners
            .with(|owners| owners.people.clone())
            .unwrap_or_default()
    };
    let owner = move || {
        chosen.get().unwrap_or_else(|| {
            let me = owners.with(|owners| {
                let me = owners
                    .people
                    .iter()
                    .find(|person| person.email == owners.me);
                me.map(|person| person.id.clone())
            });
            me.flatten()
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
            let request = Request::post(&address.get_value()).json(&draft);
            // The form or its page may be gone by the time the answer is here.
            match ask::<Saved>(request).await {
                Ok(saved) => {
                    let _ = on_added.try_run(saved);
                }
                Err(why) => {
                    let _ = saving.try_set(false);
                    let _ = failure.try_set(Some(why));
                    if let Some(on_refused) = on_refused {
                        let _ = on_refused.try_run(why);
                    }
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
        if failed.get() {
            return Some(t("tasks.load-failed"));
        }
        failure
            .get()
            .filter(|why| !matches!(why, Failure::TitleRequired | Failure::TitleTooLong))
            .map(|why| t(why.key()))
    });
    // Without the people nobody knows who the task is for: nothing is saved until they are here,
    // and when they could not be had the button asks for them again.
    let busy = Signal::derive(move || {
        saving.get()
            || match asked.get() {
                State::Loading => true,
                State::Failed => retry.busy.get(),
                State::Empty | State::Ready => false,
            }
    });
    let confirm_label = TextProp::from(move || {
        t(if failed.get() {
            "state.retry"
        } else {
            "tasks.save"
        })
    });
    let confirm = move |()| {
        if failed.get_untracked() {
            retry.run.run(());
        } else {
            save(());
        }
    };

    view! {
        <Dialog
            open=true
            title=t("tasks.new")
            text=t("tasks.form.text")
            confirm_label=confirm_label
            cancel_label=t("tasks.cancel")
            on_confirm=confirm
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
