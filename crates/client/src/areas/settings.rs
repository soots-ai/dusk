//! Settings.

use super::{Area, Help, HelpPart, Link};
use crate::{capability::Capability, icons::Icon, settings};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/settings/en.json"),
        include_str!("../../locales/settings/nl.json"),
    ],
    link: Some(Link {
        href: "/settings",
        label: "nav.settings",
        icon: Icon::Settings,
    }),
    help: &[HELP],
    pages: settings::pages,
    ..Area::EMPTY
};

/// One help for every section of the settings. What takes a capability is what the menu of the
/// settings shows only to who has it.
const HELP: Help = Help {
    page: "/settings",
    title: "nav.settings",
    intro: "settings.help.intro",
    parts: &[
        HelpPart::new("settings.group.personal", "settings.help.personal"),
        HelpPart::new("settings.group.workspace", "settings.help.workspace")
            .needs(Capability::InvitePerson)
            .fuller(
                Capability::ManagePacks,
                "settings.help.workspace.with-packs",
            ),
        HelpPart::new("settings.group.security", "settings.help.security")
            .needs(Capability::ReadSecurityEvents),
        HelpPart::new("settings.group.reference", "settings.help.reference"),
    ],
};
