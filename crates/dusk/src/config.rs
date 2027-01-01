//! The settings of the image, read from environment variables. See docs/configuration.md.

use std::{
    ffi::{OsStr, OsString},
    path::PathBuf,
    time::Duration,
};

use tracing::level_filters::LevelFilter;
use url::{Host, Url};

/// The ports of the identity provider and of its mail drop, as set in image/rauthy.toml.
const IDENTITY_PROVIDER_PORTS: [u16; 4] = [8025, 8081, 8100, 8200];

/// The settings that a start uses. The others are only checked so far.
pub struct Settings {
    pub public_url: PublicUrl,
    pub port: u16,
    pub data_dir: PathBuf,
    pub log_level: LevelFilter,
    pub default_language: &'static str,
    /// In minutes: how old a sign in may be to count as recent.
    pub recent_sign_in_minutes: u16,
}

/// The public web address: https, a host name, and no path.
pub struct PublicUrl {
    pub host: String,
    pub port: u16,
}

impl Settings {
    pub fn from_environment() -> Result<Self, String> {
        Self::read(environment)
    }

    /// Reads and checks every setting through `variable`. An empty value counts as not set.
    /// No message repeats a value, because a value can hold a password.
    pub fn read(variable: impl Fn(&str) -> Option<OsString>) -> Result<Self, String> {
        let raw = |name: &str| variable(name).filter(|value| !value.is_empty());
        let optional = |name: &str| {
            raw(name)
                .map(|value| value.into_string())
                .transpose()
                .map_err(|_| format!("{name} is not valid UTF-8 text"))
        };
        let missing = |name: &str| format!("{name} is required, but it is not set or empty");
        let required = |name: &str| optional(name)?.ok_or_else(|| missing(name));

        let public_url = PublicUrl::parse(&required("DUSK_PUBLIC_URL")?).ok_or(
            "DUSK_PUBLIC_URL must be an https address with a host name and no path, \
             such as https://dusk.example.org",
        )?;

        let port = port("DUSK_PORT", &required("DUSK_PORT")?)?;
        if IDENTITY_PROVIDER_PORTS.contains(&port) {
            return Err(
                "DUSK_PORT must not be 8025, 8081, 8100 or 8200: the identity provider uses them"
                    .into(),
            );
        }

        let data_dir = raw("DUSK_DATA_DIR").ok_or_else(|| missing("DUSK_DATA_DIR"))?;

        match required("DUSK_DATABASE")?.as_str() {
            "bundled" => {}
            "external" => {
                return Err(
                    "DUSK_DATABASE: an external database is not supported yet, use bundled".into(),
                )
            }
            _ => return Err("DUSK_DATABASE must be bundled or external".into()),
        }
        optional("DUSK_DATABASE_PASSWORD")?;

        optional("DUSK_SMTP_HOST")?;
        if let Some(value) = optional("DUSK_SMTP_PORT")? {
            self::port("DUSK_SMTP_PORT", &value)?;
        }
        optional("DUSK_SMTP_USER")?;
        optional("DUSK_SMTP_PASSWORD")?;
        optional("DUSK_SMTP_FROM")?;
        if let Some(mode) = optional("DUSK_SMTP_MODE")? {
            if !["starttls", "tls", "none"].contains(&mode.as_str()) {
                return Err("DUSK_SMTP_MODE must be starttls, tls or none".into());
            }
        }

        let default_language = language(&required("DUSK_DEFAULT_LANGUAGE")?)?;

        let log_level = log_level(variable("DUSK_LOG_LEVEL"))?;

        let recent_sign_in_minutes = recent_sign_in(variable("DUSK_RECENT_SIGN_IN_MINUTES"))?;

        Ok(Self {
            public_url,
            port,
            data_dir: data_dir.into(),
            log_level,
            default_language,
            recent_sign_in_minutes,
        })
    }
}

/// The public web address, for sign in. A server with arguments may leave it out.
pub fn public_url_from_environment() -> Option<PublicUrl> {
    let value = environment("DUSK_PUBLIC_URL")?;
    PublicUrl::parse(value.to_str()?)
}

/// A setting that a server with arguments reads too.
pub fn log_level_from_environment() -> Result<LevelFilter, String> {
    log_level(environment("DUSK_LOG_LEVEL"))
}

