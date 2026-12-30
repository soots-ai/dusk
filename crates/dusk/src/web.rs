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

macro_rules! font_files {
    ($($name:literal),+ $(,)?) => {
        [$(($name, include_bytes!(concat!("../../client/assets/fonts/", $name)).as_slice())),+]
    };
}

/// Every font file that `fonts.css` names.
const FONTS: [(&str, &[u8]); 13] = font_files![
    "geist-mono-400-latin-ext.woff2",
    "geist-mono-400-latin.woff2",
    "geist-mono-500-latin-ext.woff2",
    "geist-mono-500-latin.woff2",
    "inter-400-latin-ext.woff2",
    "inter-400-latin.woff2",
    "inter-500-latin-ext.woff2",
    "inter-500-latin.woff2",
    "inter-600-latin-ext.woff2",
    "inter-600-latin.woff2",
    "inter-700-latin-ext.woff2",
    "inter-700-latin.woff2",
    "rationale-400-latin.woff2",
];

/// The shell for every address, except under `/api` and `/assets`.
pub fn router() -> Router {
    let with_fonts = FONTS
        .into_iter()
        .fold(Router::new(), |router, (name, body)| {
            router.route(
                &format!("/assets/fonts/{name}"),
                get(move || async move { file("font/woff2", body) }),
            )
        });
    with_fonts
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
            "/assets/fonts/fonts.css",
            get(|| async {
                file(
                    "text/css; charset=utf-8",
                    include_bytes!("../../client/assets/fonts/fonts.css"),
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
