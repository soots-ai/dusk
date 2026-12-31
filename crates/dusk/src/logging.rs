//! The server's log: lines on standard output that start with `dusk`. See docs/configuration.md.

use std::{borrow::Cow, fmt, time::Instant};

use axum::{extract::Request, middleware::Next, response::Response};
use tracing::{level_filters::LevelFilter, Event, Subscriber};
use tracing_subscriber::{
    filter::Targets,
    fmt::{
        format::Writer,
        time::{FormatTime, SystemTime},
        FmtContext, FormatEvent, FormatFields,
    },
    layer::SubscriberExt,
    registry::LookupSpan,
    util::SubscriberInitExt,
};

/// Starts the log at `level`.
pub fn init(level: LevelFilter) {
    // The detailed lines of libraries can show what a request carries, so they stop at warnings.
    let filter = Targets::new()
        .with_default(level.min(LevelFilter::WARN))
        .with_target("dusk", level)
        // Its lines can quote a statement and its values.
        .with_target("sqlx", LevelFilter::OFF);
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer().event_format(Lines))
        .with(filter)
        .init();
}

/// One line for each request: method, path, status and duration, and nothing else of it.
pub async fn requests(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = without_token(request.uri().path()).into_owned();
    let start = Instant::now();
    let response = next.run(request).await;
    let status = response.status().as_u16();
    let milliseconds = start.elapsed().as_secs_f64() * 1000.0;
    tracing::info!("{method} {path} {status} {milliseconds:.1}ms");
    response
}

/// The path, without the token that some links of the identity provider carry in it.
fn without_token(path: &str) -> Cow<'_, str> {
    let parts: Vec<&str> = path.split('/').collect();
    let before_token = match parts.as_slice() {
        ["", "auth", "v1", "users", _, "reset" | "email_confirm" | "revoke", _, ..] => 6,
        ["", "auth", "v1", "sessions", "id", _, ..] => 5,
        _ => return path.into(),
    };
    format!("{}/***", parts[..before_token].join("/")).into()
}

/// Writes an event as `dusk: <time> <level> <message>`.
struct Lines;

impl<S, N> FormatEvent<S, N> for Lines
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        context: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let mut time = String::new();
        SystemTime.format_time(&mut Writer::new(&mut time))?;
        let mut text = String::new();
        context
            .field_format()
            .format_fields(Writer::new(&mut text), event)?;
        let level = event.metadata().level();
        // Every line of a message over several lines names the server.
        for line in text.lines() {
            writeln!(writer, "dusk: {time} {level} {line}")?;
        }
        Ok(())
    }
}
