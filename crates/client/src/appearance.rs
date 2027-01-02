//! The theme, in Settings, Appearance. It is kept on this device. See `docs/theme.md`.

use leptos::prelude::*;

use crate::{
    components::{
        button::{Button, ButtonKind},
        card::Card,
    },
    i18n::t,
    icons::Icon,
    theme::{self, Theme},
};

/// What there is to choose from, in the order of the buttons.
const THEMES: [(Theme, &str, Icon); 3] = [
    (Theme::Light, "settings.appearance.light", Icon::Sun),
    (Theme::Dark, "settings.appearance.dark", Icon::Moon),
    (Theme::System, "settings.appearance.system", Icon::Monitor),
];

#[component]
pub fn Appearance() -> impl IntoView {
    let chosen = RwSignal::new(theme::chosen());
    // Reads nothing that changes, so each button is made once and keeps the focus.
    let buttons = move || {
        THEMES
            .into_iter()
            .map(|(theme, label, icon)| {
                let marked = Memo::new(move |_| chosen.get() == theme);
                let kind = Signal::derive(move || {
                    if marked.get() {
                        ButtonKind::Filled
                    } else {
                        ButtonKind::Quiet
                    }
                });
                view! {
                    <Button
                        label=t(label)
                        icon=icon
                        kind=kind
                        attr:aria-pressed=move || marked.get().to_string()
                        on_press=move |()| {
                            theme::choose(theme);
                            chosen.set(theme);
                        }
                    />
                }
            })
            .collect_view()
    };

    view! {
        <Card
            title=t("settings.appearance.theme")
            description=Some(t("settings.appearance.description"))
        >
            <div class="choices" role="group" aria-label=t("settings.appearance.theme")>
                {buttons}
            </div>
            <p class="card-note">{t("settings.appearance.note")}</p>
        </Card>
    }
}
