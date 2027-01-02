//! The help button of the workspace. It shows the help that an area gives the page on screen,
//! with only what the person may do. See docs/areas.md.

use leptos::{prelude::*, text_prop::TextProp};
use leptos_router::hooks::use_location;

use crate::{
    areas::{self, Help, HelpPart},
    capability::Capabilities,
    components::page_help::{PageHelp, Part},
    i18n::t,
    is_current,
};

/// How many views on screen say that there is no page at the address.
#[derive(Clone, Copy)]
pub struct NoPage(RwSignal<usize>);

impl NoPage {
    pub fn new() -> Self {
        Self(RwSignal::new(0))
    }

    /// Says so for as long as the view that calls it is on screen.
    pub fn shown(self) {
        self.0.update(|count| *count += 1);
        on_cleanup(move || {
            self.0.try_update(|count| *count -= 1);
        });
    }
}

/// Every help that the areas give.
fn helps() -> impl Iterator<Item = &'static Help> {
    areas::ALL.iter().flat_map(|area| area.help)
}

/// The help of the page at `path`.
fn help_of(path: &str) -> Option<&'static Help> {
    helps().find(|help| is_current(help.page, path))
}

/// The key of the text that `part` has for the person, or `None` when it is not for them. While
/// the server has not said what they may do, they have no capability.
fn text_of(part: &HelpPart, person: Capabilities) -> Option<&'static str> {
    let has = |capability| person.allows(Some(capability)) == Some(true);
    if part.capability.is_some_and(|needed| !has(needed)) {
        return None;
    }
    match part.fuller {
        Some((capability, key)) if has(capability) => Some(key),
        _ => Some(part.text),
    }
}

/// One help button for all pages: its panel stays open when the page changes.
#[component]
pub fn WorkspaceHelp() -> impl IntoView {
    let person: Capabilities = expect_context();
    let NoPage(no_page) = expect_context();
    let path = use_location().pathname;
    // The address of the help of the page on screen.
    let shown = Memo::new(move |_| {
        if no_page.get() > 0 {
            return None;
        }
        path.with(|path| help_of(path).map(|help| help.page))
    });
    let current = move || shown.get().and_then(help_of);
    let title = move || current().map_or_else(String::new, |help| t(help.title));
    let intro = move || current().map_or_else(String::new, |help| t(help.intro));

    // The parts of every help, of which those of the page on screen show.
    let parts: Vec<Part> = helps()
        .flat_map(|help| help.parts.iter().map(move |part| (help.page, part)))
        .map(|(page, part)| {
            let key = Memo::new(move |_| {
                if shown.get() != Some(page) {
                    return None;
                }
                text_of(part, person)
            });
            let text = move || key.get().map_or_else(String::new, t);
            Part::new(t(part.heading), TextProp::from(text))
                .hidden(Signal::derive(move || key.get().is_none()))
        })
        .collect();

    view! {
        <PageHelp
            name=t("page-help.name")
            title=TextProp::from(title)
            intro=TextProp::from(intro)
            close_label=t("page-help.close")
            parts=parts
            hidden=Signal::derive(move || shown.get().is_none())
        />
    }
}
