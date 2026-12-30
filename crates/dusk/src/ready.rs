//! The readiness check: whether the server, the database and the identity provider answer.
//! `/ready` and `dusk ready` name only the parts that do not, and nothing else of the deployment.

use std::{path::Path, str::FromStr, sync::Arc, time::Duration};

use axum::{
    body::Body,
    extract::State,
    http::{header, uri::Authority, StatusCode, Uri},
    response::IntoResponse,
};
use hyper_util::{client::legacy::Client, rt::TokioExecutor};
use sqlx::{postgres::PgConnectOptions, ConnectOptions, Connection};
use tokio::{sync::Mutex, time::Instant};

/// How long the database and the identity provider each have to answer.
const LIMIT: Duration = Duration::from_secs(3);
/// How long the server has: longer than its own check can take.
const SERVER_LIMIT: Duration = Duration::from_secs(5);

/// The socket of the PostgreSQL that image/start.sh runs.
const BUNDLED_SOCKET_FOLDER: &str = "/var/run/postgresql";
const BUNDLED_SOCKET: &str = "/var/run/postgresql/.s.PGSQL.5432";

/// Where the database is: at a given address, or nowhere given, which is the PostgreSQL of the
/// image.
pub struct Database(Option<PgConnectOptions>);

impl Database {
    pub fn bundled() -> Self {
        Self(None)
    }

    /// How to reach the database now, and whether a refused sign in counts as an answer.
    fn target(&self) -> (PgConnectOptions, bool) {
        if let Some(options) = &self.0 {
            return (options.clone(), false);
        }
        let options = PgConnectOptions::new_without_pgpass()
            .username("postgres")
            .database("postgres");
        // Looked at on every check: the server can start before PostgreSQL has made its socket.
        if Path::new(BUNDLED_SOCKET).exists() {
            (options.socket(BUNDLED_SOCKET_FOLDER), false)
        } else {
            // Without a folder for the socket, image/start.sh has it listen on loopback, where
            // no role has a password: it can only refuse.
            (options.host("127.0.0.1").port(5432), true)
        }
    }

    pub fn from_url(url: &str) -> Option<Self> {
        let (scheme, _) = url.split_once("://")?;
        if !["postgres", "postgresql"].contains(&scheme) {
            return None;
        }
        Some(Self(Some(PgConnectOptions::from_str(url).ok()?)))
    }

    async fn answers(&self) -> bool {
        let (options, refusal_answers) = self.target();
        match options.connect().await {
            Ok(mut connection) => {
                let answered = connection.ping().await.is_ok();
                // The answer is in; how the goodbye goes does not change it.
                let _ = connection.close().await;
                answered
            }
            // SQLSTATE class 28: the sign in was refused.
            Err(sqlx::Error::Database(error)) => {
                refusal_answers && error.code().is_some_and(|code| code.starts_with("28"))
            }
            Err(_) => false,
        }
    }
}

/// The two parts that the server depends on.
pub struct Check {
    database: Database,
    identity_provider: Authority,
    /// When the last check of the server ended, and what it found.
    last: Mutex<Option<(Instant, Vec<&'static str>)>>,
}

impl Check {
    pub fn new(database: Database, identity_provider: Authority) -> Self {
        Self {
            database,
            identity_provider,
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
        if identity_provider != Some(StatusCode::OK) {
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
    let not_ready = check.not_ready_shared().await;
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
    let (server, mut not_ready) =
        tokio::join!(status(server, "/ready", SERVER_LIMIT), check.not_ready());
    if !matches!(
        server,
        Some(StatusCode::OK | StatusCode::SERVICE_UNAVAILABLE)
    ) {
        not_ready.insert(0, "server");
    }
    (report(&not_ready), not_ready.is_empty())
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
    let uri = Uri::builder()
        .scheme("http")
        .authority(authority.clone())
        .path_and_query(path)
        .build()
        .ok()?;
    let client = Client::builder(TokioExecutor::new()).build_http::<Body>();
    let response = tokio::time::timeout(limit, client.get(uri)).await;
    Some(response.ok()?.ok()?.status())
}
