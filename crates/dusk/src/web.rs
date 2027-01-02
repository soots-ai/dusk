//! The web client: one shell for every page address, and the files the shell loads.

use std::{
    collections::BTreeMap,
    sync::{PoisonError, RwLock},
    time::Duration,
};

use axum::{
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{any, get},
    Router,
};
use tokio::time::sleep;

/// Only the server's own origin, and the one allowance WebAssembly needs.
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; \
     object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

const HTML: &str = "text/html; charset=utf-8";

/// The shell, with `{{key}}` where a text of the language files belongs.
const SHELL: &str = include_str!("../../client/index.html");
const ENGLISH: &str = include_str!("../../client/locales/en.json");
const DUTCH: &str = include_str!("../../client/locales/nl.json");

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

/// The default that an administrator chose, once the database has said: `Some(None)` when nobody
/// has. `None`: it has not said yet.
static CHOSEN: RwLock<Option<Option<&'static str>>> = RwLock::new(None);

/// The language with this code, when there is a file for it.
pub fn language(code: &str) -> Option<&'static str> {
    ["en", "nl"].into_iter().find(|language| *language == code)
}

/// From now on the pages are in what an administrator chose. `None`: in the configured default.
pub fn choose(language: Option<&'static str>) {
    *CHOSEN.write().unwrap_or_else(PoisonError::into_inner) = Some(language);
}

/// [`CHOSEN`] as it is now.
fn chosen() -> Option<Option<&'static str>> {
    *CHOSEN.read().unwrap_or_else(PoisonError::into_inner)
}

/// The language of the pages now: what an administrator chose, else `configured`, else English.
pub fn language_now(configured: Option<&'static str>) -> &'static str {
    chosen().flatten().or(configured).unwrap_or("en")
}

/// A page of the server's own, which needs no web client: a title, a text and where to go on,
/// as the label and the address of a link. It looks like the sign in page.
pub fn notice_page(
    status: StatusCode,
    language: &str,
    title: &str,
    text: &str,
    link: Option<(&str, &str)>,
) -> Response {
    let link = link.map_or_else(String::new, |(address, label)| {
        format!(
            r#"<a class="button" href="{}">{}</a>"#,
            escape(address),
            escape(label)
        )
    });
    let (title, text) = (escape(title), escape(text));
    let page = format!(
        r#"<!doctype html>
<html lang="{}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title}</title>
<link rel="icon" href="/assets/favicon.svg" type="image/svg+xml">
<link rel="stylesheet" href="/assets/fonts/fonts.css">
<link rel="stylesheet" href="/assets/theme.css">
<link rel="stylesheet" href="/assets/style.css">
</head>
<body>
<main class="auth">
<div class="auth-column">
<div class="auth-logo" aria-hidden="true"></div>
<div class="auth-card">
<h1 class="auth-title">{title}</h1>
<p class="auth-text">{text}</p>
{link}
</div>
</div>
</main>
</body>
</html>
"#,
        escape(language)
    );
    (
        status,
        [
            (header::CONTENT_TYPE, HTML),
            (header::CONTENT_SECURITY_POLICY, CONTENT_SECURITY_POLICY),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
            // It says how an invitation is now.
            (header::CACHE_CONTROL, "no-store"),
        ],
        page,
    )
        .into_response()
}

/// Returns once the database has said what was chosen: from then on the pages are in it.
pub async fn choice_read() {
    while chosen().is_none() {
        sleep(Duration::from_millis(20)).await;
    }
}

/// The shell for every address, except under `/api` and `/assets`. `default_language` is the
/// configured default, `en` or `nl`, which counts until an administrator has chosen.
pub fn router(default_language: Option<&str>) -> Router {
    // Built once, and kept as long as the server runs.
    let configured: &'static str = shell(default_language).leak();
    let english: &'static str = shell(Some("en")).leak();
    let dutch: &'static str = shell(Some("nl")).leak();
    let page = move || async move {
        let shell = match chosen().flatten() {
            Some("nl") => dutch,
            Some(_) => english,
            None => configured,
        };
        file(HTML, shell.as_bytes())
    };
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
        .fallback(get(page))
}

/// The shell in the default language, which the client reads from it. Its texts show until the
/// client has started, and when it cannot start.
fn shell(default_language: Option<&str>) -> String {
    let language = default_language.unwrap_or("en");
    let parse = |file| serde_json::from_str::<BTreeMap<String, String>>(file).unwrap_or_default();
    let english = parse(ENGLISH);
    let dutch = (language == "nl").then(|| parse(DUTCH));

    let mut parts = SHELL.split("{{");
    let mut page = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (key, rest) = part.split_once("}}").unwrap_or((part, ""));
        let own = dutch.as_ref().and_then(|texts| texts.get(key));
        if dutch.is_some() && own.is_none() {
            tracing::error!("no Dutch text for {key}, the English one is shown");
        }
        let text = own.or_else(|| english.get(key)).map_or(key, String::as_str);
        page.push_str(&escape(text));
        page.push_str(rest);
    }
    page.replace("@LANGUAGE@", language)
        .replace("@DEFAULT_LANGUAGE@", default_language.unwrap_or_default())
}

/// Text as it stands between the tags or in an attribute of HTML.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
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
