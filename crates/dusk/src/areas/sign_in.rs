//! Sign in: the routes under `/api` for the session, and the identity provider under `/auth/v1`.

use std::sync::Arc;

use axum::{routing::any, Router};

use super::{Area, Server};
use crate::{config, invitation_link::Links, proxy, sign_in};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

fn routes(server: &Server) -> Router {
    // The start has refused values that are not allowed.
    let language = config::default_language_from_environment()
        .unwrap_or_else(|message| crate::refuse(&message));
    let links = Links::new(Arc::clone(&server.sign_in), language);
    let identity_provider = proxy::IdentityProvider::new(server.identity_provider.clone(), links);
    Router::new()
        .route("/auth/v1", any(proxy::forward))
        .route("/auth/v1/", any(proxy::forward))
        .route("/auth/v1/{*path}", any(proxy::forward))
        .with_state(identity_provider)
        .merge(sign_in::router(Arc::clone(&server.sign_in)))
}
