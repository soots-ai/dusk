//! The Dusk server: the web client and what the areas add to it.
//! Without arguments it is the entry point of the image.

mod areas;
// Parts of it only tests and the test routes use so far.
#[allow(dead_code)]
mod authorization;
mod branding;
mod catalog;
mod checkpoint;
mod config;
mod external_database;
mod identity_setup;
mod invitation_domains;
mod invitation_link;
mod invite;
#[cfg(test)]
mod language_files;
mod logging;
mod mail_drop;
mod mail_relay;
mod migrations;
mod pack;
mod passkeys;
mod proxy;
#[cfg(test)]
mod raw_colour;
mod ready;
mod recent_sign_in;
mod recover;
mod refusal;
// Parts of it only tests use so far.
#[allow(dead_code)]
mod registry;
#[cfg(test)]
mod second_component;
mod security_events;
mod security_settings;
mod session;
mod settings;
#[cfg(test)]
mod settings_docs;
mod sign_in;
mod sign_out;
#[cfg(test)]
mod theme_doc;
#[cfg(test)]
mod visible_text;
mod web;

use std::{
    fs, io,
    os::unix::{fs::DirBuilderExt, process::CommandExt},
    path::{self, Path, PathBuf},
    process,
    sync::Arc,
};

use anyhow::Context;
use areas::{Deployment, Server};
use axum::{middleware, Router};
use clap::{CommandFactory, FromArgMatches, Parser};
use config::Settings;
use hyper::http::uri::Authority;
use ready::Database;
use sign_in::SignIn;
use tokio::net::TcpListener;

/// Runs PostgreSQL, the identity provider and the server, and stops them together.
const START_SCRIPT: &str = include_str!("../../../image/start.sh");
/// The identity provider's configuration, without the public address.
const IDENTITY_PROVIDER_CONFIG: &str = include_str!("../../../image/rauthy.toml");
/// All that the start script, PostgreSQL, Rauthy and the server get from the environment. Rauthy
/// would take its own variables over rauthy.toml, and none of them needs a password.
const PASSED_ON: [&str; 3] = ["PATH", "HOME", "LANG"];
/// The mail server, which the start script hands to the server alone.
const MAIL_SETTINGS: [&str; 6] = [
    "DUSK_SMTP_HOST",
    "DUSK_SMTP_PORT",
    "DUSK_SMTP_USER",
    "DUSK_SMTP_PASSWORD",
    "DUSK_SMTP_FROM",
    "DUSK_SMTP_MODE",
];
/// Where image/start.sh tells the server that the identity provider listens.
const BUNDLED_IDENTITY_PROVIDER: &str = "127.0.0.1:8081";

