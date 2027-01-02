//! The settings pages: a menu of sections beside the section on screen. The menu holds only what
//! the person may open.

use leptos::prelude::*;
use leptos_router::{
    any_nested_route::AnyNestedRoute, hooks::use_navigate, path, NavigateOptions, StaticSegment,
};

use crate::{
    account::Account,
    appearance::Appearance,
    areas::{route, Invitations, People, ProcedurePacks, SecurityEvents, SecuritySettings},
    capability::{Capabilities, Capability},
    components::{card::Card, nav_link::NavLink},
    default_language::DefaultLanguage,
    i18n::t,
    icons::Icon,
    invitation_domains::InvitationDomains,
    language::OwnLanguage,
    page_states::PageStates,
    Page,
};

/// One section of the settings.
struct Section {
    href: &'static str,
    /// The key of its name.
    label: &'static str,
    icon: Icon,
    /// What opening it takes. The server asks for the same.
    capability: Option<Capability>,
}

/// The sections under one name in the menu.
struct Group {
    /// The key of the name.
    label: &'static str,
    sections: &'static [Section],
}

const ACCOUNT: Section = Section {
    href: "/settings/account",
    label: "settings.account.title",
    icon: Icon::User,
    capability: None,
};

const APPEARANCE: Section = Section {
    href: "/settings/appearance",
    label: "settings.appearance.title",
    icon: Icon::Palette,
    capability: None,
};

const LANGUAGE: Section = Section {
    href: "/settings/language",
    label: "settings.language.title",
    icon: Icon::Languages,
    capability: None,
};

/// What is set for the whole organization, at `/settings/organization`.
const ORGANIZATION: Section = Section {
    href: "/settings/organization",
    label: "settings.organization.title",
    icon: Icon::Building,
    capability: Some(Capability::InvitePerson),
};

/// The section that `/settings` opens for a person who may.
const PEOPLE: Section = Section {
    href: "/settings/people",
    label: "settings.people.title",
    icon: Icon::Users,
    capability: Some(Capability::InvitePerson),
};

const SECURITY: Section = Section {
    href: "/settings/security",
    label: "settings.security.title",
    icon: Icon::Shield,
    capability: Some(Capability::ReadSecurityEvents),
};

const PROCEDURES: Section = Section {
    href: "/settings/procedures",
    label: "settings.procedures.title",
    icon: Icon::Package,
    capability: Some(Capability::ManagePacks),
};

/// The one section that also shows at its address to a person who may not open it: it says so.
const EVENTS: Section = Section {
    href: "/settings/events",
    label: "settings.events.title",
    icon: Icon::ScrollText,
    capability: Some(Capability::ReadSecurityEvents),
};

const INVITES: Section = Section {
    href: "/settings/invites",
    label: "settings.invites.title",
    icon: Icon::Mail,
    capability: Some(Capability::InvitePerson),
};

const GROUPS: &[Group] = &[
    Group {
        label: "settings.group.personal",
        sections: &[ACCOUNT, APPEARANCE, LANGUAGE],
    },
    Group {
        label: "settings.group.workspace",
        sections: &[ORGANIZATION, PEOPLE, INVITES, PROCEDURES],
    },
    Group {
        label: "settings.group.security",
        sections: &[SECURITY, EVENTS],
    },
    Group {
        label: "settings.group.reference",
        sections: &[
            Section {
                href: "/settings/glossary",
                label: "settings.glossary.title",
                icon: Icon::BookOpen,
                capability: None,
            },
            Section {
                href: "/settings/about",
                label: "settings.about.title",
                icon: Icon::Info,
                capability: None,
            },
        ],
    },
];

/// `/settings` and the address of each section.
pub fn pages() -> Vec<AnyNestedRoute> {
    let start = route(path!("/settings"), || view! { <Settings/> });
    let sections = GROUPS
        .iter()
        .flat_map(|group| group.sections)
        .filter_map(|section| {
            // Every address is `/settings/` and the name of the section.
            let (settings, name) = section.href.trim_start_matches('/').split_once('/')?;
            Some(route(
                (StaticSegment(settings), StaticSegment(name)),
                move || view! { <Settings requested=section/> },
            ))
        });
    std::iter::once(start).chain(sections).collect()
}

