//! A record that is open: in a side window over its list, and as a page of its own. Its register
//! gives what it holds, and areas add their sections to it. See docs/areas.md.

use leptos::{prelude::*, text_prop::TextProp, wasm_bindgen::JsValue};
use leptos_router::{hooks::use_location, location::State, NavigateOptions};
use serde::{Deserialize, Serialize};

use super::{Area, OpenRecord};
use crate::{
    capability::Capability,
    components::{
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        side_panel::{Back, SidePanel},
    },
    i18n::{t, t_with},
    icons::Icon,
    page_area,
    page_states::{confirmed, confirmed_once, PageStates, Retry, State as PageState},
    sign_in::Unreachable,
    Page,
};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/records/en.json"),
        include_str!("../../locales/records/nl.json"),
    ],
    ..Area::EMPTY
};

/// What a register calls what it holds.
#[derive(Clone, Copy)]
pub struct Terms {
    /// The address under which its records have their pages, such as `/registers/inventory`.
    pub register: &'static str,
    /// The key of the register's name.
    pub name: &'static str,
    /// The key of the line under a record's name: the register and the formal term.
    pub subtitle: &'static str,
}

/// A record that the person may see.
#[derive(Clone)]
pub struct Detail {
    pub id: String,
    pub name: String,
    /// What the record is, shown first.
    pub summary: ViewFn,
    /// The register's own sections, shown below the summary. Nothing unless it gives them.
    pub sections: ViewFn,
    /// Who made and last changed it, shown last.
    pub meta: String,
}

/// Why a record is not shown.
#[derive(Clone, Copy, PartialEq)]
pub enum Problem {
    /// There is none, or the person may not see it: nothing tells which.
    Hidden,
    Failed,
}

/// The record that is open, once the server has answered.
pub type Loaded = Option<Result<Detail, Problem>>;

/// A section of an open record, below its summary.
pub fn section(heading: impl IntoView + 'static, body: impl IntoView + 'static) -> AnyView {
    view! {
        <div class="dsec">
            <h3>{heading}</h3>
            {body}
        </div>
    }
    .into_any()
}

/// A history entry numbered at least this has behind it what it was opened from. The page area
/// numbers the others below it.
const OPENED: f64 = 1.0;

/// The state, as JSON, of the history entry of a window that was opened from the window of
/// another record.
#[derive(Deserialize, Serialize)]
struct Trail {
    /// The number of the entry, which the page area reads too.
    number: f64,
    /// The key of what the record before this one is.
    kind: String,
    /// The name it had.
    name: String,
    /// How many records lead back.
    steps: i32,
    /// Whether the first of them has behind it what it was opened from.
    listed: bool,
}

impl Trail {
    fn back(self) -> Back {
        // A long name is cut, so that the button stays small.
        let mut name = self.name;
        if name.chars().count() > BACK_NAME {
            name = name.chars().take(BACK_NAME - 1).chain(['…']).collect();
        }
        let back = Back::new(t_with(
            "records.back-to",
            &[("label", &t(&self.kind)), ("name", &name)],
        ));
        if self.steps > 1 {
            let count = self.steps.to_string();
            back.steps(t_with("records.steps-back", &[("count", &count)]))
        } else {
            back
        }
    }
}

/// The longest name the back button shows.
const BACK_NAME: usize = 46;

fn history_state() -> Option<JsValue> {
    window().history().ok()?.state().ok()
}

fn trail() -> Option<Trail> {
    serde_json::from_str(&history_state()?.as_string()?).ok()
}

/// Whether this history entry has behind it what it was opened from.
fn opened() -> bool {
    history_state()
        .and_then(|state| page_area::number_of(&state))
        .is_some_and(|number| number >= OPENED)
}

/// The path and query in the address bar.
fn address() -> Option<String> {
    let location = window().location();
    Some(location.pathname().ok()? + &location.search().ok()?)
}

/// Goes to `to`, with `replace` in the place of this history entry, and in a new one otherwise.
fn go(navigate: &impl Fn(&str, NavigateOptions), to: &str, state: JsValue, replace: bool) {
    let before = address();
    let options = NavigateOptions {
        scroll: false,
        replace,
        state: State::new(Some(state.clone())),
        ..Default::default()
    };
    navigate(to, options);
    // The router adds no entry for the address that it takes for the one on screen, and after a
    // jump back over several entries it can be wrong about which that is.
    if !replace && address() == before && before.as_deref() != Some(to) {
        if let Ok(history) = window().history() {
            // It fails only for a document that is not shown.
            let _ = history.push_state_with_url(&state, "", Some(to));
        }
    }
}

