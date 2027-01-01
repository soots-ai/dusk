//! The server's side of the settings sections that take a capability. The web client does not
//! show such a section to a person without it, and the server refuses it here.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Response,
    routing::get,
    Router,
};
use axum_extra::extract::cookie::CookieJar;

use crate::{
    refusal::{self, Guard},
    sign_in,
};

/// `GET /api/settings/{section}`: 200 for a person who may open the section, 403 for one who may
/// not.
pub fn router(guard: Guard) -> Router {
    Router::new()
        .route("/api/settings/{section}", get(open))
        .with_state(guard)
}

/// What opening `section` takes. `None`: no section of that name takes anything.
fn capability(section: &str) -> Option<&'static str> {
    match section {
        "organization" | "people" | "invites" => Some("invite_person"),
        "procedures" => Some("manage_packs"),
        "security" | "events" => Some("read_security_events"),
        _ => None,
    }
}

async fn open(
    State(guard): State<Guard>,
    Path(section): Path<String>,
    jar: CookieJar,
) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let capability = capability(&section).ok_or_else(refusal::not_found)?;
    guard.require(person.id, capability).await?;
    Ok(sign_in::private(StatusCode::OK))
}
