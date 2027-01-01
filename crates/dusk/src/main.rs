//! The Dusk server: the web client, and the identity provider under its own path.
//! Without arguments it is the entry point of the image.

// Nothing the server serves asks for a decision yet.
#[allow(dead_code)]
mod authorization;
mod config;
mod identity_setup;
mod invite;
#[cfg(test)]
mod language_files;
mod logging;
mod mail_drop;
mod migrations;
mod proxy;
#[cfg(test)]
mod raw_colour;
mod ready;
// Nothing the server serves links or lists a record yet.
#[allow(dead_code)]
mod registry;
#[cfg(test)]
mod second_component;
mod session;
#[cfg(test)]
mod settings_docs;
mod sign_in;
#[cfg(test)]
mod theme_doc;
#[cfg(test)]
mod visible_text;
mod web;

use std::{
    fs,
    io::Write,
    os::unix::{fs::DirBuilderExt, process::CommandExt},
    path::{self, PathBuf},
    process,
    sync::Arc,
};

use anyhow::Context;
use axum::{
    middleware,
    routing::{any, get},
    Router,
};
use clap::{Parser, Subcommand};
use config::Settings;
use hyper::http::uri::Authority;
use ready::{Check, Database};
use tokio::net::TcpListener;

/// Runs PostgreSQL, the identity provider and the server, and stops them together.
const START_SCRIPT: &str = include_str!("../../../image/start.sh");
/// The identity provider's configuration, without the public address.
const IDENTITY_PROVIDER_CONFIG: &str = include_str!("../../../image/rauthy.toml");
/// All that the start script, PostgreSQL, Rauthy and the server get from the environment. Rauthy
/// would take its own variables over rauthy.toml, and none of them needs a password.
const PASSED_ON: [&str; 3] = ["PATH", "HOME", "LANG"];
/// Where image/start.sh tells the server that the identity provider listens.
const BUNDLED_IDENTITY_PROVIDER: &str = "127.0.0.1:8081";

/// The Dusk server. Without arguments it takes its settings from environment variables and also
/// runs PostgreSQL and the identity provider.
#[derive(Parser)]
#[command(name = "dusk", version)]
struct Args {
    #[command(subcommand)]
    command: Option<Command>,
    /// Where to serve HTTP.
    #[arg(long, global = true, value_name = "address:port")]
    #[arg(value_parser = address_and_port, requires = "identity_provider")]
    listen: Option<Authority>,
    /// Where the identity provider listens for HTTP.
    #[arg(long, global = true, value_name = "address:port")]
    #[arg(value_parser = address_and_port, requires = "listen")]
    identity_provider: Option<Authority>,
    /// The database, as postgres://user:password@host:port/name. Left out, it is the PostgreSQL
    /// of the image.
    #[arg(long, global = true, value_name = "url", requires = "listen")]
    database: Option<String>,
    /// The folder of the image's identity provider, given by image/start.sh: set it up at its
    /// first start and take its mail.
    #[arg(long, hide = true, value_name = "folder", requires = "listen")]
    bundled_identity: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Say whether the server, the database and the identity provider answer. Exits 0 only when
    /// all do. Give it the settings of the server.
    Ready,
    /// Invite the first administrator: print a one time link to set up the account, and wait for
    /// the person. Exits 0 once the person has a passkey. No mail is sent. Run it on the host of
    /// a running deployment.
    Invite {
        /// The email address of the person.
        email: String,
    },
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
    let database = match args.database.as_deref() {
        None => Database::bundled(config::data_dir_from_environment()),
        // The message does not repeat the value: it can hold a password.
        Some(url) => Database::from_url(url).unwrap_or_else(|| {
            refuse("--database must be an address such as postgres://user:password@host:5432/name")
        }),
    };
    // Each of the two arguments requires the other.
    let served = args.listen.zip(args.identity_provider);
    match args.command {
        Some(Command::Ready) => ready(served, database).await,
        Some(Command::Invite { email }) => {
            let identity_provider = served.map_or_else(
                || Authority::from_static(BUNDLED_IDENTITY_PROVIDER),
                |(_, identity_provider)| identity_provider,
            );
            match invite::run(&email, database, identity_provider).await {
                Ok(finished) => {
                    // The exit code still tells when nothing reads the line.
                    let _ = std::io::stdout().write_all(format!("{finished}\n").as_bytes());
                    process::exit(0);
                }
                Err(message) => {
                    eprintln!("dusk: {message}");
                    process::exit(1);
                }
            }
        }
        None => {}
    }
    let Some((listen, identity_provider)) = served else {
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
    let served = serve(
        listen.as_str(),
        identity_provider,
        database,
        default_language,
        args.bundled_identity,
    );
    if let Err(error) = served.await {
        tracing::error!("{error:#}");
        process::exit(1);
    }
}

/// Says why the server does not start, and ends.
fn refuse(message: &str) -> ! {
    println!("dusk: {message}");
    process::exit(1);
}

/// Prints whether all parts answer, and ends. `served` is where the server and the identity
/// provider listen, when the arguments say so; otherwise they are those of the image.
async fn ready(served: Option<(Authority, Authority)>, database: Database) -> ! {
    let (server, identity_provider) = served.unwrap_or_else(|| {
        let port = config::port_from_environment().unwrap_or_else(|message| refuse(&message));
        let server = address_and_port(&format!("127.0.0.1:{port}"));
        (
            server.unwrap_or_else(|message| refuse(&message)),
            Authority::from_static(BUNDLED_IDENTITY_PROVIDER),
        )
    });
    let data = config::data_dir_from_environment();
    let check = Check::new(database, identity_provider, data);
    let (line, all) = ready::command(&server, &check).await;
    // The exit code still tells when nothing reads the line.
    let _ = std::io::stdout().write_all(line.as_bytes());
    process::exit(if all { 0 } else { 1 });
}

async fn serve(
    listen: &str,
    identity_provider: Authority,
    database: Database,
    default_language: Option<&str>,
    bundled_identity: Option<PathBuf>,
) -> anyhow::Result<()> {
    let data = config::data_dir_from_environment();
    let check = Arc::new(Check::new(
        database.clone(),
        identity_provider.clone(),
        data,
    ));
    if let Some(folder) = bundled_identity {
        // Before the web server: the identity provider waits for the mail drop.
        tokio::spawn(mail_drop::run(folder.clone()));
        tokio::spawn(identity_setup::run(folder, identity_provider.clone()));
    }
    let sign_in = sign_in::SignIn::new(
        database.clone(),
        identity_provider.clone(),
        config::public_url_from_environment().map(|url| format!("https://{}", url.authority())),
        config::data_dir_from_environment().map(|data| data.join("identity")),
    );
    let identity_provider = proxy::IdentityProvider::new(identity_provider);
    let app = Router::new()
        .route("/auth/v1", any(proxy::forward))
        .route("/auth/v1/", any(proxy::forward))
        .route("/auth/v1/{*path}", any(proxy::forward))
        .with_state(identity_provider)
        .merge(
            Router::new()
                .route("/ready", get(ready::answer))
                .with_state(check),
        )
        .merge(sign_in::router(sign_in))
        .merge(web::router(default_language))
        .layer(middleware::from_fn(logging::requests));
    let listener = TcpListener::bind(listen)
        .await
        .with_context(|| format!("cannot listen on {listen}"))?;
    tracing::info!("listening on {listen}");
    // The pages are served while the database is not there yet.
    tokio::spawn(migrations::run(database));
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
        .arg(format!("https://{}", settings.public_url.authority()))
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
