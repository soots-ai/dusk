//! Confirming that a record is still correct: when an open record was last confirmed and by whom,
//! the button that confirms it, and what is said then. See docs/inventory.md.

use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

use super::{ask, day, Failure, Item};
use crate::{
    capability::Capability,
    components::{
        banner::MessageKind,
        button::{Button, ButtonKind},
        toast::{Toast, ToastStack},
    },
    i18n::{t, t_with},
    icons::Icon,
    page_states::Retry,
};

/// How long a message that only confirms stays, in milliseconds.
const CONFIRMED_MS: u32 = 2_600;

#[derive(Clone)]
enum Said {
    /// The record with this name was confirmed.
    Confirmed(String),
    NotAllowed,
    NotSaved,
}

impl Said {
    fn text(&self) -> String {
        match self {
            Self::Confirmed(name) => t_with("inventory.confirmed", &[("name", name)]),
            Self::NotAllowed => t("inventory.error.confirm-not-allowed"),
            Self::NotSaved => t("inventory.error.not-saved"),
        }
    }

    fn failed(&self) -> bool {
        !matches!(self, Self::Confirmed(_))
    }
}

/// The record is drawn again when it changes, and with it the button, which keeps the focus.
fn focus_button() {
    let found = document().query_selector_all(".record-confirmation button").ok();
    let button = found.and_then(|found| found.item(0));
    if let Some(button) = button.and_then(|button| button.dyn_into::<HtmlElement>().ok()) {
        // It fails only for a document that is not shown.
        let _ = button.focus();
    }
}

/// Confirming the record that is open. It outlives what shows the record, which is drawn again
/// when the record changes.
#[derive(Clone, Copy)]
pub(super) struct Confirm {
    /// The id of the record that is open.
    open: Memo<Option<String>>,
    /// The id of the record whose confirmation is on its way.
    busy: RwSignal<Option<String>>,
    said: RwSignal<Option<Said>>,
    /// The number of the newest message: only its own time takes it away.
    messages: StoredValue<u64>,
    /// Runs with the record as the server stored it.
    on_done: Callback<Item>,
    /// Asks for the open record again.
    retry: Retry,
}

impl Confirm {
    pub(super) fn new(
        open: Memo<Option<String>>,
        retry: Retry,
        on_done: Callback<Item>,
    ) -> Self {
        let said = RwSignal::new(None);
        // A message is about the record that was open when it was said.
        Effect::new(move |_| {
            open.track();
            said.set(None);
        });
        Self {
            open,
            busy: RwSignal::new(None),
            said,
            messages: StoredValue::new(0),
            on_done,
            retry,
        }
    }

    fn run(self, id: String, name: String) {
        if self.busy.with_untracked(|busy| busy.as_ref() == Some(&id)) {
            return;
        }
        self.busy.set(Some(id.clone()));
        self.said.set(None);
        spawn_local(async move {
            let address = format!("/api/inventory/{id}/confirm");
            let answer = ask::<Item>(Request::post(&address).build()).await;
            // The page may be gone by now.
            let done = self.busy.try_update(|busy| {
                if busy.as_ref() == Some(&id) {
                    *busy = None;
                }
            });
            if done.is_none() {
                return;
            }
            let still_open = self.open.get_untracked().as_ref() == Some(&id);
            match answer {
                Ok(item) => {
                    let focused = document()
                        .active_element()
                        .is_some_and(|element| {
                            element
                                .matches(".record-confirmation button")
                                .unwrap_or(false)
                        });
                    self.on_done.run(item);
                    if focused {
                        request_animation_frame(focus_button);
                    }
                    if still_open {
                        self.say(Said::Confirmed(name));
                    }
                }
                Err(_) if !still_open => {}
                // The record is gone: asking for it again says so.
                Err(Failure::NotFound) => self.retry.run.run(()),
                Err(Failure::NotAllowed) => self.say(Said::NotAllowed),
                Err(_) => self.say(Said::NotSaved),
            }
        });
    }

    /// A confirmation goes by itself; a failure stays until the person closes it.
    fn say(self, message: Said) {
        let Some(number) = self.messages.try_get_value().map(|number| number + 1) else {
            return;
        };
        self.messages.set_value(number);
        let failed = message.failed();
        self.said.set(Some(message));
        if !failed {
            spawn_local(async move {
                TimeoutFuture::new(CONFIRMED_MS).await;
                if self.messages.try_get_value() == Some(number) {
                    self.said.set(None);
                }
            });
        }
    }

    /// When `item` was last confirmed, with the button that confirms it.
    pub(super) fn line(self, item: &Item) -> impl IntoView {
        let last = item.last_confirmed.as_deref().map(|last| {
            let by = item.confirmed_by.as_deref();
            by.map_or_else(|| day(last), |by| format!("{} · {by}", day(last)))
        });
        let never = last.is_none();
        let last = last.unwrap_or_else(|| t("inventory.never"));
        let id = StoredValue::new(item.id.clone());
        let name = StoredValue::new(item.name.clone());
        let loading = Signal::derive(move || {
            self.busy
                .with(|busy| id.with_value(|id| busy.as_ref() == Some(id)))
        });
        let quiet = Memo::new(move |_| self.said.with(Option::is_none));

        view! {
            <div class="record-confirmation">
                <p>
                    <b>{t("inventory.column.last-confirmed")}</b>
                    " "
                    <span class:muted=never>{last}</span>
                </p>
                <Button
                    label=t("inventory.confirm")
                    icon=Icon::Check
                    kind=ButtonKind::Outlined
                    small=true
                    loading=loading
                    capability=Capability::ConfirmRecord
                    on_press=move |()| self.run(id.get_value(), name.get_value())
                />
            </div>
            <ToastStack>
                <Toast
                    text=move || {
                        self.said.with(|said| said.as_ref().map(Said::text).unwrap_or_default())
                    }
                    kind=Signal::derive(move || {
                        if self.said.with(|said| said.as_ref().is_some_and(Said::failed)) {
                            MessageKind::Error
                        } else {
                            MessageKind::Info
                        }
                    })
                    close_label=t("inventory.toast.close")
                    on_close=move |()| self.said.set(None)
                    hidden=quiet
                />
            </ToastStack>
        }
    }
}