/// Goes to `to`, in a history entry that [`leave`] can go back from.
pub fn enter(navigate: &impl Fn(&str, NavigateOptions), to: &str) {
    let number = OPENED + js_sys::Math::random();
    go(navigate, to, JsValue::from_f64(number), false);
}

/// Goes to `to`, the window of another record, from the window of the record named `name`.
/// `kind` is the key of what that record is. The new window leads back to it.
pub fn follow(navigate: &impl Fn(&str, NavigateOptions), to: &str, kind: &str, name: &str) {
    let before = trail();
    let trail = Trail {
        number: OPENED + js_sys::Math::random(),
        kind: kind.into(),
        name: name.into(),
        steps: before.as_ref().map_or(0, |before| before.steps) + 1,
        listed: before.map_or_else(opened, |before| before.listed),
    };
    match serde_json::to_string(&trail) {
        Ok(state) => go(navigate, to, JsValue::from_str(&state), false),
        Err(_) => enter(navigate, to),
    }
}

/// Closes a window, and with it those it was opened from: the list shows then. `list` is the
/// address of the list, for an address that was opened by itself.
pub fn close(navigate: &impl Fn(&str, NavigateOptions), list: &str) {
    let Some(trail) = trail() else {
        return leave(navigate, list, true);
    };
    // Back past every record, to what the first of them was opened from.
    let back = trail.listed
        && window()
            .history()
            .is_ok_and(|history| history.go_with_delta(-(trail.steps + 1)).is_ok());
    if !back {
        go(navigate, list, JsValue::UNDEFINED, true);
    }
}

/// Goes back to what this history entry was opened from. An address that was opened by itself,
/// as a shared link is, has nothing behind it: this goes to `otherwise` then, with `replace` in
/// the place of the entry.
pub fn leave(navigate: &impl Fn(&str, NavigateOptions), otherwise: &str, replace: bool) {
    match window().history() {
        Ok(history) if opened() && history.back().is_ok() => {}
        _ => go(navigate, otherwise, JsValue::UNDEFINED, replace),
    }
}

/// The button that changes the record, for a record that can be changed.
fn edit_button(on_edit: Option<Callback<()>>) -> Option<impl IntoView> {
    on_edit.map(|on_edit| {
        view! {
            <Button
                label=t("records.edit")
                icon=Icon::Pencil
                kind=ButtonKind::Outlined
                capability=Capability::EditRecords
                on_press=on_edit
            />
        }
    })
}

/// The summary, what areas add to it, and who made the record.
fn body(terms: Terms, detail: Detail) -> impl IntoView {
    let open = OpenRecord {
        register: terms.register,
        id: detail.id,
        name: detail.name,
    };
    let sections = super::ALL
        .iter()
        .filter_map(|area| (area.record_section)(&open))
        .collect_view();
    view! {
        <div class="dsum">{detail.summary.run()}</div>
        {detail.sections.run()}
        {sections}
        <p class="record-meta">{detail.meta}</p>
    }
}

/// What there is of the open record. It changes less often than what the record holds, so that a
/// retry that fails again leaves the button, and the focus on it, where they are. Until the
/// session is confirmed it is loading, whatever the server gave for the record.
fn progress(record: Signal<Loaded>, confirmed: Memo<bool>) -> Memo<Result<PageState, Problem>> {
    Memo::new(move |_| {
        if !confirmed.get() {
            return Ok(PageState::Loading);
        }
        record.with(|record| match record {
            None => Ok(PageState::Loading),
            Some(Err(problem)) => Err(*problem),
            Some(Ok(_)) => Ok(PageState::Ready),
        })
    })
}