/// A setting that a server with arguments reads too: in minutes, how old a sign in may be to
/// count as recent.
pub fn recent_sign_in_from_environment() -> Result<u16, String> {
    recent_sign_in(environment("DUSK_RECENT_SIGN_IN_MINUTES"))
}

/// The one setting that `dusk ready` reads without arguments.
pub fn port_from_environment() -> Result<u16, String> {
    let value = environment("DUSK_PORT").and_then(|value| value.into_string().ok());
    port("DUSK_PORT", &value.unwrap_or_default())
}

/// How long `dusk invite` waits for the person: 30 minutes, or the shorter time that is set.
pub fn invite_wait_from_environment() -> Result<Duration, String> {
    const MOST: u64 = 30 * 60;
    let value = std::env::var_os("DUSK_INVITE_WAIT_SECONDS").filter(|value| !value.is_empty());
    let seconds = match value {
        None => Some(MOST),
        Some(value) => value.to_str().and_then(|value| value.parse().ok()),
    };
    seconds
        .filter(|seconds| (1..=MOST).contains(seconds))
        .map(Duration::from_secs)
        .ok_or_else(|| "DUSK_INVITE_WAIT_SECONDS must be a number from 1 to 1800".into())
}

/// Where the image keeps its data, when the environment says so. The password of its database
/// can be there.
pub fn data_dir_from_environment() -> Option<PathBuf> {
    environment("DUSK_DATA_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The other setting that a server with arguments reads. There it may be left out.
pub fn default_language_from_environment() -> Result<Option<&'static str>, String> {
    environment("DUSK_DEFAULT_LANGUAGE")
        .filter(|value| !value.is_empty())
        .map(|value| language(&value.to_string_lossy()))
        .transpose()
}

fn language(value: &str) -> Result<&'static str, String> {
    match value {
        "en" => Ok("en"),
        "nl" => Ok("nl"),
        _ => Err("DUSK_DEFAULT_LANGUAGE must be en or nl".into()),
    }
}

fn environment(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

fn log_level(value: Option<OsString>) -> Result<LevelFilter, String> {
    match value.as_deref().map(OsStr::to_str) {
        None | Some(Some("" | "info")) => Ok(LevelFilter::INFO),
        Some(Some("error")) => Ok(LevelFilter::ERROR),
        Some(Some("warn")) => Ok(LevelFilter::WARN),
        Some(Some("debug")) => Ok(LevelFilter::DEBUG),
        Some(Some("trace")) => Ok(LevelFilter::TRACE),
        _ => Err("DUSK_LOG_LEVEL must be error, warn, info, debug or trace".into()),
    }
}

/// 15 minutes when nothing is set. At most the 12 hours that a session lasts.
fn recent_sign_in(value: Option<OsString>) -> Result<u16, String> {
    const MOST: u16 = 12 * 60;
    let minutes = match value.filter(|value| !value.is_empty()) {
        None => Some(15),
        Some(value) => value.to_str().and_then(|value| value.parse().ok()),
    };
    minutes
        .filter(|minutes| (1..=MOST).contains(minutes))
        .ok_or_else(|| "DUSK_RECENT_SIGN_IN_MINUTES must be a number from 1 to 720".into())
}

fn port(name: &str, value: &str) -> Result<u16, String> {
    value
        .parse()
        .ok()
        .filter(|port| *port != 0)
        .ok_or_else(|| format!("{name} must be a port number from 1 to 65535"))
}

impl PublicUrl {
    fn parse(value: &str) -> Option<Self> {
        let (scheme, rest) = value.split_once("://")?;
        // Checked on the text as written: the URL parser would tidy some of these away.
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        let extra = |c: char| "/\\?#@".contains(c) || c.is_whitespace() || c.is_control();
        if !scheme.eq_ignore_ascii_case("https") || rest.contains(extra) {
            return None;
        }
        let url = Url::parse(value).ok()?;
        // Passkeys are tied to a host name, so an IP address will not do.
        let Host::Domain(host) = url.host()? else {
            return None;
        };
        let plain = |c: char| c.is_ascii_alphanumeric() || "-._".contains(c);
        if !host.chars().all(plain) {
            return None;
        }
        Some(Self {
            host: host.to_string(),
            port: url.port_or_known_default().filter(|port| *port != 0)?,
        })
    }

    /// The host, with the port when it is not the usual one.
    pub fn authority(&self) -> String {
        match self.port {
            443 => self.host.clone(),
            port => format!("{}:{port}", self.host),
        }
    }
}
