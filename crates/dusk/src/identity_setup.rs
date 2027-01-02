//! The setup of the identity provider of the image. At its first start it removes the default
//! administrator and sets a password policy under which no password can be saved.
//! image/start.sh creates the keys and marks the first start as pending until this is done.
//! Later it lifts that block and no longer asks for MFA, or does both again, as the security
//! settings say. No request, header or answer is logged: they can hold a key.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use axum::{
    body::{to_bytes, Body},
    http::{header, uri::Authority, HeaderValue, Method, Request, StatusCode},
};
use hyper_util::{client::legacy::Client, rt::TokioExecutor};
use serde_json::{Map, Value};
use tokio::time::{sleep, timeout};

use crate::sign_in::CLIENT_ID;

/// The file in the identity provider's folder that exists until its first start is complete.
pub const PENDING: &str = "first-start";
/// The default administrator of an empty identity provider.
const DEFAULT_ADMINISTRATOR: &str = "admin@localhost";
/// No password is both this long and this short.
const PASSWORDS_BLOCKED: &str = r#"{"length_min":128,"length_max":8}"#;
/// What a password takes while MFA is off: the identity provider's own default. It is kept here
/// because no key of Dusk can read the policy.
const PASSWORDS_ALLOWED: &str = concat!(
    r#"{"length_min":14,"length_max":128,"include_lower_case":1,"include_upper_case":1,"#,
    r#""include_digits":1,"include_special":1,"valid_days":180,"not_recently_used":3}"#,
);
/// The key that changes whether Dusk's client asks for MFA, below the identity provider's folder.
const CLIENT_KEY: &str = "keys/dusk-mfa";
/// How long the identity provider has to answer one request.
const LIMIT: Duration = Duration::from_secs(10);
/// How long to wait before the next attempt.
const PAUSE: Duration = Duration::from_millis(500);
/// Far more than the list of users of a first start needs.
const ANSWER_LIMIT: usize = 1024 * 1024;

/// Completes a pending first start, waiting for as long as the identity provider does not
/// answer. `identity` is its folder.
pub async fn run(identity: PathBuf, identity_provider: Authority) {
    let pending = identity.join(PENDING);
    if !pending.exists() {
        return;
    }
    let provider = Provider::new(identity_provider);
    while !provider.healthy().await {
        sleep(PAUSE).await;
    }
    let mut reported = String::new();
    while let Err(failure) = set_up(&identity, &provider).await {
        if failure != reported {
            tracing::warn!(
                "the identity provider is not set up yet, trying again: could not {failure}"
            );
            reported = failure;
        }
        sleep(PAUSE).await;
    }
    tracing::info!("the identity provider is set up");
}

/// Each step can be done again. The pending mark goes last.
async fn set_up(identity: &Path, provider: &Provider) -> Result<(), String> {
    let keys = identity.join("keys");
    let install = key(&keys.join("dusk-install"))?;
    remove_default_administrator(provider, &install).await?;

    set_password_policy(identity, provider, PASSWORDS_BLOCKED).await?;

    // The install key has done its work, and the file that gave the keys to the provider too.
    remove(&keys.join("dusk-install"))?;
    remove(&identity.join("bootstrap/api_keys.json"))?;
    remove(&identity.join("bootstrap/clients.json"))?;
    remove(&identity.join(PENDING))
}

async fn set_password_policy(
    identity: &Path,
    provider: &Provider,
    policy: &str,
) -> Result<(), String> {
    let key = key(&identity.join("keys/dusk-password-policy"))?;
    let path = "/auth/v1/password_policy";
    let (status, _) = provider
        .send(Method::PUT, path, Some(&key), policy)
        .await
        .ok_or("set the password policy: no answer")?;
    if status != StatusCode::OK {
        return Err(format!("set the password policy: status {status}"));
    }
    Ok(())
}

/// Whether the deployment has the key that turning MFA off takes.
pub fn can_change_mfa(identity: &Path) -> bool {
    identity.join(CLIENT_KEY).exists()
}

/// With `required`, Dusk's client asks for MFA and no password can be saved. Without it, the
/// client does not ask and a password that follows the policy can be saved. On an error one of
/// the two can be done and the other not.
pub async fn require_mfa(
    identity: &Path,
    provider: Authority,
    required: bool,
) -> Result<(), String> {
    let provider = Provider::new(provider);
    // Read before anything changes.
    let client_key = key(&identity.join(CLIENT_KEY))?;
    key(&identity.join("keys/dusk-password-policy"))?;
    if required {
        set_client_mfa(&provider, &client_key, required).await?;
        set_password_policy(identity, &provider, PASSWORDS_BLOCKED).await
    } else {
        set_password_policy(identity, &provider, PASSWORDS_ALLOWED).await?;
        set_client_mfa(&provider, &client_key, required).await
    }
}

