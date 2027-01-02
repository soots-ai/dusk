//! The links between risks and safeguards, as sections of an open record: the safeguards of a
//! risk, and the risks that a safeguard helps with.

use std::collections::HashSet;

use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use leptos_router::hooks::{use_location, use_navigate};
use serde::{de::DeserializeOwned, Deserialize};

use super::{ask, load, plain, Failure, CONFIRMED_MS};
use crate::{
    areas::{records, registers::checks::Outcome, OpenRecord},
    capability::{self, Capability},
    components::{
        badge::{Badge, BadgeKind},
        banner::{Banner, MessageKind},
        button::{Button, ButtonKind},
        select::Select,
        toast::{Toast, ToastStack},
    },
    i18n::t,
    icons::Icon,
    page_area::Scrolling,
    page_states::{PageStates, Retry, State},
};

/// A record on the other side of a link.
#[derive(Clone, Deserialize)]
struct Named {
    id: String,
    title: String,
    /// What the checks of a linked safeguard say. Empty while it has not been checked.
    #[serde(default)]
    checks: Vec<Outcome>,
}

/// The safeguards of a risk, and those that could be linked to it.
#[derive(Clone, Deserialize)]
struct OfRisk {
    linked: Vec<Named>,
    other: Vec<Named>,
}

/// The risks that a safeguard helps with.
#[derive(Clone, Deserialize)]
struct OfSafeguard {
    risks: Vec<Named>,
}

/// What a message says after a link was made or removed, or when that did not work.
#[derive(Clone, Copy, PartialEq)]
enum Said {
    Linked,
    Unlinked,
    ChooseFirst,
    NotAllowed,
    NotSaved,
}

impl Said {
    fn key(self) -> &'static str {
        match self {
            Self::Linked => "safeguards.linked",
            Self::Unlinked => "safeguards.unlinked",
            Self::ChooseFirst => "safeguards.link.first",
            Self::NotAllowed => "safeguards.error.not-allowed",
            Self::NotSaved => "inventory.error.not-saved",
        }
    }

    fn failed(self) -> bool {
        matches!(self, Self::NotAllowed | Self::NotSaved)
    }
}

/// What the safeguards add to an open record.
pub(in super::super) fn section(record: &OpenRecord) -> Option<AnyView> {
    let id = record.id.clone();
    let name = record.name.clone();
    match record.register {
        "/registers/risks" => Some(view! { <Managed risk=id name=name/> }.into_any()),
        "/registers/safeguards" => {
            Some(view! { <HelpsWith safeguard=id name=name/> }.into_any())
        }
        _ => None,
    }
}

