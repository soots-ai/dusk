//! The readiness check: whether the server, the database and the identity provider answer.
//! The database answers once it has the migrations of this program, the identity provider once
//! its first start is set up. The server is ready once it also serves its pages in the default
//! language that the database holds.
//! `/ready` and `dusk ready` name only the parts that do not, and nothing else of the deployment.

use std::{
    fs,
    path::{Path, PathBuf},
    str::FromStr,
    sync::Arc,
    time::Duration,
};

use axum::{
    body::Body,
    extract::State,
    http::{header, uri::Authority, Response, StatusCode, Uri},
    response::IntoResponse,
};
use hyper::body::Incoming;
use hyper_util::{client::legacy::Client, rt::TokioExecutor};
use sqlx::{
    postgres::{PgConnectOptions, PgSslMode},
    ConnectOptions, Connection, PgConnection,
};
use tokio::{sync::Mutex, time::Instant};

use crate::{identity_setup, migrations, web};

/// How long the database and the identity provider each have to answer.
const LIMIT: Duration = Duration::from_secs(3);
/// How long `/ready` waits for the server to have read what the database holds.
const READ_LIMIT: Duration = Duration::from_secs(1);
/// How long the server has: longer than its own check can take.
const SERVER_LIMIT: Duration = Duration::from_secs(5);
/// More than the longest report of `/ready`.
const REPORT_LIMIT: usize = 1024;
/// The parts the server depends on, in the order a report names them.
const PARTS: [&str; 2] = ["database", "identity provider"];

/// The socket of the PostgreSQL that image/start.sh runs.
const BUNDLED_SOCKET_FOLDER: &str = "/var/run/postgresql";
const BUNDLED_SOCKET: &str = "/var/run/postgresql/.s.PGSQL.5432";

/// The file in the data folder that image/start.sh writes the database's password to, when its
/// PostgreSQL listens on loopback.
const PASSWORD_FILE: &str = "postgres-password";

/// The database role the program works as, made by a migration. See docs/security-events.md.
const APPLICATION_ROLE: &str = "dusk_app";

/// Where the database is: at a given address, from the arguments or the settings of an external
/// database, or nowhere given, which is the PostgreSQL of the image.
#[derive(Clone)]
pub enum Database {
    Given(Box<PgConnectOptions>),
    Bundled { password_file: Option<PathBuf> },
}

impl Database {
    pub fn bundled(data_dir: Option<PathBuf>) -> Self {
        Self::Bundled {
            password_file: data_dir.map(|folder| folder.join(PASSWORD_FILE)),
        }
    }

    /// How to reach the database now: at the given address, over the socket of the image, or,
    /// when there is a password for it, over loopback.
    fn target(&self) -> PgConnectOptions {
        let password_file = match self {
            Self::Given(options) => return PgConnectOptions::clone(options),
            Self::Bundled { password_file } => password_file,
        };
        // It offers no TLS.
        let options = PgConnectOptions::new_without_pgpass()
            .username("postgres")
            .database("postgres")
            .ssl_mode(PgSslMode::Disable);
        // Looked at on every attempt: the server can start before PostgreSQL has made its socket.
        let password = password_file
            .as_ref()
            .filter(|_| !Path::new(BUNDLED_SOCKET).exists())
            .and_then(|file| fs::read_to_string(file).ok());
        match password {
            Some(password) => options
                .host("127.0.0.1")
                .port(5432)
                .password(password.trim_end()),
            None => options.socket(BUNDLED_SOCKET_FOLDER),
        }
    }

    /// Signs in as the owner of the database: for the migrations and for the look at which of
    /// them are applied. All other work takes `connect_as_application`.
    pub async fn connect(&self) -> Result<PgConnection, sqlx::Error> {
        self.target().connect().await
    }

    /// A connection that works as the application role. The role is set when the session starts,
    /// so `RESET ROLE` keeps it.
    pub async fn connect_as_application(&self) -> Result<PgConnection, sqlx::Error> {
        let options = self.target().options([("role", APPLICATION_ROLE)]);
        options.connect().await
    }

    pub fn from_url(url: &str) -> Option<Self> {
        let (scheme, _) = url.split_once("://")?;
        if !["postgres", "postgresql"].contains(&scheme) {
            return None;
        }
        let options = PgConnectOptions::from_str(url).ok()?;
        Some(Self::Given(Box::new(options)))
    }

    /// Whether the database answers and has the migrations of this program.
    pub async fn answers(&self) -> bool {
        let Ok(mut connection) = self.connect().await else {
            return false;
        };
        let answered = migrations::all_applied(&mut connection).await;
        // The answer is in; how the goodbye goes does not change it.
        let _ = connection.close().await;
        answered
    }
}

/// The two parts that the server depends on.
pub struct Check {
    database: Database,
    identity_provider: Authority,
    /// The file that exists while the first start of the image's identity provider is not set up.
    setup_pending: Option<PathBuf>,
    /// When the last check of the server ended, and what it found.
    last: Mutex<Option<(Instant, Vec<&'static str>)>>,
}

impl Check {
    /// `data` is the image's data folder, when there is one.
    pub fn new(database: Database, identity_provider: Authority, data: Option<PathBuf>) -> Self {
        Self {
            database,
            identity_provider,
            setup_pending: data.map(|data| data.join("identity").join(identity_setup::PENDING)),
            last: Mutex::new(None),
        }
    }

