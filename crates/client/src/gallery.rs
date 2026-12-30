//! Every component of the library in every state that applies, for development.
//! Only built with the Cargo feature `gallery`.

use leptos::prelude::*;

use crate::{
    components::{button::Button, nav_link::NavLink},
    i18n::{t, t_with},
    Page,
};

#[component]
pub fn Gallery() -> impl IntoView {
    view! {
        <Page title=t("gallery.title")/>
        <h2>{t("gallery.button")}</h2>
        <ButtonExample caption="gallery.normal" label="gallery.save"/>
        <ButtonExample caption="gallery.loading" label="gallery.send" loading=true/>
        <ButtonExample caption="gallery.disabled" label="gallery.delete" disabled=true/>
        <ButtonExample caption="gallery.hidden" label="gallery.archive" hidden=true/>
        <h2>{t("gallery.nav-link")}</h2>
        <NavLinkExample caption="gallery.normal" href="/tasks" label="gallery.open-tasks"/>
        <NavLinkExample
            caption="gallery.current"
            href="/gallery"
            label="gallery.this-gallery"
            current=true
        />
        <NavLinkExample
            caption="gallery.hidden"
            href="/reports"
            label="gallery.old-reports"
            hidden=true
        />
    }
}

/// One state of the navigation link, on the surface of the navigation. `caption` and `label` are
/// keys of the language files.
#[component]
fn NavLinkExample(
    caption: &'static str,
    href: &'static str,
    label: &'static str,
    #[prop(optional)] current: bool,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <div class="nav-ground">
                <NavLink href=href label=t(label) current=current hidden=hidden/>
            </div>
        </figure>
    }
}

/// One state of the button, with how often it was activated. `caption` and `label` are keys of
/// the language files.
#[component]
fn ButtonExample(
    caption: &'static str,
    label: &'static str,
    #[prop(optional)] loading: bool,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    let activations = RwSignal::new(0_u32);

    view! {
        <figure class="example">
            <figcaption>{t(caption)}</figcaption>
            <Button
                label=t(label)
                on_press=move |()| activations.update(|count| *count += 1)
                loading=loading
                disabled=disabled
                hidden=hidden
            />
            <p>
                {move || {
                    t_with("gallery.activations", &[("count", &activations.get().to_string())])
                }}
            </p>
        </figure>
    }
}
