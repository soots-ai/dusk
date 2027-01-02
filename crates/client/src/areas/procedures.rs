//! Procedures: those that are started, which is none yet, and the installed packs that one can be
//! started from.

use leptos::prelude::*;
use leptos_router::path;

use super::{installed_packs, route, Area, Help, HelpPart, Link};
use crate::{
    capability::{self, Capability},
    components::card::Card,
    i18n::t,
    icons::Icon,
    no_pack::NoPack,
    page_states::PageStates,
    Page,
};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/procedures/en.json"),
        include_str!("../../locales/procedures/nl.json"),
    ],
    link: Some(Link {
        href: "/procedures",
        label: "nav.procedures",
        icon: Icon::ListChecks,
    }),
    help: &[HELP],
    pages: || {
        vec![route(path!("/procedures"), || {
            view! {
                <Page title=t("nav.procedures")/>
                <Procedures/>
            }
        })]
    },
    ..Area::EMPTY
};

#[component]
fn Procedures() -> impl IntoView {
    let packs = installed_packs();
    let installs = capability::permitted(Some(Capability::ManagePacks));
    let available = move || {
        packs.with(|packs| {
            packs
                .iter()
                .map(|pack| {
                    view! {
                        <li class="pack">
                            <div class="pack-text">
                                <b class="pack-name">{pack.name.clone()}</b>
                                <span class="pack-sub">{pack.description()}</span>
                            </div>
                        </li>
                    }
                })
                .collect_view()
        })
    };

    view! {
        <PageStates
            state=packs.state(Vec::is_empty)
            on_retry=packs.retry().run
            retrying=packs.retry().busy
            empty=|| view! { <NoPack/> }
        >
            <div class="procedures">
                <Card
                    title=t("procedures.yours.title")
                    description=Some(t("procedures.yours.none"))
                >
                    <p class="pack-none">{t("procedures.yours.empty")}</p>
                </Card>
                <Card title=t("procedures.available.title")>
                    <ul class="pack-list">{available}</ul>
                    <p class="card-note">
                        {move || {
                            t(
                                if installs.get() {
                                    "procedures.available.install"
                                } else {
                                    "procedures.available.ask"
                                },
                            )
                        }}
                    </p>
                </Card>
            </div>
        </PageStates>
    }
}

const HELP: Help = Help {
    page: "/procedures",
    title: "nav.procedures",
    intro: "procedures.help.intro",
    parts: &[
        HelpPart::new(
            "procedures.help.checklist.title",
            "procedures.help.checklist.text",
        ),
        HelpPart::new(
            "procedures.help.overview.title",
            "procedures.help.overview.text",
        ),
        HelpPart::new(
            "procedures.help.templates.title",
            "procedures.help.templates.text",
        ),
        HelpPart::new("procedures.help.brief.title", "procedures.help.brief.text"),
        HelpPart::new(
            "procedures.help.history.title",
            "procedures.help.history.text",
        )
        .needs(Capability::ReadProcedureHistory),
        HelpPart::new(
            "procedures.help.settings.title",
            "procedures.help.settings.text",
        )
        .needs(Capability::ManageProcedure),
        HelpPart::new("procedures.help.fit.title", "procedures.help.fit.text").fuller(
            Capability::ReadProcedureHistory,
            "procedures.help.fit.with-history",
        ),
    ],
};
