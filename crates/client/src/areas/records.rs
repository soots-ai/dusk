//! A record that is open: in a side window over its list, and as a page of its own. Its register
//! gives what it holds, and areas add their sections to it. See docs/areas.md.

use leptos::{prelude::*, text_prop::TextProp, wasm_bindgen::JsValue};
use leptos_router::{location::State, NavigateOptions};

use super::{Area, OpenRecord};
use crate::{
    capability::Capability,
    components::{
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        side_panel::SidePanel,
    },
    i18n::{t, t_with},
    icons::Icon,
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
// No area of the program has one yet.
#[allow(dead_code)]
pub fn section(heading: String, body: impl IntoView + 'static) -> AnyView {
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

/// Goes to `to`, in a history entry that [`leave`] can go back from.
pub fn enter(navigate: &impl Fn(&str, NavigateOptions), to: &str) {
    let number = OPENED + js_sys::Math::random();
    let options = NavigateOptions {
        scroll: false,
        state: State::new(Some(JsValue::from_f64(number))),
        ..Default::default()
    };
    navigate(to, options);
}

/// Goes back to what this history entry was opened from. An address that was opened by itself,
/// as a shared link is, has nothing behind it: this goes to `otherwise` then, with `replace` in
/// the place of the entry.
pub fn leave(navigate: &impl Fn(&str, NavigateOptions), otherwise: &str, replace: bool) {
    let history = window().history();
    let opened = history
        .as_ref()
        .ok()
        .and_then(|history| history.state().ok()?.as_f64())
        .is_some_and(|number| number >= OPENED);
    match history {
        Ok(history) if opened && history.back().is_ok() => {}
        _ => {
            let options = NavigateOptions {
                scroll: false,
                replace,
                ..Default::default()
            };
            navigate(otherwise, options);
        }
    }
}

/// The summary, what areas add to it, and who made the record.
fn body(terms: Terms, detail: Detail) -> impl IntoView {
    let open = OpenRecord {
        register: terms.register,
        id: detail.id,
    };
    let sections = super::ALL
        .iter()
        .filter_map(|area| (area.record_section)(&open))
        .collect_view();
    view! {
        <div class="dsum">{detail.summary.run()}</div>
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
    on_edit: Callback<()>,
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
    let footer = ViewFn::from(move || {
        view! {
            {move || {
                shown
                    .get()
                    .then(|| {
                        view! {
                            <Button
                                label=t("records.edit")
                                icon=Icon::Pencil
                                kind=ButtonKind::Outlined
                                capability=Capability::EditRecords
                                on_press=on_edit
                            />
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
    on_edit: Callback<()>,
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
                        <Button
                            label=t("records.edit")
                            icon=Icon::Pencil
                            kind=ButtonKind::Outlined
                            capability=Capability::EditRecords
                            on_press=on_edit
                        />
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
