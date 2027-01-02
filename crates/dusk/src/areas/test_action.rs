//! The test action, an endpoint that asks for a recent sign in. There only with the Cargo feature
//! `test-action`: see docs/sign-in.md.

use super::Area;

/// Without the feature the address is like any other unknown one.
#[cfg(not(feature = "test-action"))]
pub const AREA: Area = Area::EMPTY;

#[cfg(feature = "test-action")]
pub const AREA: Area = Area {
    routes,
    ..Area::EMPTY
};

#[cfg(feature = "test-action")]
fn routes(server: &super::Server) -> axum::Router {
    let window = crate::recent_sign_in::Window::configured(std::sync::Arc::clone(&server.sign_in));
    axum::Router::new()
        .route("/api/test-action", axum::routing::post(act))
        .with_state(window)
}

/// `POST /api/test-action`: does nothing, for a person who signed in recently only.
#[cfg(feature = "test-action")]
async fn act(_: crate::recent_sign_in::RecentlySignedIn) -> axum::http::StatusCode {
    axum::http::StatusCode::OK
}