/// The side window over a list.
#[component]
pub fn RecordWindow(
    terms: Terms,
    open: Signal<bool>,
    record: Signal<Loaded>,
    on_close: Callback<()>,
    on_open_page: Callback<()>,
    /// Without one the record cannot be changed, and there is no button for it.
    #[prop(optional)]
    on_edit: Option<Callback<()>>,
    /// Asks for the record again after it could not be had.
    retry: Retry,
) -> impl IntoView {
    let confirmed = confirmed();
    let title = move || {
        if !confirmed.get() {
            return t(terms.name);
        }
        record.with(|record| match record {
            None => t("records.loading"),
            Some(Err(Problem::Hidden)) => t("records.hidden"),
            Some(Err(Problem::Failed)) => t(terms.name),
            Some(Ok(detail)) => detail.name.clone(),
        })
    };
    let progress = progress(record, confirmed);
    let opened = confirmed_once();
    let shown = Memo::new(move |_| progress.get() == Ok(PageState::Ready));
    let description = Signal::derive(move || shown.get().then(|| t(terms.subtitle)));
    let address = use_location().search;
    let back = Signal::derive(move || {
        // Another address is another history entry.
        address.track();
        // No record's name shows while the session cannot be checked.
        confirmed.get().then(trail).flatten().map(Trail::back)
    });
    let on_back = Callback::new(|()| {
        if let Ok(history) = window().history() {
            // It fails only for a document that is not shown.
            let _ = history.back();
        }
    });
    let footer = ViewFn::from(move || {
        view! {
            {move || {
                shown
                    .get()
                    .then(|| {
                        view! {
                            {edit_button(on_edit)}
                            <Button
                                label=t("records.open-page")
                                icon=Icon::ExternalLink
                                kind=ButtonKind::Outlined
                                on_press=on_open_page
                            />
                        }
                    })
            }}
            <Button label=t("records.close") on_press=on_close/>
        }
    });

    view! {
        <SidePanel
            open=Signal::derive(move || open.get() && opened.get())
            title=TextProp::from(title)
            close_label=t("records.close")
            on_close=on_close
            description=description
            back=back
            on_back=on_back
            footer=Some(footer)
        >
            {move || match progress.get() {
                Err(Problem::Hidden) => {
                    view! { <p class="state">{t("records.hidden-why")}</p> }.into_any()
                }
                Err(Problem::Failed) => {
                    view! {
                        <Banner
                            text=t("records.load-failed")
                            kind=MessageKind::Error
                            close_label=t("state.retry")
                            on_close=retry.run
                            loading=retry.busy
                        />
                    }
                        .into_any()
                }
                Ok(PageState::Ready) => {
                    (move || record.get().and_then(Result::ok).map(|detail| body(terms, detail)))
                        .into_any()
                }
                Ok(_) => {
                    view! {
                        <Unreachable/>
                        <PageStates state=PageState::Loading/>
                    }
                        .into_any()
                }
            }}
        </SidePanel>
    }
}

/// The page of one record.
#[component]
pub fn RecordPage(
    terms: Terms,
    record: Signal<Loaded>,
    on_back: Callback<()>,
    /// Without one the record cannot be changed, and there is no button for it.
    #[prop(optional)]
    on_edit: Option<Callback<()>>,
    /// Asks for the record again after it could not be had.
    retry: Retry,
) -> impl IntoView {
    let back = move || {
        view! {
            <Button
                label=t("records.back")
                icon=Icon::ArrowLeft
                kind=ButtonKind::Outlined
                on_press=on_back
            />
        }
    };
    let shown = move |detail: Detail| {
        view! {
            <Page
                title=detail.name.clone()
                description=t(terms.subtitle)
                actions=move || {
                    view! {
                        {back()}
                        {edit_button(on_edit)}
                    }
                }
            />
            <div class="record-card">
                <div class="record-card-body">{body(terms, detail)}</div>
            </div>
        }
    };
    let confirmed = confirmed();
    let progress = progress(record, confirmed);
    // Nor does the name of the tab keep the record's when the session cannot be checked.
    Effect::new(move |before: Option<bool>| {
        let now = confirmed.get();
        if before == Some(true) && !now {
            document().set_title(&t_with("page.title", &[("page", &t(terms.name))]));
        }
        now
    });

    move || match progress.get() {
        Err(Problem::Hidden) => view! {
            <Page title=t("records.hidden") actions=back/>
            <p class="state">{t("records.hidden-why")}</p>
        }
        .into_any(),
        Err(Problem::Failed) => view! {
            <Page title=t(terms.name) actions=back/>
            <PageStates
                state=PageState::Failed
                failed=t("records.load-failed")
                on_retry=retry.run
                retrying=retry.busy
            />
        }
        .into_any(),
        Ok(PageState::Ready) => (move || record.get().and_then(Result::ok).map(shown)).into_any(),
        // No heading yet: its text is the record's name.
        Ok(_) => view! {
            <Unreachable/>
            <PageStates state=PageState::Loading/>
        }
        .into_any(),
    }
}
