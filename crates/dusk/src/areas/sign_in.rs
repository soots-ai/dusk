//! Sign in: the routes under `/api` for the session, and the identity provider under `/auth/v1`.

use axum::{routing::any, Router};

use super::{Area, Server};
use crate::{config, proxy, sign_in};

pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

fn routes(server: &Server) -> Router {
    let sign_in = sign_in::SignIn::new(
        server.database.clone(),
        server.identity_provider.clone(),
        config::public_url_from_environment().map(|url| format!("https://{}", url.authority())),
        config::data_dir_from_environment().map(|data| data.join("identity")),
    );
    let identity_provider = proxy::IdentityProvider::new(server.identity_provider.clone());
    Router::new()
        .route("/auth/v1", any(proxy::forward))
        .route("/auth/v1/", any(proxy::forward))
        .route("/auth/v1/{*path}", any(proxy::forward))
        .with_state(identity_provider)
        .merge(sign_in::router(sign_in))
}