/// The Dusk server. Without arguments it takes its settings from environment variables and also
/// runs PostgreSQL and the identity provider.
#[derive(Parser)]
#[command(name = "dusk", version)]
struct Args {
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

fn address_and_port(value: &str) -> Result<Authority, String> {
    value
        .parse::<Authority>()
        .ok()
        .filter(|a| !a.host().is_empty() && a.port_u16().is_some() && !value.contains('@'))
        .ok_or_else(|| "expected <address:port>".to_string())
}

#[tokio::main]
async fn main() {
    let areas = areas::ALL.iter().filter_map(|area| area.commands.as_ref());
    let mut line = areas
        .clone()
        .fold(Args::command(), |line, commands| (commands.add)(line));
    let matches = line.get_matches_mut();
    let args =
        Args::from_arg_matches(&matches).unwrap_or_else(|error| error.format(&mut line).exit());
    // The external database of the settings, when the arguments name no other. Wrong settings
    // do not end here: not every command needs the database.
    let external = match args.database {
        None => config::external_database_from_environment(),
        Some(_) => Ok(None),
    };
    let database = match args.database.as_deref() {
        None => external.as_ref().map_err(String::clone).map(|external| {
            external.as_ref().map_or_else(
                || Database::bundled(config::data_dir_from_environment()),
                external_database::database,
            )
        }),
        // The message does not repeat the value: it can hold a password.
        Some(url) => Ok(Database::from_url(url).unwrap_or_else(|| {
            refuse("--database must be an address such as postgres://user:password@host:5432/name")
        })),
    };
    // Each of the two arguments requires the other.
    let served = args.listen.zip(args.identity_provider);
    if let Some(name) = matches.subcommand_name() {
        if let Some(commands) = areas.into_iter().find(|commands| (commands.has)(name)) {
            let deployment = Deployment { served, database };
            process::exit((commands.run)(&matches, deployment).await);
        }
    }
    let Some((listen, identity_provider)) = served else {
        // It returns only when the start did not happen.
        refuse(&start().await);
    };
    let database = database.unwrap_or_else(|message| refuse(&message));
    match config::log_level_from_environment() {
        Ok(level) => logging::init(level),
        Err(message) => refuse(&message),
    }
    let default_language = match config::default_language_from_environment() {
        Ok(language) => language,
        Err(message) => refuse(&message),
    };
    // A value that is not allowed stops the start, also when no endpoint asks for it.
    if let Err(message) = config::recent_sign_in_from_environment() {
        refuse(&message);
    }
    let public_host = config::public_url_from_environment().map(|url| url.host);
    let smtp = match config::smtp_from_environment(public_host.as_deref().unwrap_or("localhost")) {
        Ok(smtp) => smtp,
        Err(message) => refuse(&message),
    };
    // In the image the start has looked already, before it started anything.
    if args.bundled_identity.is_none() {
        if let Ok(Some(settings)) = &external {
            if let Err(message) = external_database::reach(settings).await {
                refuse(&message);
            }
        }
    }
    let served = serve(
        listen.as_str(),
        identity_provider,
        database,
        default_language,
        args.bundled_identity.map(|folder| (folder, smtp)),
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

async fn serve(
    listen: &str,
    identity_provider: Authority,
    database: Database,
    default_language: Option<&str>,
    bundled_identity: Option<(PathBuf, Option<config::Smtp>)>,
) -> anyhow::Result<()> {
    let identity_folder = bundled_identity.map(|(folder, smtp)| {
        // Before the web server: the identity provider waits for the mail drop.
        tokio::spawn(mail_drop::run(folder.clone(), smtp));
        folder
    });
    let provider = identity_provider.clone();
    let sign_in = SignIn::new(
        database.clone(),
        identity_provider.clone(),
        config::public_url_from_environment().map(|url| format!("https://{}", url.authority())),
        config::data_dir_from_environment().map(|data| data.join("identity")),
    );
    let server = Server {
        database: database.clone(),
        identity_provider,
        sign_in: Arc::new(sign_in),
    };
    let app = areas::ALL
        .iter()
        .fold(Router::new(), |app, area| app.merge((area.routes)(&server)))
        .merge(web::router(default_language))
        .layer(middleware::from_fn(logging::requests));
    let listener = TcpListener::bind(listen)
        .await
        .with_context(|| format!("cannot listen on {listen}"))?;
    tracing::info!("listening on {listen}");
    // The pages are served while the database is not there yet.
    tokio::spawn(upgrade(database, identity_folder, provider));
    axum::serve(listener, app).await?;
    Ok(())
}

/// Brings the database up to date, and ends the server when it cannot be. Only then is the
/// identity provider set up: a start that is refused changes nothing there either.
async fn upgrade(database: Database, identity_folder: Option<PathBuf>, provider: Authority) {
    if let Some(message) = migrations::run(database).await {
        tracing::error!("{message}");
        process::exit(1);
    }
    if let Some(folder) = identity_folder {
        identity_setup::run(folder, provider).await;
    }
}

/// Checks every setting, and that an external database can be used, before anything is created
/// or started, then becomes the start script. Returns why that did not happen.
async fn start() -> String {
    let settings = match Settings::from_environment() {
        Ok(settings) => settings,
        Err(message) => return message,
    };
    let mut database = "bundled";
    if let Some(external) = &settings.external_database {
        // Becoming the start script undoes what listens for the signals here.
        tokio::select! {
            reached = external_database::reach(external) => {
                if let Err(message) = reached {
                    return message;
                }
            }
            () = external_database::stopped() => process::exit(0),
        }
        database = "external";
    }
    let data = match prepare(&settings) {
        Ok(data) => data,
        Err(error) => return unusable(&settings.data_dir, &error),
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
        .arg(settings.recent_sign_in_minutes.to_string())
        .arg(database)
        .env_clear()
        .envs(std::env::vars_os().filter(|(name, _)| {
            name.to_str().is_some_and(|name| {
                PASSED_ON.contains(&name)
                    || MAIL_SETTINGS.contains(&name)
                    || config::DATABASE_SETTINGS.contains(&name)
            })
        }))
        .exec();
    format!("cannot run bash: {error}")
}

/// Why a start with a data folder that cannot be used stops, and what to do about it.
fn unusable(data_dir: &Path, error: &io::Error) -> String {
    // The full path, also when it was given as a relative one.
    let folder = std::env::current_dir().unwrap_or_default().join(data_dir);
    let (state, remedy) = if error.kind() == io::ErrorKind::PermissionDenied {
        (
            "cannot be written to",
            "Give the user that Dusk runs as the right to write to it and to the folders in it",
        )
    } else {
        ("cannot be used", "Remove that cause")
    };
    format!(
        "the data folder {} (DUSK_DATA_DIR) {state}: {error}. {remedy}, then start Dusk again",
        folder.display()
    )
}

/// Fails when no file can be made in `folder`.
fn writable(folder: &Path) -> io::Result<()> {
    let file = folder.join(".write-check");
    fs::write(&file, "")?;
    fs::remove_file(file)
}

/// Creates the data folder and writes the identity provider's configuration into it.
/// Returns the folder's full path.
fn prepare(settings: &Settings) -> io::Result<PathBuf> {
    let data = path::absolute(&settings.data_dir)?;
    let identity = data.join("identity");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&identity)?;
    // Folders that were there already may not take a file.
    writable(&data)?;
    writable(&identity)?;
    let public = &settings.public_url;
    // Without a mail server nothing leaves the mail drop, whoever the sender is.
    let sender = config::smtp_from_environment(&public.host)
        .ok()
        .flatten()
        .map(|smtp| {
            let from = smtp.from.replace('\\', "\\\\").replace('"', "\\\"");
            format!("smtp_from = \"{from}\"")
        });
    let config = IDENTITY_PROVIDER_CONFIG
        .replace("# @SMTP_FROM@", sender.as_deref().unwrap_or_default())
        .replace("@PUBLIC_AUTHORITY@", &public.authority())
        .replace("@PUBLIC_HOST@", &public.host)
        .replace("@PUBLIC_PORT@", &public.port.to_string());
    fs::write(identity.join("rauthy.toml"), config)?;
    Ok(data)
}