/// Changes `force_mfa` of Dusk's client, and nothing else of it.
async fn set_client_mfa(
    provider: &Provider,
    key: &HeaderValue,
    required: bool,
) -> Result<(), String> {
    let path = format!("/auth/v1/clients/{CLIENT_ID}");
    let (status, client) = provider
        .send(Method::GET, &path, Some(key), "")
        .await
        .ok_or("read the client of Dusk: no answer")?;
    if status != StatusCode::OK {
        return Err(format!("read the client of Dusk: status {status}"));
    }
    let mut client: Map<String, Value> =
        serde_json::from_slice(&client).map_err(|_| "read the client of Dusk: not a client")?;
    client.insert("force_mfa".to_string(), required.into());
    let (status, _) = provider
        .send(
            Method::PUT,
            &path,
            Some(key),
            Value::from(client).to_string(),
        )
        .await
        .ok_or("change the client of Dusk: no answer")?;
    if status != StatusCode::OK {
        return Err(format!("change the client of Dusk: status {status}"));
    }
    Ok(())
}

async fn remove_default_administrator(
    provider: &Provider,
    key: &HeaderValue,
) -> Result<(), String> {
    let (status, users) = provider
        .send(Method::GET, "/auth/v1/users", Some(key), "")
        .await
        .ok_or("list the users: no answer")?;
    if status != StatusCode::OK {
        return Err(format!("list the users: status {status}"));
    }
    let users: Vec<Value> =
        serde_json::from_slice(&users).map_err(|_| "list the users: not a list")?;
    let administrators = users
        .iter()
        .filter(|user| user["email"] == DEFAULT_ADMINISTRATOR);
    for user in administrators {
        let id = user["id"]
            .as_str()
            .filter(|id| id.chars().all(|c| c.is_ascii_alphanumeric()))
            .ok_or("remove the default administrator: no user ID")?;
        let path = format!("/auth/v1/users/{id}");
        let (status, _) = provider
            .send(Method::DELETE, &path, Some(key), "")
            .await
            .ok_or("remove the default administrator: no answer")?;
        if !status.is_success() {
            return Err(format!("remove the default administrator: status {status}"));
        }
    }
    Ok(())
}

/// The value of an `Authorization` header with the key in `file`.
pub fn key(file: &Path) -> Result<HeaderValue, String> {
    let key = fs::read_to_string(file).map_err(|error| format!("read a key: {error}"))?;
    let mut value = HeaderValue::try_from(format!("API-Key {}", key.trim()))
        .map_err(|_| "read a key: not a key")?;
    value.set_sensitive(true);
    Ok(value)
}

fn remove(file: &Path) -> Result<(), String> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(format!("remove a file of the first start: {error}"))
        }
        _ => Ok(()),
    }
}

/// The identity provider, asked directly.
pub struct Provider {
    client: Client<hyper_util::client::legacy::connect::HttpConnector, Body>,
    authority: Authority,
}

impl Provider {
    pub fn new(authority: Authority) -> Self {
        Self {
            client: Client::builder(TokioExecutor::new()).build_http(),
            authority,
        }
    }

    pub async fn healthy(&self) -> bool {
        let answer = self.send(Method::GET, "/auth/v1/health", None, "").await;
        answer.is_some_and(|(status, _)| status == StatusCode::OK)
    }

    /// The status and body of the answer, or nothing when no answer came in time.
    pub async fn send(
        &self,
        method: Method,
        path: &str,
        key: Option<&HeaderValue>,
        json: impl Into<String>,
    ) -> Option<(StatusCode, Vec<u8>)> {
        let json = json.into();
        let mut request = Request::builder()
            .method(method)
            .uri(format!("http://{}{path}", self.authority));
        if let Some(key) = key {
            request = request.header(header::AUTHORIZATION, key);
        }
        if !json.is_empty() {
            request = request.header(header::CONTENT_TYPE, "application/json");
        }
        let request = request.body(Body::from(json)).ok()?;
        let answer = async {
            let response = self.client.request(request).await.ok()?;
            let status = response.status();
            let body = to_bytes(Body::new(response.into_body()), ANSWER_LIMIT)
                .await
                .ok()?;
            Some((status, body.to_vec()))
        };
        timeout(LIMIT, answer).await.ok()?
    }
}
