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
    use crate::{config, recent_sign_in::Window};

    // The start has refused a value that is not allowed.
    let minutes =
        config::recent_sign_in_from_environment().unwrap_or_else(|message| crate::refuse(&message));
    let window = Window {
        sign_in: std::sync::Arc::clone(&server.sign_in),
        length: std::time::Duration::from_secs(u64::from(minutes) * 60),
    };
    axum::Router::new()
        .route("/api/test-action", axum::routing::post(act))
        .with_state(window)
}

/// `POST /api/test-action`: does nothing, for a person who signed in recently only.
#[cfg(feature = "test-action")]
async fn act(_: crate::recent_sign_in::RecentlySignedIn) -> axum::http::StatusCode {
    axum::http::StatusCode::OK
}