/// Opens a record of `register`: in the window, at the address that `window` starts, when a
/// window is open now, and on its page from a page. The window leads back to the record that is
/// open now, which `from` names: the key of what it is, and its name.
pub(in super::super) fn open_other(
    register: &'static str,
    window: &'static str,
    from: (&'static str, String),
) -> Callback<String> {
    let navigate = use_navigate();
    let scrolling: Scrolling = expect_context();
    let path = use_location().pathname;
    Callback::new(move |id: String| {
        let path = path.get_untracked();
        if path == "/registers" {
            scrolling.remember(&path);
            records::follow(&navigate, &format!("{window}{id}"), from.0, &from.1);
        } else {
            records::enter(&navigate, &format!("{register}/{id}"));
        }
    })
}

/// A heading with the number of links there are.
fn heading(key: &str, count: usize) -> impl IntoView {
    view! {
        {t(key)}
        {(count > 0).then(|| view! { " " <span class="record-count">{count}</span> })}
    }
}

/// One linked record, which opens it. `kind` is the key of what it is.
fn link(record: Named, kind: &'static str, open: Callback<String>) -> impl IntoView {
    let id = record.id;
    view! {
        <span class="record-link">
            <Button
                label=record.title
                kind=ButtonKind::Quiet
                attr:data-kind-name=t(kind)
                on_press=move |()| open.run(id.clone())
            />
        </span>
    }
}

/// A section that shows what the server gives at `address`, once it has.
fn section_of<T>(
    address: String,
    key: &'static str,
    into: RwSignal<Option<Result<T, Failure>>>,
    ready: impl Fn(T, Retry) -> AnyView + Send + Sync + 'static,
) -> impl IntoView
where
    T: Clone + DeserializeOwned + Send + Sync + 'static,
{
    let address = Memo::new(move |_| Some(address.clone()));
    let retry = load(address, into);
    move || match into.get() {
        None => records::section(t(key), view! { <PageStates state=State::Loading/> }),
        Some(Err(_)) => records::section(
            t(key),
            view! {
                <Banner
                    text=t("records.load-failed")
                    kind=MessageKind::Error
                    close_label=t("state.retry")
                    on_close=retry.run
                    loading=retry.busy
                />
            },
        ),
        Some(Ok(links)) => ready(links, retry),
    }
}

/// The risks that a safeguard helps with.
#[component]
fn HelpsWith(safeguard: String, name: String) -> impl IntoView {
    let open = open_other(
        "/registers/risks",
        "/registers?tab=risks&record=",
        ("safeguards.column.title", name),
    );
    let address = format!("/api/safeguards/{}/risks", plain(&safeguard));
    let into = RwSignal::new(None::<Result<OfSafeguard, Failure>>);
    section_of(
        address,
        "safeguards.column.risks",
        into,
        move |links, _| {
            let count = links.risks.len();
            let risks = links
                .risks
                .into_iter()
                .map(|risk| view! { <li>{link(risk, "risks.column.title", open)}</li> })
                .collect_view();
            let body = if count == 0 {
                view! { <p class="record-hint muted">{t("safeguards.risks.none")}</p> }.into_any()
            } else {
                view! { <ul class="record-links">{risks}</ul> }.into_any()
            };
            records::section(heading("safeguards.column.risks", count), body)
        },
    )
}

/// The names of the choice, each of which stands for one safeguard only.
pub(in super::super) fn options<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut taken = HashSet::new();
    names
        .map(|name| {
            let mut option = name.to_string();
            let mut number = 1;
            while !taken.insert(option.clone()) {
                number += 1;
                option = format!("{name} ({number})");
            }
            option
        })
        .collect()
}

