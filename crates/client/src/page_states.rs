//! The loading, error and empty states of a page. [`PageStates`] shows them, and [`PageData`] is
//! what a page asks the server for, with the state it is in. See `docs/components.md`.

use std::{future::Future, pin::pin};

use futures::future::{select, Either};
use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local, text_prop::TextProp};
use serde::{de::DeserializeOwned, Deserialize};

use crate::{
    components::{
        banner::{Banner, MessageKind},
        loading::Loading,
    },
    i18n::t,
    sign_in::{self, SessionCheck},
};

/// Where what a page shows stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    Loading,
    /// It could not be had.
    Failed,
    /// There is nothing.
    Empty,
    #[default]
    Ready,
}

impl State {
    /// Whether the server has given what the page shows, also when that is nothing.
    pub fn answered(self) -> bool {
        matches!(self, Self::Empty | Self::Ready)
    }

    /// The state of an answer, where `empty` says whether it has nothing to show.
    pub fn of<T, E>(answer: Option<&Result<T, E>>, empty: impl FnOnce(&T) -> bool) -> Self {
        match answer {
            None => Self::Loading,
            Some(Err(_)) => Self::Failed,
            Some(Ok(data)) if empty(data) => Self::Empty,
            Some(Ok(_)) => Self::Ready,
        }
    }
}

/// What is on screen: nothing while the session cannot be checked, which the heading of the page
/// says, and else loading until the server has said who the person is.
fn shown(unreachable: bool, known: bool, state: State) -> Option<State> {
    match (unreachable, known) {
        (true, _) => None,
        (false, false) => Some(State::Loading),
        (false, true) => Some(state),
    }
}

/// Whether the server has confirmed the session: until then nothing it gave shows.
pub fn confirmed() -> Memo<bool> {
    let session: SessionCheck = expect_context();
    let unreachable = session.unreachable();
    let person = session.capabilities();
    Memo::new(move |_| shown(unreachable.get(), person.known(), State::Ready) == Some(State::Ready))
}

/// True from the first time the session is confirmed. A window over a page opens only then. It
/// stays open when the session cannot be checked later, so that it keeps its place below a dialog
/// over it, and what it shows goes behind [`PageStates`].
pub fn confirmed_once() -> Memo<bool> {
    let confirmed = confirmed();
    Memo::new(move |was: Option<&bool>| was == Some(&true) || confirmed.get())
}

/// The loading, error or empty state of a page in place of its content. Nothing of the content
/// shows before the server has confirmed the session.
#[component]
pub fn PageStates(
    /// Without one the content is ready once the session is confirmed.
    #[prop(into, optional)]
    state: Signal<State>,
    /// What is on its way. Without one it only says that it is loading.
    #[prop(into, optional)]
    loading: Option<TextProp>,
    /// What could not be had.
    #[prop(into, optional)]
    failed: Option<TextProp>,
    /// Asks again after a failure. Needed with [`State::Failed`].
    #[prop(into, optional)]
    on_retry: Option<Callback<()>>,
    /// The retry is running.
    #[prop(into, optional)]
    retrying: Signal<bool>,
    /// Shown when there is nothing, usually an `EmptyState`.
    #[prop(into, optional)]
    empty: Option<ViewFn>,
    /// The content.
    #[prop(optional)]
    children: Option<ChildrenFn>,
) -> impl IntoView {
    let session: SessionCheck = expect_context();
    let unreachable = session.unreachable();
    let person = session.capabilities();
    // A memo: what is on screen is only drawn again when the state changes, so that a retry
    // leaves the button, and the focus on it, where they are.
    let now = Memo::new(move |_| shown(unreachable.get(), person.known(), state.get()));
    let loading = loading.unwrap_or_else(|| t("state.loading").into());
    let failed = failed.unwrap_or_else(|| t("state.load-failed").into());

    move || match now.get()? {
        State::Loading => Some(view! { <Loading text=loading.clone()/> }.into_any()),
        State::Failed => Some(
            view! {
                <Banner
                    text=failed.clone()
                    kind=MessageKind::Error
                    close_label=t("state.retry")
                    on_close=move |()| {
                        if let Some(retry) = on_retry {
                            retry.run(());
                        }
                    }
                    loading=retrying
                />
            }
            .into_any(),
        ),
        State::Empty => empty.as_ref().map(ViewFn::run),
        State::Ready => children.as_ref().map(|children| children().into_any()),
    }
}

