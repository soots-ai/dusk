//! Sign in through the identity provider: the authorization code flow with PKCE. The server
//! exchanges the code, keeps the tokens and gives the browser one cookie for its session.
//! No token, code or cookie is logged. See docs/sign-in.md.

use std::{fs, future::Future, path::PathBuf, pin::Pin, sync::Arc, time::Duration};

use axum::{
    body::{to_bytes, Body},
    extract::{Query, State},
    http::{
        header,
        uri::{Authority, PathAndQuery, Scheme},
        StatusCode, Uri,
    },
    response::{IntoResponse, Redirect, Response},
    routing::get,
    Json, Router,
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use hyper_util::{
    client::legacy::{connect::HttpConnector, Client},
    rt::TokioExecutor,
};
use openidconnect::{
    core::{CoreAuthenticationFlow, CoreClient, CoreJwsSigningAlgorithm, CoreProviderMetadata},
    AuthorizationCode, ClientId, ClientSecret, CsrfToken, EndpointMaybeSet, EndpointNotSet,
    EndpointSet, HttpRequest, HttpResponse, IssuerUrl, Nonce, OAuth2TokenResponse,
    PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope, TokenResponse,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{Connection, PgConnection};
use tokio::{
    sync::{Semaphore, SemaphorePermit},
    time::timeout,
};

use crate::{
    identity_setup::{self, Provider},
    invite::{self, Accounts},
    ready::Database,
    session::{self, Person, Refusal, Tokens},
};

/// Holds the session. `__Host-`: only this host can set it, and only over HTTPS.
const SESSION_COOKIE: &str = "__Host-dusk_session";
/// Binds the answer of the identity provider to the browser that began the sign in.
const SIGN_IN_COOKIE: &str = "__Host-dusk_sign_in";
/// How long a person has at the identity provider.
const SIGN_IN_MINUTES: i64 = 10;
/// Dusk's own client at the identity provider, created by image/start.sh.
const CLIENT_ID: &str = "dusk";
/// How long the database and the identity provider together have for one request.
const LIMIT: Duration = Duration::from_secs(10);
/// How many requests use the database at once.
const CONNECTIONS: usize = 16;
/// Far more than an answer of the identity provider needs.
const ANSWER_LIMIT: usize = 1024 * 1024;

type OidcClient = CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

/// The server cannot check, or cannot finish a sign in: nobody gets anything.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct Unavailable(&'static str);

impl From<sqlx::Error> for Unavailable {
    fn from(_: sqlx::Error) -> Self {
        // The database's own message is left out: it can quote a value.
        Self("the database could not be used")
    }
}

/// Requests to the public addresses of the identity provider, sent to it directly: the server
/// does not need the way in that browsers take.
#[derive(Clone)]
struct Direct {
    client: Client<HttpConnector, Body>,
    identity_provider: Authority,
    /// The public web address, `https://host` or `https://host:port`.
    public_url: String,
}

impl Direct {
    /// As the sign in library takes it: a function that owns what it needs.
    fn http(
        &self,
    ) -> impl Fn(HttpRequest) -> Pin<Box<dyn Future<Output = Result<HttpResponse, Unavailable>> + Send>>
    {
        let direct = self.clone();
        move |request| Box::pin(direct.clone().send(request))
    }

    async fn send(self, request: HttpRequest) -> Result<HttpResponse, Unavailable> {
        const NO_ANSWER: Unavailable = Unavailable("the identity provider does not answer");
        let (mut parts, body) = request.into_parts();
        let path = parts.uri.path_and_query().map(PathAndQuery::as_str);
        let own = format!("{}{}", self.public_url, path.unwrap_or_default());
        if parts.uri.to_string() != own {
            return Err(Unavailable(
                "the identity provider named an address elsewhere",
            ));
        }
        let mut uri = parts.uri.into_parts();
        uri.scheme = Some(Scheme::HTTP);
        uri.authority = Some(self.identity_provider.clone());
        parts.uri = Uri::from_parts(uri).map_err(|_| NO_ANSWER)?;
        let request = axum::http::Request::from_parts(parts, Body::from(body));
        let response = self.client.request(request).await.map_err(|_| NO_ANSWER)?;
        let (parts, body) = response.into_parts();
        let body = to_bytes(Body::new(body), ANSWER_LIMIT)
            .await
            .map_err(|_| NO_ANSWER)?;
        Ok(HttpResponse::from_parts(parts, body.to_vec()))
    }
}

/// What sign in needs.
pub struct SignIn {
    database: Database,
    /// Where the identity provider listens for this server.
    identity_provider: Authority,
    /// The public web address, `https://host` or `https://host:port`.
    public_url: Option<String>,
    /// The folder of the image's identity provider, with the keys.
    identity: Option<PathBuf>,
    client: Client<HttpConnector, Body>,
    connections: Semaphore,
}

/// `GET /api/sign-in` sends the browser to the identity provider, which sends it back to
/// `/api/sign-in/callback`. `GET /api/session` is for a signed in person only.
pub fn router(sign_in: SignIn) -> Router {
    Router::new()
        .route("/api/session", get(who))
        .route("/api/sign-in", get(start))
        .route("/api/sign-in/callback", get(finish))
        .with_state(Arc::new(sign_in))
}

impl SignIn {
    pub fn new(
        database: Database,
        identity_provider: Authority,
        public_url: Option<String>,
        identity: Option<PathBuf>,
    ) -> Self {
        Self {
            database,
            identity_provider,
            public_url,
            identity,
            client: Client::builder(TokioExecutor::new()).build_http(),
            connections: Semaphore::new(CONNECTIONS),
        }
    }

    async fn connect(&self) -> Result<(SemaphorePermit<'_>, PgConnection), Unavailable> {
        let turn = self.connections.acquire().await;
        let turn = turn.map_err(|_| Unavailable("the server is stopping"))?;
        Ok((turn, self.database.connect().await?))
    }

    /// The person of the session with the cookie value `value`, when there is access now.
    async fn person(&self, value: Option<&str>) -> Result<Result<Person, Refusal>, Unavailable> {
        let (_turn, mut connection) = self.connect().await?;
        let person = match session::check(&mut connection, value).await? {
            Ok(person) if !self.has_account(&person.subject).await? => {
                session::end(&mut connection, value.unwrap_or_default()).await?;
                Err(Refusal::Revoked)
            }
            checked => checked,
        };
        // The answer is in; how the goodbye goes does not change it.
        let _ = connection.close().await;
        Ok(person)
    }

    /// Whether the identity provider still has the account, and it is enabled.
    async fn has_account(&self, subject: &str) -> Result<bool, Unavailable> {
        Ok(self.account(subject).await?.is_some())
    }

    /// The account at the identity provider, when it still has it and it is enabled.
    async fn account(&self, subject: &str) -> Result<Option<Value>, Unavailable> {
        // It becomes a part of an address.
        if subject.is_empty() || !subject.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Ok(None);
        }
        let accounts = self.accounts()?;
        let path = format!("/auth/v1/users/{subject}");
        match accounts
            .provider
            .send(axum::http::Method::GET, &path, Some(&accounts.key), "")
            .await
        {
            Some((StatusCode::OK, user)) => {
                let user: Value = serde_json::from_slice(&user)
                    .map_err(|_| Unavailable("the identity provider gave no account"))?;
                Ok((user["enabled"] == true).then_some(user))
            }
            Some((StatusCode::NOT_FOUND, _)) => Ok(None),
            _ => Err(Unavailable(
                "the identity provider did not look up an account",
            )),
        }
    }

    /// The identity provider, with the key to ask it about accounts.
    fn accounts(&self) -> Result<Accounts, Unavailable> {
        let key = identity_setup::key(&self.identity()?.join("keys/dusk"))
            .map_err(|_| Unavailable("the key of the identity provider cannot be read"))?;
        let provider = Provider::new(self.identity_provider.clone());
        Ok(Accounts { provider, key })
    }

    /// Makes an invited person active who did not join yet, once the identity provider shows a
    /// passkey of the account.
    async fn join(
        &self,
        connection: &mut PgConnection,
        issuer: &str,
        subject: &str,
    ) -> Result<(), Unavailable> {
        let Some(account) = self.account(subject).await? else {
            return Ok(());
        };
        let Some(email) = account["email"].as_str() else {
            return Err(Unavailable("the identity provider gave no address"));
        };
        let passkeys = self.accounts()?.passkeys(subject).await;
        let passkeys =
            passkeys.map_err(|_| Unavailable("the identity provider did not list the passkeys"))?;
        if passkeys == 0 {
            return Ok(());
        }
        Ok(invite::join(connection, issuer, email, subject, passkeys).await?)
    }

    fn identity(&self) -> Result<&PathBuf, Unavailable> {
        self.identity
            .as_ref()
            .ok_or(Unavailable("there is no folder of the identity provider"))
    }

    fn direct(&self) -> Result<Direct, Unavailable> {
        Ok(Direct {
            client: self.client.clone(),
            identity_provider: self.identity_provider.clone(),
            public_url: self.public_url()?.to_string(),
        })
    }

    fn public_url(&self) -> Result<&str, Unavailable> {
        self.public_url
            .as_deref()
            .ok_or(Unavailable("DUSK_PUBLIC_URL is not set"))
    }

    /// Dusk as a client of the identity provider, with what the provider says about itself now.
    async fn oidc(&self) -> Result<OidcClient, Unavailable> {
        let public_url = self.public_url()?;
        let secret = fs::read_to_string(self.identity()?.join("keys/dusk-client"))
            .map_err(|_| Unavailable("the secret of Dusk's client cannot be read"))?;
        let issuer = IssuerUrl::new(format!("{public_url}/auth/v1/"))
            .map_err(|_| Unavailable("DUSK_PUBLIC_URL is not a web address"))?;
        let redirect = RedirectUrl::new(format!("{public_url}/api/sign-in/callback"))
            .map_err(|_| Unavailable("DUSK_PUBLIC_URL is not a web address"))?;
        let http = self.direct()?.http();
        let metadata = CoreProviderMetadata::discover_async(issuer, &http)
            .await
            .map_err(|_| Unavailable("the identity provider did not say how to sign in"))?;
        let secret = ClientSecret::new(secret.trim().to_string());
        let id = ClientId::new(CLIENT_ID.to_string());
        Ok(
            CoreClient::from_provider_metadata(metadata, id, Some(secret))
                .set_redirect_uri(redirect),
        )
    }

    /// Exchanges the code for tokens, checks who they name and makes the session. Returns the
    /// value for its cookie, or why that person gets none.
    async fn complete(
        &self,
        code: String,
        attempt: Attempt,
    ) -> Result<Result<String, Refusal>, Unavailable> {
        let client = self.oidc().await?;
        let http = self.direct()?.http();
        let exchange = client
            .exchange_code(AuthorizationCode::new(code))
            .map_err(|_| Unavailable("the identity provider takes no codes"))?
            .set_pkce_verifier(PkceCodeVerifier::new(attempt.verifier))
            .request_async(&http)
            .await;
        // The error is left out of the log: it can quote the answer.
        let answer =
            exchange.map_err(|_| Unavailable("the identity provider gave no tokens for a code"))?;
        let id_token = answer
            .id_token()
            .ok_or(Unavailable("the identity provider gave no identity token"))?;
        let verifier = client
            .id_token_verifier()
            .set_allowed_algs([CoreJwsSigningAlgorithm::EdDsa]);
        let claims = id_token
            .claims(&verifier, &Nonce::new(attempt.nonce))
            .map_err(|_| Unavailable("the identity token was not accepted"))?;
        let tokens = Tokens {
            access_token: answer.access_token().secret().clone(),
            id_token: id_token.to_string(),
            refresh_token: answer.refresh_token().map(|token| token.secret().clone()),
        };
        let (_turn, mut connection) = self.connect().await?;
        let issuer = claims.issuer().as_str();
        let subject = claims.subject().as_str();
        let mut session = session::create(&mut connection, issuer, subject, &tokens).await?;
        // An invited person is not a person yet at the first sign in, unless `dusk invite` saw
        // the passkey. Looked again even when nothing was joined here: the command can have done
        // it just now.
        if session == Err(Refusal::Revoked) {
            self.join(&mut connection, issuer, subject).await?;
            session = session::create(&mut connection, issuer, subject, &tokens).await?;
        }
        let _ = connection.close().await;
        Ok(session)
    }
}

/// What one sign in has to come back with, as the sign in cookie holds it.
struct Attempt {
    state: String,
    nonce: String,
    verifier: String,
}

impl Attempt {
    /// The parts are base64url text, so a dot separates them.
    fn cookie_value(&self) -> String {
        format!("{}.{}.{}", self.state, self.nonce, self.verifier)
    }

    fn from_cookie_value(value: &str) -> Option<Self> {
        let mut parts = value.split('.').map(str::to_string);
        let attempt = Self {
            state: parts.next()?,
            nonce: parts.next()?,
            verifier: parts.next()?,
        };
        parts.next().is_none().then_some(attempt)
    }
}

fn cookie(name: &'static str, value: String) -> Cookie<'static> {
    Cookie::build((name, value))
        .path("/")
        .secure(true)
        .http_only(true)
        .same_site(SameSite::Lax)
        .build()
}

/// Makes the browser drop the cookie `name`.
fn removal(name: &'static str) -> Cookie<'static> {
    let mut removal = cookie(name, String::new());
    removal.set_max_age(time::Duration::ZERO);
    removal
}

/// Not stored by anything on the way: it is for this browser only.
fn private(answer: impl IntoResponse) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], answer).into_response()
}