/// The safeguards of a risk, and for a person who may edit the way to link and to unlink.
#[component]
fn Managed(risk: String, name: String) -> impl IntoView {
    let open = open_other(
        "/registers/safeguards",
        "/registers?tab=safeguards&record=",
        ("risks.column.title", name),
    );
    let address = format!("/api/risks/{}/safeguards", plain(&risk));
    let into = RwSignal::new(None::<Result<OfRisk, Failure>>);
    let editor = capability::permitted(Some(Capability::EditRecords));
    // The place of the safeguard in the choice.
    let chosen = RwSignal::new(0);
    // A link is being made or removed.
    let busy = RwSignal::new(false);
    let said = RwSignal::new(None::<Said>);
    // The number of the newest message: only its own time takes it away.
    let messages = StoredValue::new(0_u64);
    let say = move |message: Said| {
        let Some(number) = messages.try_get_value().map(|number| number + 1) else {
            return;
        };
        messages.set_value(number);
        said.set(Some(message));
        // A failure stays until the person closes it.
        if !message.failed() {
            spawn_local(async move {
                TimeoutFuture::new(CONFIRMED_MS).await;
                if messages.try_get_value() == Some(number) {
                    said.set(None);
                }
            });
        }
    };
    let links = StoredValue::new(address.clone());
    // Links the safeguard with this id, or removes its link.
    let change = move |safeguard: String, unlink: bool, retry: Retry| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        said.set(None);
        let address = format!("{}/{safeguard}", links.get_value());
        spawn_local(async move {
            let request = if unlink {
                Request::delete(&address).build()
            } else {
                Request::put(&address).build()
            };
            let answer = ask::<OfRisk>(request).await;
            // The record may be closed by the time the answer is here.
            if busy.try_set(false).is_some() {
                return;
            }
            match answer {
                Ok(answer) => {
                    chosen.set(0);
                    into.set(Some(Ok(answer)));
                    say(if unlink { Said::Unlinked } else { Said::Linked });
                }
                Err(why) => {
                    say(if why == Failure::NotAllowed {
                        Said::NotAllowed
                    } else {
                        Said::NotSaved
                    });
                    // What stands on the page may no longer be so.
                    retry.run.run(());
                }
            }
        });
    };

    let shown = section_of(
        address,
        "safeguards.managed",
        into,
        move |safeguards: OfRisk, retry| {
            let count = safeguards.linked.len();
            let linked = safeguards
                .linked
                .into_iter()
                .map(|mut safeguard| {
                    let id = safeguard.id.clone();
                    let checks = std::mem::take(&mut safeguard.checks);
                    let checked = if checks.is_empty() {
                        view! {
                            <Badge text=t("safeguards.not-checked") kind=BadgeKind::Outlined/>
                        }
                        .into_any()
                    } else {
                        checks
                            .into_iter()
                            .map(Outcome::view)
                            .collect_view()
                            .into_any()
                    };
                    view! {
                        <li>
                            {link(safeguard, "safeguards.column.title", open)}
                            {checked}
                            <Button
                                label=t("safeguards.unlink")
                                icon=Icon::X
                                icon_only=true
                                kind=ButtonKind::Quiet
                                small=true
                                capability=Capability::EditRecords
                                attr:title=t("safeguards.unlink")
                                on_press=move |()| change(id.clone(), true, retry)
                            />
                        </li>
                    }
                })
                .collect_view();
            let names = options(safeguards.other.iter().map(|other| other.title.as_str()));
            let picked = names.clone();
            let shown = names.clone();
            let ids = StoredValue::new(
                safeguards
                    .other
                    .into_iter()
                    .map(|safeguard| safeguard.id)
                    .collect::<Vec<_>>(),
            );
            let body = view! {
                {if count == 0 {
                    view! { <p class="record-hint muted">{t("safeguards.none-linked")}</p> }
                        .into_any()
                } else {
                    view! { <ul class="record-links">{linked}</ul> }.into_any()
                }}
                <div class="record-link-add">
                    <Select
                        label=t("safeguards.column.title")
                        options=names
                        value=Signal::derive(move || shown.get(chosen.get()).cloned())
                        on_change=move |name: String| {
                            if let Some(at) = picked.iter().position(|option| *option == name) {
                                chosen.set(at);
                            }
                        }
                        hidden=Signal::derive(move || !editor.get())
                    />
                    <Button
                        label=t("safeguards.link")
                        icon=Icon::Link
                        kind=ButtonKind::Outlined
                        small=true
                        loading=busy
                        capability=Capability::EditRecords
                        on_press=move |()| {
                            let id = ids.with_value(|ids| ids.get(chosen.get_untracked()).cloned());
                            match id {
                                Some(id) => change(id, false, retry),
                                None => say(Said::ChooseFirst),
                            }
                        }
                    />
                </div>
            };
            records::section(heading("safeguards.managed", count), body)
        },
    );
    let quiet = Memo::new(move |_| said.get().is_none());

    view! {
        {shown}
        <ToastStack>
            <Toast
                text=move || said.get().map(|said| t(said.key())).unwrap_or_default()
                kind=Signal::derive(move || {
                    if said.get().is_some_and(Said::failed) {
                        MessageKind::Error
                    } else {
                        MessageKind::Info
                    }
                })
                close_label=t("inventory.toast.close")
                on_close=move |()| said.set(None)
                hidden=quiet
            />
        </ToastStack>
    }
}