/// Asks again for what [`load`] asked for.
#[derive(Clone, Copy)]
pub struct Retry {
    /// Runs the request once more. What failed stays until the answer is in.
    pub run: Callback<()>,
    /// A request is under way.
    pub busy: RwSignal<bool>,
}

/// Asks with `ask` and puts the answer into `into`: now, with the returned [`Retry`], and by
/// itself when the session can be checked again and the request had failed.
pub fn load<T, E, Asking>(
    ask: impl Fn() -> Asking + Send + Sync + 'static,
    into: RwSignal<Option<Result<T, E>>>,
) -> Retry
where
    T: Send + Sync + 'static,
    E: Send + Sync + 'static,
    Asking: Future<Output = Result<T, E>> + 'static,
{
    let busy = RwSignal::new(false);
    let ask = StoredValue::new(ask);
    let run = Callback::new(move |()| {
        // Not twice at a time, and not for a page that is gone.
        if busy.try_get_untracked() != Some(false) {
            return;
        }
        let Some(asking) = ask.try_with_value(|ask| ask()) else {
            return;
        };
        busy.set(true);
        spawn_local(async move {
            let answer = asking.await;
            // The page may be gone by now.
            let _ = busy.try_set(false);
            let _ = into.try_set(Some(answer));
        });
    });
    run.run(());
    let session = use_context::<SessionCheck>();
    Effect::new(move |before: Option<bool>| {
        let unreachable = session.is_some_and(|session| session.unreachable().get());
        let failed = into.with_untracked(|into| matches!(into, Some(Err(_))));
        if before == Some(true) && !unreachable && failed && !busy.get_untracked() {
            into.set(None);
            run.run(());
        }
        unreachable
    });
    Retry { run, busy }
}

#[derive(Deserialize)]
struct Refusal {
    reason: String,
}

/// Reads the JSON at `address`. A person whose session has ended leaves the workspace. An error
/// is any other answer, or none in time.
async fn get<T: DeserializeOwned>(address: &'static str) -> Result<T, ()> {
    let answer = pin!(async {
        let response = Request::get(address).send().await.map_err(|_| ())?;
        if response.ok() {
            return response.json::<T>().await.map_err(|_| ());
        }
        let refusal = response.json::<Refusal>().await;
        let reason = refusal.map(|refusal| refusal.reason).unwrap_or_default();
        if let Some(to) = sign_in::destination(response.status(), &reason) {
            // Fails only for an address that is none, which these are not.
            let _ = window().location().replace(to);
        }
        Err(())
    });
    match select(answer, TimeoutFuture::new(sign_in::LIMIT_MS)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Err(()),
    }
}

/// What a page reads from the server. It is asked for each time the page is made, so that
/// nothing old shows.
pub struct PageData<T: 'static> {
    answer: RwSignal<Option<Result<T, ()>>>,
    retry: Retry,
}

impl<T> Clone for PageData<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for PageData<T> {}

impl<T: DeserializeOwned + Send + Sync + 'static> PageData<T> {
    /// Asks for `address` with `GET`.
    pub fn get(address: &'static str) -> Self {
        let answer = RwSignal::new(None);
        let retry = load(move || get(address), answer);
        Self { answer, retry }
    }

    /// The state for [`PageStates`], where `empty` says whether an answer has nothing to show.
    pub fn state(self, empty: fn(&T) -> bool) -> Signal<State> {
        Signal::derive(move || self.answer.with(|answer| State::of(answer.as_ref(), empty)))
    }

    /// Reads the data, once there is some.
    pub fn with<U>(self, read: impl FnOnce(&T) -> U) -> Option<U> {
        self.answer
            .with(|answer| answer.as_ref()?.as_ref().ok().map(read))
    }

    pub fn retry(self) -> Retry {
        self.retry
    }
}

#[cfg(test)]
mod tests {
    use super::{shown, State};

    #[test]
    fn a_page_shows_nothing_of_its_own_before_the_session_is_confirmed() {
        for state in [State::Loading, State::Failed, State::Empty, State::Ready] {
            assert_eq!(shown(true, false, state), None);
            assert_eq!(shown(true, true, state), None);
            assert_eq!(shown(false, false, state), Some(State::Loading));
            assert_eq!(shown(false, true, state), Some(state));
        }
    }
}
