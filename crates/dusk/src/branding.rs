//! Dusk's colours, logo and icon on the pages of the image's identity provider, through its own
//! theme settings. Those show a logo and icon on the sign in page only. See docs/image.md.

use axum::http::{HeaderValue, Method, StatusCode};
use serde_json::json;

use crate::{identity_setup::Provider, sign_in::CLIENT_ID};

/// Dusk's client, for its sign in page, and the identity provider's own, for all its other pages.
const CLIENTS: [&str; 2] = [CLIENT_ID, "rauthy"];
/// Dusk's symbol, which is its icon too.
const SYMBOL: &str = include_str!("../../client/favicon.svg");
/// Stands between the parts of a picture upload, and nowhere in the picture.
const BOUNDARY: &str = "dusk-picture";

/// The colours of crates/client/theme.css as the identity provider takes them: hue, saturation
/// and lightness. Its pages are 94% `bg` and 6% `text`, so those two are not Dusk's own values:
/// together they give a page Dusk's surface colour.
fn theme(client: &str) -> String {
    json!({
        "client_id": client,
        "light": {
            "text": [259, 14, 44],
            "text_high": [267, 64, 11],
            "bg": [280, 60, 98],
            "bg_high": [270, 30, 89],
            "action": [259, 51, 12],
            "accent": [335, 76, 44],
            "error": [0, 66, 47],
            "btn_text": "white",
            "theme_sun": "hsla(var(--action) / .7)",
            "theme_moon": "hsla(var(--accent) / .85)",
        },
        "dark": {
            "text": [262, 12, 58],
            "text_high": [0, 0, 100],
            "bg": [259, 47, 3],
            "bg_high": [265, 21, 21],
            "action": [335, 76, 44],
            "accent": [338, 100, 78],
            "error": [0, 91, 71],
            "btn_text": "white",
            "theme_sun": "hsla(var(--action) / .7)",
            "theme_moon": "hsla(var(--accent) / .85)",
        },
        "border_radius": "5px",
    })
    .to_string()
}

/// The form that uploads the symbol, as a logo and as an icon.
fn picture() -> String {
    format!(
        "--{BOUNDARY}\r\n\
         Content-Disposition: form-data; name=\"logo\"; filename=\"dusk.svg\"\r\n\
         Content-Type: image/svg+xml\r\n\r\n\
         {SYMBOL}\r\n--{BOUNDARY}--\r\n"
    )
}

/// Sets the colours, logo and icon of both clients. It can be done again. The key needs to
/// update clients.
pub async fn apply(provider: &Provider, key: &HeaderValue) -> Result<(), String> {
    let form = format!("multipart/form-data; boundary={BOUNDARY}");
    for client in CLIENTS {
        let settings = [
            (
                "colours",
                format!("/auth/v1/theme/{client}"),
                "application/json",
                theme(client),
            ),
            (
                "logo",
                format!("/auth/v1/clients/{client}/logo"),
                &form,
                picture(),
            ),
            (
                "icon",
                format!("/auth/v1/clients/{client}/favicon"),
                &form,
                picture(),
            ),
        ];
        for (what, path, content_type, body) in settings {
            let failed = |why| format!("apply the branding, {what} of the client {client}: {why}");
            let (status, _) = provider
                .send_as(Method::PUT, &path, Some(key), content_type, body)
                .await
                .ok_or_else(|| failed("no answer".to_string()))?;
            if status != StatusCode::OK {
                return Err(failed(format!("status {status}")));
            }
        }
    }
    Ok(())
}
