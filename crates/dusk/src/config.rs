//! The settings of the image, read from environment variables. See docs/configuration.md.

use std::{
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use tracing::level_filters::LevelFilter;
use url::{Host, Url};

/// The ports of the identity provider and of its mail drop, as set in image/rauthy.toml.
const IDENTITY_PROVIDER_PORTS: [u16; 4] = [8025, 8081, 8100, 8200];

/// The variables of the database.
pub const DATABASE_SETTINGS: [&str; 8] = [
    "DUSK_DATABASE",
    "DUSK_DATABASE_HOST",
    "DUSK_DATABASE_PORT",
    "DUSK_DATABASE_NAME",
    "DUSK_DATABASE_USER",
    "DUSK_DATABASE_PASSWORD",
    "DUSK_DATABASE_PASSWORD_FILE",
    "DUSK_DATABASE_TLS",
];

/// The settings that a start uses. The others are only checked so far.
pub struct Settings {
    pub public_url: PublicUrl,
    pub port: u16,
    pub data_dir: PathBuf,
    pub log_level: LevelFilter,
    pub default_language: &'static str,
    /// In minutes: how old a sign in may be to count as recent.
    pub recent_sign_in_minutes: u16,
    /// The database when it is not the bundled one.
    pub external_database: Option<ExternalDatabase>,
}

/// A PostgreSQL of the administrator. No `Debug`, so that the password cannot be printed.
pub struct ExternalDatabase {
    pub host: String,
    pub port: u16,
    pub name: String,
    pub user: String,
    pub password: String,
    /// Never connect without encryption.
    pub require_tls: bool,
}

/// The mail server of the settings, to which the mail of the identity provider goes on.
#[derive(Clone)]
pub struct Smtp {
    pub host: String,
    pub port: u16,
    /// The user name and the password, when a user name is set.
    pub sign_in: Option<(String, String)>,
    /// The sender as set, which may name a person: `Dusk <dusk@example.org>`.
    pub from: String,
    /// Its address alone.
    pub from_address: String,
    pub security: SmtpSecurity,
}

#[derive(Clone, Copy, PartialEq)]
pub enum SmtpSecurity {
    /// Encrypted after the greeting.
    StartTls,
    /// Encrypted from the start.
    Tls,
    None,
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

        if !["bundled", "external"].contains(&required("DUSK_DATABASE")?.as_str()) {
            return Err("DUSK_DATABASE must be bundled or external".into());
        }
        let external_database = external_database(&variable)?;

        smtp(&variable, &public_url.host)?;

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
            external_database,
        })
    }
}

/// The external database, which a server with arguments and the commands read too.
pub fn external_database_from_environment() -> Result<Option<ExternalDatabase>, String> {
    external_database(&environment)
}

/// Every variable of the database is read in both cases, and those of an external database are
/// checked only for one. No message repeats a value.
fn external_database(
    variable: &impl Fn(&str) -> Option<OsString>,
) -> Result<Option<ExternalDatabase>, String> {
    let [kind, host, port_number, name, user, password, password_file, tls] = DATABASE_SETTINGS
        .map(|setting| (setting, variable(setting).filter(|value| !value.is_empty())));
    let optional = |(setting, value): (&str, Option<OsString>)| {
        value
            .map(|value| value.into_string())
            .transpose()
            .map_err(|_| format!("{setting} is not valid UTF-8 text"))
    };
    let required = |(setting, value): (&str, Option<OsString>)| {
        optional((setting, value))?
            .ok_or_else(|| format!("{setting} is required, but it is not set or empty"))
    };
    if kind.1.is_none_or(|kind| kind != "external") {
        optional(password)?;
        return Ok(None);
    }

    let host = required(host)?;
    let port = match optional(port_number)? {
        Some(value) => port("DUSK_DATABASE_PORT", &value)?,
        None => 5432,
    };
    let name = required(name)?;
    let user = required(user)?;
    let password =
        match (optional(password)?, password_file.1) {
            (Some(_), Some(_)) => {
                return Err(
                    "set DUSK_DATABASE_PASSWORD or DUSK_DATABASE_PASSWORD_FILE, not both".into(),
                )
            }
            (Some(password), None) => password,
            (None, Some(file)) => password_in(Path::new(&file))?,
            (None, None) => return Err(
                "DUSK_DATABASE_PASSWORD or DUSK_DATABASE_PASSWORD_FILE is required, but neither \
                 is set"
                    .into(),
            ),
        };
    let require_tls = match optional(tls)?.as_deref() {
        None | Some("prefer") => false,
        Some("require") => true,
        Some(_) => return Err("DUSK_DATABASE_TLS must be prefer or require".into()),
    };
    Ok(Some(ExternalDatabase {
        host,
        port,
        name,
        user,
        password,
        require_tls,
    }))
}

