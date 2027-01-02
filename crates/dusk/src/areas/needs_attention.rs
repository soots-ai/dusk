//! What the Overview says about who runs the organization and about its invitations:
//! `GET /api/needs-attention`, for a person with `invite_person`. It is counted at every request,
//! and it holds only what the person who asks can act on. See docs/invitations.md.

use std::sync::Arc;

use axum::{extract::State, http::StatusCode, response::Response, routing::get, Json, Router};
use axum_extra::extract::cookie::CookieJar;
use serde::Serialize;
use sqlx::Connection;
use tokio::time::timeout;

use super::{Area, Server};
use crate::{
    authorization::roles,
    refusal::Guard,
    sign_in::{self, Unavailable},
};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

/// What it takes to ask at all, and to act on an expired invitation.
const INVITE: &str = "invite_person";
/// What it takes to act on there being one administrator.
const INVITE_ADMINISTRATOR: &str = "invite_administrator";

fn routes(server: &Server) -> Router {
    Router::new()
        .route("/api/needs-attention", get(show))
        .with_state(Guard::shipped(Arc::clone(&server.sign_in)))
}

#[derive(Serialize)]
struct Found {
    /// `None` when there is a second administrator, and for a person who cannot invite one.
    second_administrator: Option<Second>,
    /// How many invitations Settings, Invitations lists as expired.
    expired_invitations: i64,
}

/// What there is to say about a second administrator.
#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Second {
    Missing,
    /// One is invited and has not joined.
    Invited,
}

#[derive(sqlx::FromRow)]
struct Counted {
    /// Those with access: an active person in that role.
    administrators: i64,
    /// Whether an invitation of an administrator is open.
    invited: bool,
    expired: i64,
}

/// `GET /api/needs-attention`.
async fn show(State(guard): State<Guard>, jar: CookieJar) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    guard.require(person.id, INVITE).await?;
    let held = guard.capabilities(person.id).await?;
    let counted = timeout(sign_in::LIMIT, count(&guard))
        .await
        .unwrap_or(Err(Unavailable("it took too long")))
        .map_err(|why| {
            tracing::warn!("what needs attention could not be counted: {why}");
            sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
        })?;
    let alone = held.contains(&INVITE_ADMINISTRATOR) && counted.administrators < 2;
    let second_administrator = alone.then_some(match counted.invited {
        true => Second::Invited,
        false => Second::Missing,
    });
    Ok(sign_in::private(Json(Found {
        second_administrator,
        expired_invitations: counted.expired,
    })))
}

async fn count(guard: &Guard) -> Result<Counted, Unavailable> {
    let (_turn, mut connection) = guard.sign_in.connect().await?;
    // An administrator is who may manage people.
    let counted = sqlx::query_as(
        "SELECT \
             (SELECT count(*) FROM person p \
              JOIN role_assignment r ON r.person_id = p.id AND r.ended_at IS NULL \
              WHERE p.status = 'active' AND r.role = ANY($1)) AS administrators, \
             EXISTS (SELECT FROM invitation \
              WHERE NOT becomes_first_administrator AND status = 'pending' \
                  AND role = ANY($1) AND expires_at > clock_timestamp()) AS invited, \
             (SELECT count(*) FROM invitation \
              WHERE NOT becomes_first_administrator AND role IS NOT NULL \
                  AND status IN ('pending', 'expired') \
                  AND expires_at <= clock_timestamp()) AS expired",
    )
    .bind(roles::holders("manage_people"))
    .fetch_one(&mut connection)
    .await?;
    let _ = connection.close().await;
    Ok(counted)
}
