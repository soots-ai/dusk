//! The web client: one shell for every page address, and the files the shell loads.

use axum::{
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{any, get},
    Router,
};

/// Only the server's own origin, and the one allowance WebAssembly needs.
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; \
     object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

const HTML: &str = "text/html; charset=utf-8";

/// The shell for every address, except under `/api` and `/assets`.
pub fn router() -> Router {
    Router::new()
        .route(
            "/assets/client.js",
            get(|| async {
                file(
                    "text/javascript; charset=utf-8",
                    include_bytes!(concat!(env!("OUT_DIR"), "/web/client.js")),
                )
            }),
        )
        .route(
            "/assets/client_bg.wasm",
            get(|| async {
                file(
                    "application/wasm",
                    include_bytes!(concat!(env!("OUT_DIR"), "/web/client_bg.wasm")),
                )
            }),
        )
        .route(
            "/assets/theme.css",
            get(|| async {
                file(
                    "text/css; charset=utf-8",
                    include_bytes!("../../client/theme.css"),
                )
            }),
        )
        .route(
            "/assets/style.css",
            get(|| async {
                file(
                    "text/css; charset=utf-8",
                    include_bytes!("../../client/style.css"),
                )
            }),
        )
        .route(
            "/assets/favicon.svg",
            get(|| async { file("image/svg+xml", include_bytes!("../../client/favicon.svg")) }),
        )
        .route("/assets", any(not_found))
        .route("/assets/", any(not_found))
        .route("/assets/{*path}", any(not_found))
        .route("/api", any(not_found))
        .route("/api/", any(not_found))
        .route("/api/{*path}", any(not_found))
        .fallback(get(|| async {
            file(HTML, include_bytes!("../../client/index.html"))
        }))
}

fn file(content_type: &'static str, body: &'static [u8]) -> Response {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CONTENT_SECURITY_POLICY, CONTENT_SECURITY_POLICY),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            // A newer server has a newer client: ask again rather than use a stored copy.
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
        .into_response()
}

async fn not_found() -> (StatusCode, &'static str) {
    (StatusCode::NOT_FOUND, "Not found.\n")
}