/// The password in `file`, without the one line end it may end with.
fn password_in(file: &Path) -> Result<String, String> {
    let text = fs::read_to_string(file)
        .map_err(|error| format!("DUSK_DATABASE_PASSWORD_FILE cannot be read: {error}"))?;
    let password = text.strip_suffix('\n').map_or(text.as_str(), |line| {
        line.strip_suffix('\r').unwrap_or(line)
    });
    if password.is_empty() {
        return Err("DUSK_DATABASE_PASSWORD_FILE holds no password".into());
    }
    Ok(password.to_string())
}

/// The public web address, for sign in. A server with arguments may leave it out.
pub fn public_url_from_environment() -> Option<PublicUrl> {
    let value = environment("DUSK_PUBLIC_URL")?;
    PublicUrl::parse(value.to_str()?)
}

/// The mail server, which a server with arguments reads too. `host` is the public host name.
pub fn smtp_from_environment(host: &str) -> Result<Option<Smtp>, String> {
    smtp(&environment, host)
}

/// Every variable of the mail server is read and checked. Without `DUSK_SMTP_HOST` there is
/// none.
fn smtp(
    variable: &impl Fn(&str) -> Option<OsString>,
    public_host: &str,
) -> Result<Option<Smtp>, String> {
    let optional = |name: &str| {
        variable(name)
            .filter(|value| !value.is_empty())
            .map(|value| value.into_string())
            .transpose()
            .map_err(|_| format!("{name} is not valid UTF-8 text"))
    };
    let host = optional("DUSK_SMTP_HOST")?;
    let port = match optional("DUSK_SMTP_PORT")? {
        Some(value) => port("DUSK_SMTP_PORT", &value)?,
        None => 587,
    };
    let user = optional("DUSK_SMTP_USER")?;
    let password = optional("DUSK_SMTP_PASSWORD")?;
    let from = optional("DUSK_SMTP_FROM")?;
    let security = match optional("DUSK_SMTP_MODE")?.as_deref() {
        None | Some("starttls") => SmtpSecurity::StartTls,
        Some("tls") => SmtpSecurity::Tls,
        Some("none") => SmtpSecurity::None,
        Some(_) => return Err("DUSK_SMTP_MODE must be starttls, tls or none".into()),
    };
    let Some(host) = host else {
        return Ok(None);
    };
    let from = from.unwrap_or_else(|| match &user {
        Some(user) if user.contains('@') => user.clone(),
        _ => format!("dusk@{public_host}"),
    });
    let from_address = sender_address(&from).ok_or("DUSK_SMTP_FROM must be an email address")?;
    Ok(Some(Smtp {
        host,
        port,
        sign_in: user.map(|user| (user, password.unwrap_or_default())),
        from,
        from_address,
        security,
    }))
}

/// The address of `sender`, which is an address alone or `Name <address>`.
fn sender_address(sender: &str) -> Option<String> {
    if sender.chars().any(char::is_control) {
        return None;
    }
    let address = match sender.trim().strip_suffix('>') {
        Some(named) => named.rsplit_once('<')?.1,
        None => sender.trim(),
    };
    let plain = |c: char| !c.is_whitespace() && !"<>".contains(c);
    address
        .split_once('@')
        .filter(|(local, domain)| !local.is_empty() && !domain.is_empty())
        .filter(|_| address.chars().all(plain))
        .map(|_| address.to_string())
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

/// 15 minutes when nothing is set. At most 12 hours.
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