/// The section to show at the address of `requested`, or at `/settings` without one. A section
/// that the person may not open gives the account, except for [`EVENTS`]. `None`: the server has
/// not said yet.
fn opened(requested: Option<&Section>, person: Capabilities) -> Option<&'static str> {
    let wanted = requested.unwrap_or(&PEOPLE);
    let allowed = person.allows(wanted.capability)?;
    let shows = allowed || wanted.href == EVENTS.href;
    Some(if shows { wanted.href } else { ACCOUNT.href })
}

#[component]
fn Settings(#[prop(optional)] requested: Option<&'static Section>) -> impl IntoView {
    let person: Capabilities = expect_context();
    let open = Memo::new(move |_| opened(requested, person));

    // The address of a section that is not the person's becomes that of what shows instead.
    let navigate = use_navigate();
    Effect::new(move |_| {
        let Some((requested, open)) = requested.zip(open.get()) else {
            return;
        };
        if requested.href != open {
            let options = NavigateOptions {
                replace: true,
                ..Default::default()
            };
            navigate(open, options);
        }
    });

    let link = move |section: &'static Section| {
        let current = Signal::derive(move || open.get() == Some(section.href));
        view! {
            <NavLink
                href=section.href
                label=t(section.label)
                icon=section.icon
                current=current
                capability=section.capability
            />
        }
    };
    let group = move |group: &'static Group| {
        // The name of a group shows only above a section.
        let shown = Memo::new(move |_| {
            group
                .sections
                .iter()
                .any(|section| person.allows(section.capability) == Some(true))
        });
        move || {
            shown.get().then(|| {
                view! {
                    <div class="sg">
                        <h2>{t(group.label)}</h2>
                        {group.sections.iter().map(link).collect_view()}
                    </div>
                }
            })
        }
    };
    let section_view = move |open: &str| {
        let mut sections = GROUPS.iter().flat_map(|group| group.sections);
        let section = sections.find(|section| section.href == open)?;
        Some(if section.href == ACCOUNT.href {
            view! { <Account/> }.into_any()
        } else if section.href == APPEARANCE.href {
            view! { <Appearance/> }.into_any()
        } else if section.href == LANGUAGE.href {
            view! { <OwnLanguage/> }.into_any()
        } else if section.href == EVENTS.href {
            view! { <SecurityEvents/> }.into_any()
        } else if section.href == SECURITY.href {
            view! { <SecuritySettings/> }.into_any()
        } else if section.href == PEOPLE.href {
            view! { <People/> }.into_any()
        } else if section.href == INVITES.href {
            view! { <Invitations/> }.into_any()
        } else if section.href == PROCEDURES.href {
            view! { <ProcedurePacks/> }.into_any()
        } else if section.href == ORGANIZATION.href {
            view! {
                <Card title=t(section.label)>
                    <InvitationDomains/>
                    <DefaultLanguage/>
                </Card>
            }
            .into_any()
        } else {
            // Nothing is in the other sections yet.
            view! { <Card title=t(section.label)>""</Card> }.into_any()
        })
    };
    let body = move || {
        let open = open.get();
        let shown = open.and_then(section_view);
        // `/settings` itself has the account, and with it the way to sign out, below the section
        // that it opens.
        let below = open.is_some_and(|open| open != ACCOUNT.href);
        let account = (requested.is_none() && below).then(|| view! { <Account/> });
        (shown, account)
    };

    view! {
        <Page title=t("nav.settings")/>
        <PageStates children=ChildrenFn::to_children(move || {
            view! {
                <div class="setlay">
                    <nav class="setnav" aria-label=t("nav.settings")>
                        {GROUPS.iter().map(group).collect_view()}
                    </nav>
                    <div class="setbody">{body}</div>
                </div>
            }
        })/>
    }
}