    /// The names of the parts that do not answer. It only reads.
    async fn not_ready(&self) -> Vec<&'static str> {
        let (database, identity_provider) = tokio::join!(
            tokio::time::timeout(LIMIT, self.database.answers()),
            status(&self.identity_provider, "/auth/v1/health", LIMIT),
        );
        let mut not_ready = Vec::new();
        if database != Ok(true) {
            not_ready.push("database");
        }
        let setup_pending = self
            .setup_pending
            .as_ref()
            .is_some_and(|file| file.exists());
        if identity_provider != Some(StatusCode::OK) || setup_pending {
            not_ready.push("identity provider");
        }
        not_ready
    }

    /// Requests that wait at the same time share one check, so that many of them do not use up
    /// the database's connections. No request gets a result from before it arrived.
    ///
    /// The check runs in a task of its own, so it ends and is shared also when the client that
    /// started it disconnects. So no request waits longer than one check takes.
    async fn not_ready_shared(self: Arc<Self>) -> Vec<&'static str> {
        let arrived = Instant::now();
        let shared = tokio::spawn(async move {
            let mut last = self.last.lock().await;
            if let Some((ended, not_ready)) = &*last {
                if *ended > arrived {
                    return not_ready.clone();
                }
            }
            let not_ready = self.not_ready().await;
            *last = Some((Instant::now(), not_ready.clone()));
            not_ready
        });
        // The task fails only if a check panics: then neither part is known to answer.
        shared
            .await
            .unwrap_or_else(|_| vec!["database", "identity provider"])
    }
}

/// `GET /ready`: 200 when the database and the identity provider answer, 503 otherwise.
pub async fn answer(State(check): State<Arc<Check>>) -> impl IntoResponse {
    let mut not_ready = check.not_ready_shared().await;
    // Until it has, a page can be in another default than the chosen one.
    if !not_ready.contains(&"database")
        && tokio::time::timeout(READ_LIMIT, web::choice_read())
            .await
            .is_err()
    {
        not_ready.insert(0, "database");
    }
    let status = if not_ready.is_empty() {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        status,
        [(header::CACHE_CONTROL, "no-store")],
        report(&not_ready),
    )
}

/// `dusk ready`: asks the server, and the other two itself, so that they are known also when the
/// server is down. Returns the line to print and whether all three answer.
pub async fn command(server: &Authority, check: &Check) -> (String, bool) {
    let (server, mut not_ready) = tokio::join!(server_answer(server), check.not_ready());
    match server {
        Some((StatusCode::OK, _)) => {}
        // Only the server knows some things, such as whether it has read the default language.
        Some((StatusCode::SERVICE_UNAVAILABLE, its_report)) => {
            not_ready = named_by_either(&not_ready, &its_report);
        }
        _ => not_ready.insert(0, "server"),
    }
    (report(&not_ready), not_ready.is_empty())
}

/// The parts that the command or the server's report names, for a server that is not ready.
fn named_by_either(found: &[&str], its_report: &str) -> Vec<&'static str> {
    let named = its_report.trim_end().strip_prefix("not ready: ");
    let named: Vec<&str> = named.unwrap_or_default().split(", ").collect();
    let mut parts: Vec<_> = PARTS
        .into_iter()
        .filter(|part| found.contains(part) || named.contains(part))
        .collect();
    if parts.is_empty() {
        // It does not say which part.
        parts.push("server");
    }
    parts
}

fn report(not_ready: &[&str]) -> String {
    if not_ready.is_empty() {
        "ready\n".to_string()
    } else {
        format!("not ready: {}\n", not_ready.join(", "))
    }
}

/// The status of `GET http://<authority><path>`, or nothing when no answer came in time.
async fn status(authority: &Authority, path: &str, limit: Duration) -> Option<StatusCode> {
    let response = tokio::time::timeout(limit, get(authority, path)).await;
    Some(response.ok()??.status())
}

/// The status and report of the server's `/ready`, or nothing when no answer came in time.
async fn server_answer(server: &Authority) -> Option<(StatusCode, String)> {
    let answer = async {
        let response = get(server, "/ready").await?;
        let status = response.status();
        let body = axum::body::to_bytes(Body::new(response.into_body()), REPORT_LIMIT).await;
        let body = body.unwrap_or_default();
        Some((status, String::from_utf8_lossy(&body).into_owned()))
    };
    tokio::time::timeout(SERVER_LIMIT, answer).await.ok()?
}

async fn get(authority: &Authority, path: &str) -> Option<Response<Incoming>> {
    let uri = Uri::builder()
        .scheme("http")
        .authority(authority.clone())
        .path_and_query(path)
        .build()
        .ok()?;
    let client = Client::builder(TokioExecutor::new()).build_http::<Body>();
    client.get(uri).await.ok()
}
