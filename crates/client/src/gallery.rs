//! Every component of the library in every state that applies, for development.
//! Only built with the Cargo feature `gallery`.

use leptos::{prelude::*, text_prop::TextProp};

use crate::{
    components::{button::Button, nav_link::NavLink},
    Page,
};

#[component]
pub fn Gallery() -> impl IntoView {
    view! {
        <Page title="Gallery"/>
        <h2>"Button"</h2>
        <ButtonExample caption="Normal" label="Save"/>
        <ButtonExample caption="Loading" label="Send" loading=true/>
        <ButtonExample caption="Disabled" label="Delete" disabled=true/>
        <ButtonExample caption="Hidden by the caller" label="Archive" hidden=true/>
        <h2>"Navigation link"</h2>
        <NavLinkExample caption="Normal" href="/tasks" label="Open tasks"/>
        <NavLinkExample caption="Current page" href="/gallery" label="This gallery" current=true/>
        <NavLinkExample
            caption="Hidden by the caller"
            href="/reports"
            label="Old reports"
            hidden=true
        />
    }
}

/// One state of the navigation link, on the surface of the navigation.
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
            <figcaption>{caption}</figcaption>
            <div class="nav-ground">
                <NavLink href=href label=label current=current hidden=hidden/>
            </div>
        </figure>
    }
}

/// One state of the button, with how often it was activated.
#[component]
fn ButtonExample(
    caption: &'static str,
    #[prop(into)] label: TextProp,
    #[prop(optional)] loading: bool,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] hidden: bool,
) -> impl IntoView {
    let activations = RwSignal::new(0_u32);

    view! {
        <figure class="example">
            <figcaption>{caption}</figcaption>
            <Button
                label=label
                on_press=move |()| activations.update(|count| *count += 1)
                loading=loading
                disabled=disabled
                hidden=hidden
            />
            <p>"Activations: " {activations}</p>
        </figure>
    }
}
