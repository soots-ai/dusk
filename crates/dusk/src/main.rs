//! The Dusk server: the web client, and the identity provider under its own path.
//! Without arguments it is the entry point of the image.

mod config;
#[cfg(test)]
mod language_files;
mod logging;
mod proxy;
#[cfg(test)]
mod raw_colour;
#[cfg(test)]
mod second_component;
#[cfg(test)]
mod settings_docs;
#[cfg(test)]
mod visible_text;
mod web;

use std::{
    fs,
    os::unix::{fs::DirBuilderExt, process::CommandExt},
    path::{self, PathBuf},
    process,
};

use anyhow::Context;
use axum::{middleware, routing::any, Router};
use clap::Parser;
use config::Settings;
use hyper::http::uri::Authority;
use tokio::net::TcpListener;

/// Runs PostgreSQL, the identity provider and the server, and stops them together.
const START_SCRIPT: &str = include_str!("../../../image/start.sh");
/// The identity provider's configuration, without the public address.
const IDENTITY_PROVIDER_CONFIG: &str = include_str!("../../../image/rauthy.toml");
/// All that the start script, PostgreSQL, Rauthy and the server get from the environment. Rauthy
/// would take its own variables over rauthy.toml, and none of them needs a password.
const PASSED_ON: [&str; 3] = ["PATH", "HOME", "LANG"];

/// The Dusk server. Without arguments it takes its settings from environment variables and also
/// runs PostgreSQL and the identity provider.
#[derive(Parser)]
#[command(name = "dusk", version)]
struct Args {
    /// Where to serve HTTP.
    #[arg(long, value_name = "address:port", requires = "identity_provider")]
    listen: Option<String>,
    /// Where the identity provider listens for HTTP.
    #[arg(long, value_name = "address:port", value_parser = address_and_port, requires = "listen")]
    identity_provider: Option<Authority>,
}

fn address_and_port(value: &str) -> Result<Authority, String> {
    value
        .parse::<Authority>()
        .ok()
        .filter(|a| !a.host().is_empty() && a.port_u16().is_some() && !value.contains('@'))
        .ok_or_else(|| "expected <address:port>".to_string())
}

#[tokio::main]
async fn main() {
    let args = Args::parse();
    // Each of the two arguments requires the other.
    let (Some(listen), Some(identity_provider)) = (args.listen, args.identity_provider) else {
        // It returns only when the start did not happen.
        refuse(&start());
    };
    match config::log_level_from_environment() {
        Ok(level) => logging::init(level),
        Err(message) => refuse(&message),
    }
    let default_language = match config::default_language_from_environment() {
        Ok(language) => language,
        Err(message) => refuse(&message),
    };
    if let Err(error) = serve(&listen, identity_provider, default_language).await {
        tracing::error!("{error:#}");
        process::exit(1);
    }
}

/// Says why the server does not start, and ends.
fn refuse(message: &str) -> ! {
    println!("dusk: {message}");
    process::exit(1);
}

async fn serve(
    listen: &str,
    identity_provider: Authority,
    default_language: Option<&str>,
) -> anyhow::Result<()> {
    let identity_provider = proxy::IdentityProvider::new(identity_provider);
    let app = Router::new()
        .route("/auth/v1", any(proxy::forward))
        .route("/auth/v1/", any(proxy::forward))
        .route("/auth/v1/{*path}", any(proxy::forward))
        .with_state(identity_provider)
        .merge(web::router(default_language))
        .layer(middleware::from_fn(logging::requests));
    let listener = TcpListener::bind(listen)
        .await
        .with_context(|| format!("cannot listen on {listen}"))?;
    tracing::info!("listening on {listen}");
    axum::serve(listener, app).await?;
    Ok(())
}

/// Checks every setting before anything is created or started, then becomes the start script.
/// Returns why that did not happen.
fn start() -> String {
    let settings = match Settings::from_environment() {
        Ok(settings) => settings,
        Err(message) => return message,
    };
    let data = match prepare(&settings) {
        Ok(data) => data,
        Err(error) => return format!("DUSK_DATA_DIR cannot be used: {error}"),
    };
    let server = match std::env::current_exe() {
        Ok(server) => server,
        Err(error) => return format!("cannot find the server program: {error}"),
    };
    let error = process::Command::new("bash")
        .args(["-c", START_SCRIPT, "dusk-start"])
        .arg(data)
        .arg(settings.port.to_string())
        .arg(server)
        .arg(settings.log_level.to_string())
        .arg(settings.default_language)
        .env_clear()
        .envs(
            std::env::vars_os()
                .filter(|(name, _)| name.to_str().is_some_and(|name| PASSED_ON.contains(&name))),
        )
        .exec();
    format!("cannot run bash: {error}")
}

/// Creates the data folder and writes the identity provider's configuration into it.
/// Returns the folder's full path.
fn prepare(settings: &Settings) -> std::io::Result<PathBuf> {
    let data = path::absolute(&settings.data_dir)?;
    let identity = data.join("identity");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&identity)?;
    let public = &settings.public_url;
    let config = IDENTITY_PROVIDER_CONFIG
        .replace("@PUBLIC_AUTHORITY@", &public.authority())
        .replace("@PUBLIC_HOST@", &public.host)
        .replace("@PUBLIC_PORT@", &public.port.to_string());
    fs::write(identity.join("rauthy.toml"), config)?;
    Ok(data)
}