fn cannot_sign_in(why: &str) -> Response {
    tracing::warn!("sign in: {why}");
    private((
        StatusCode::SERVICE_UNAVAILABLE,
        "Dusk cannot sign you in right now. Try again later.\n",
    ))
}

/// `GET /api/session`: who is signed in. 401 or 403 with the reason when nobody is, and 503 when
/// that cannot be checked.
async fn who(State(sign_in): State<Arc<SignIn>>, jar: CookieJar) -> Response {
    let value = jar.get(SESSION_COOKIE).map(Cookie::value);
    let checked = timeout(LIMIT, sign_in.person(value)).await;
    match checked.unwrap_or(Err(Unavailable("the check took too long"))) {
        Ok(Ok(person)) => private(Json(json!({ "id": person.id, "email": person.email }))),
        Ok(Err(refusal)) => {
            let status = match refusal {
                Refusal::NoSession | Refusal::Expired => StatusCode::UNAUTHORIZED,
                Refusal::Revoked | Refusal::Suspended => StatusCode::FORBIDDEN,
            };
            private((status, Json(json!({ "reason": refusal.reason() }))))
        }
        Err(why) => {
            tracing::warn!("a session could not be checked: {why}");
            private(StatusCode::SERVICE_UNAVAILABLE)
        }
    }
}

