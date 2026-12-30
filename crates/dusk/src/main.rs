//! The Dusk server: the web client, and the identity provider under its own path.

mod proxy;
#[cfg(test)]
mod raw_colour;
mod web;

use anyhow::Context;
use axum::{routing::any, Router};
use clap::Parser;
use hyper::http::uri::Authority;
use tokio::net::TcpListener;

/// The Dusk server.
#[derive(Parser)]
#[command(name = "dusk", version)]
struct Args {
    /// Where to serve HTTP.
    #[arg(long, value_name = "address:port")]
    listen: String,
    /// Where the identity provider listens for HTTP.
    #[arg(long, value_name = "address:port", value_parser = address_and_port)]
    identity_provider: Authority,
}

fn address_and_port(value: &str) -> Result<Authority, String> {
    value
        .parse::<Authority>()
        .ok()
        .filter(|a| !a.host().is_empty() && a.port_u16().is_some() && !value.contains('@'))
        .ok_or_else(|| "expected <address:port>".to_string())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let identity_provider = proxy::IdentityProvider::new(args.identity_provider);
    let app = Router::new()
        .route("/auth/v1", any(proxy::forward))
        .route("/auth/v1/", any(proxy::forward))
        .route("/auth/v1/{*path}", any(proxy::forward))
        .with_state(identity_provider)
        .merge(web::router());
    let listener = TcpListener::bind(&args.listen)
        .await
        .with_context(|| format!("cannot listen on {}", args.listen))?;
    axum::serve(listener, app).await?;
    Ok(())
}