/// `GET /api/sign-in`: to the identity provider.
async fn start(State(sign_in): State<Arc<SignIn>>, jar: CookieJar) -> Response {
    let client = timeout(LIMIT, sign_in.oidc()).await;
    let client = match client.unwrap_or(Err(Unavailable("it took too long"))) {
        Ok(client) => client,
        Err(why) => return cannot_sign_in(why.0),
    };
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let (address, state, nonce) = client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .add_scope(Scope::new("email".to_string()))
        .set_pkce_challenge(challenge)
        .url();
    let attempt = Attempt {
        state: state.secret().clone(),
        nonce: nonce.secret().clone(),
        verifier: verifier.secret().clone(),
    };
    let mut binding = cookie(SIGN_IN_COOKIE, attempt.cookie_value());
    binding.set_max_age(time::Duration::minutes(SIGN_IN_MINUTES));
    private((jar.add(binding), Redirect::to(address.as_str())))
}

/// What the identity provider sends the browser back with.
#[derive(Deserialize)]
struct Answer {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// An answer that no code is exchanged for. `why` names nothing of the request.
fn back_to_sign_in(jar: CookieJar, why: &str) -> Response {
    tracing::warn!("sign in: {why}");
    private((jar, Redirect::to("/signin")))
}

/// `GET /api/sign-in/callback`: back from the identity provider. Ends at the start page with a
/// session, or at a page without one.
async fn finish(
    State(sign_in): State<Arc<SignIn>>,
    jar: CookieJar,
    Query(answer): Query<Answer>,
) -> Response {
    let attempt = jar
        .get(SIGN_IN_COOKIE)
        .and_then(|cookie| Attempt::from_cookie_value(cookie.value()))
        .filter(|attempt| answer.state.as_ref() == Some(&attempt.state));
    // One sign in, one answer.
    let jar = jar.add(removal(SIGN_IN_COOKIE));
    let (attempt, code) = match (attempt, answer.code, answer.error) {
        (_, _, Some(_)) => return back_to_sign_in(jar, "the identity provider returned an error"),
        (None, ..) => {
            return back_to_sign_in(jar, "the state does not match a sign in of this browser")
        }
        (_, None, _) => return back_to_sign_in(jar, "the identity provider returned no code"),
        (Some(attempt), Some(code), None) => (attempt, code),
    };
    let completed = timeout(LIMIT, sign_in.complete(code, attempt)).await;
    match completed.unwrap_or(Err(Unavailable("it took too long"))) {
        Ok(Ok(value)) => {
            let jar = jar.add(cookie(SESSION_COOKIE, value));
            private((jar, Redirect::to("/")))
        }
        Ok(Err(refusal)) => {
            // Whoever was signed in here before is not the one at the browser now.
            let jar = jar.add(removal(SESSION_COOKIE));
            let address = format!("/signed-out?reason={}", refusal.reason());
            private((jar, Redirect::to(&address)))
        }
        Err(why) => (jar, cannot_sign_in(why.0)).into_response(),
    }
}
