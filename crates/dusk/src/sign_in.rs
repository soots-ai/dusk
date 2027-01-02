//! Sign in through the identity provider: the authorization code flow with PKCE. The server
//! exchanges the code, keeps the tokens and gives the browser one cookie for its session.
//! No token, code or cookie is logged. See docs/sign-in.md.

use std::{
    collections::HashMap,
    fs,
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    body::{to_bytes, Body},
    extract::{Query, State},
    http::{
        header,
        uri::{Authority, PathAndQuery, Scheme},
        StatusCode, Uri,
    },
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
    Json, Router,
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use hyper_util::{
    client::legacy::{connect::HttpConnector, Client},
    rt::TokioExecutor,
};
use openidconnect::{
    core::{
        CoreAuthPrompt, CoreAuthenticationFlow, CoreClient, CoreGenderClaim,
        CoreJweContentEncryptionAlgorithm, CoreJwsSigningAlgorithm, CoreProviderMetadata,
    },
    AdditionalClaims, AuthorizationCode, ClientId, ClientSecret, CsrfToken, EndpointMaybeSet,
    EndpointNotSet, EndpointSet, HttpRequest, HttpResponse, IdToken, IdTokenClaims,
    IdTokenVerifier, IssuerUrl, Nonce, NonceVerifier, OAuth2TokenResponse, PkceCodeChallenge,
    PkceCodeVerifier, RedirectUrl, RequestTokenError, Scope, TokenResponse,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{Connection, PgConnection};
use tokio::{
    sync::{watch, Semaphore, SemaphorePermit},
    time::timeout,
};
use url::form_urlencoded;

use crate::{
    identity_setup::{self, Provider},
    invite::{self, Accounts},
    ready::Database,
    refusal::Guard,
    security_settings::{self, SecuritySettings},
    session::{self, Due, End, Person, Refusal, Renewed, SignedIn},
    sign_out,
};

/// Holds the session. `__Host-`: only this host can set it, and only over HTTPS.
pub const SESSION_COOKIE: &str = "__Host-dusk_session";
/// Binds the answer of the identity provider to the browser that began the sign in.
const SIGN_IN_COOKIE: &str = "__Host-dusk_sign_in";
/// How long a person has at the identity provider.
const SIGN_IN_MINUTES: i64 = 10;
/// Dusk's own client at the identity provider, created by image/start.sh.
pub const CLIENT_ID: &str = "dusk";
/// How long the database and the identity provider together have for one request.
pub const LIMIT: Duration = Duration::from_secs(10);
/// How long a request waits for a renewal. Less than it has in all, so that a request after one
/// that got no answer asks anew.
const RENEWAL_LIMIT: Duration = Duration::from_secs(8);
/// How long the server listens for new tokens, also once no request waits for them: the refresh
/// token is used up by then, so an answer that is lost costs the session.
const ANSWER_WAIT: Duration = Duration::from_secs(5 * 60);
/// How long a new sign in waits for sign outs that the identity provider has not heard of yet.
const SIGN_OUT_WAIT: Duration = Duration::from_secs(2);
/// How long before its access token expires a session is due for renewal.
const RENEWAL_LEAD: Duration = Duration::from_secs(60);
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

/// The identity provider's session, which the ID token names.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct ProviderSession {
    sid: Option<String>,
}

impl AdditionalClaims for ProviderSession {}

type SessionIdToken = IdToken<
    ProviderSession,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJwsSigningAlgorithm,
>;
type SessionClaims = IdTokenClaims<ProviderSession, CoreGenderClaim>;

/// What the token endpoint answers a renewal with.
#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    id_token: Option<String>,
    refresh_token: Option<String>,
    /// In seconds.
    expires_in: Option<u64>,
}

/// What the identity provider answers a renewal with.
enum Refreshed {
    /// New tokens, whose ID token says that the person used MFA.
    Tokens(Renewed),
    /// It refuses the refresh token, or gives tokens for another account.
    Refused,
    /// No ID token, or one that does not say that the person used MFA.
    NoMfa,
}

/// A renewal with one refresh token, while a request to the identity provider for it is under
/// way.
struct Renewal {
    /// How many requests have no answer yet.
    unanswered: usize,
    /// When the newest of them began.
    newest: Instant,
    /// How it turned out, for the requests that wait. `Ok`: the session's row says.
    outcome: watch::Sender<Option<Result<(), Unavailable>>>,
}

/// The server cannot check, or cannot finish a sign in: nobody gets anything.
#[derive(Clone, Debug, thiserror::Error)]
#[error("{0}")]
pub struct Unavailable(pub &'static str);

impl From<sqlx::Error> for Unavailable {
    fn from(_: sqlx::Error) -> Self {
        // The database's own message is left out: it can quote a value.
        Self("the database could not be used")
    }
}

/// Requests to the public addresses of the identity provider, sent to it directly: the server
/// does not need the way in that browsers take.
#[derive(Clone)]
pub struct Direct {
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

    pub async fn send(self, request: HttpRequest) -> Result<HttpResponse, Unavailable> {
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
    /// The renewals under way, each by the hash of its refresh token.
    renewals: Mutex<HashMap<Vec<u8>, Renewal>>,
}

/// `GET /api/sign-in` sends the browser to the identity provider, which sends it back to
/// `/api/sign-in/callback`. `GET /api/session` is for a signed in person only and says what they
/// may do, and
/// `POST /api/sign-out` ends their session. It must be called inside the runtime: what a sign out
/// still has to do at the identity provider runs beside the requests.
pub fn router(sign_in: Arc<SignIn>) -> Router {
    tokio::spawn(sign_out::run(Arc::clone(&sign_in)));
    let session = Router::new()
        .route("/api/session", get(who))
        .with_state(Guard::shipped(Arc::clone(&sign_in)));
    Router::new()
        .merge(session)
        .route("/api/sign-in", get(start))
        .route("/api/sign-in/callback", get(finish))
        .route("/api/sign-out", post(sign_out::answer))
        .with_state(sign_in)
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
            // No connection is kept: a request on one that the other side closed would fail.
            client: Client::builder(TokioExecutor::new())
                .pool_max_idle_per_host(0)
                .build_http(),
            connections: Semaphore::new(CONNECTIONS),
            renewals: Mutex::default(),
        }
    }

    pub async fn connect(&self) -> Result<(SemaphorePermit<'_>, PgConnection), Unavailable> {
        let turn = self.connections.acquire().await;
        let turn = turn.map_err(|_| Unavailable("the server is stopping"))?;
        Ok((turn, self.database.connect_as_application().await?))
    }

    /// Whether the database answers and has this version's migrations.
    pub async fn database_answers(&self) -> bool {
        self.database.answers().await
    }

    /// The person of the request's session, or the answer that turns the request down: 401 or 403
    /// with the reason when nobody is signed in, and 503 when that cannot be checked.
    pub async fn signed_in(self: &Arc<Self>, jar: &CookieJar) -> Result<Person, Response> {
        let value = jar.get(SESSION_COOKIE).map(Cookie::value);
        let checked = timeout(LIMIT, self.person(value)).await;
        match checked.unwrap_or(Err(Unavailable("the check took too long"))) {
            Ok(Ok(person)) => Ok(person),
            Ok(Err(refusal)) => {
                let status = match refusal {
                    Refusal::NoSession | Refusal::Expired => StatusCode::UNAUTHORIZED,
                    Refusal::Revoked | Refusal::Suspended => StatusCode::FORBIDDEN,
                };
                let reason = Json(json!({ "reason": refusal.reason() }));
                Err(private((status, reason)))
            }
            Err(why) => {
                tracing::warn!("a session could not be checked: {why}");
                Err(private(StatusCode::SERVICE_UNAVAILABLE))
            }
        }
    }

    /// Whether the person used the passkey in the sign in `attempt`. The identity provider says
    /// so: the ID token names MFA, and the account has a passkey that was used since the sign in
    /// began. A return without the passkey, on a session that it still has, uses none.
    async fn used_passkey(
        &self,
        subject: &str,
        methods: &[String],
        attempt: &Attempt,
    ) -> Result<bool, Unavailable> {
        if !methods.iter().any(|method| method == "mfa") || !plain(subject) {
            return Ok(false);
        }
        let Some(started) = started(&self.client_secret()?, &attempt.state, &attempt.nonce) else {
            return Ok(false);
        };
        // No longer ago than a sign in may take.
        let since = started.max(now().saturating_sub(SIGN_IN_MINUTES.unsigned_abs() * 60));
        let used = self.accounts()?.passkey_last_used(subject).await;
        let used =
            used.map_err(|_| Unavailable("the identity provider did not list the passkeys"))?;
        Ok(used.is_some_and(|used| used >= since))
    }

    /// The person of the session with the cookie value `value`, when there is access now. A
    /// session that is due is renewed first.
    async fn person(
        self: &Arc<Self>,
        value: Option<&str>,
    ) -> Result<Result<Person, Refusal>, Unavailable> {
        let person = self.check(value).await?;
        if !person.as_ref().is_ok_and(|person| person.renewal_due) {
            return Ok(person);
        }
        self.renew(session::hash(value.unwrap_or_default())).await?;
        // The renewal can have ended the session, and more can have happened while it ran.
        self.check(value).await
    }

    /// Whether the database and the account at the identity provider allow the session now.
    async fn check(&self, value: Option<&str>) -> Result<Result<Person, Refusal>, Unavailable> {
        let (_turn, mut connection) = self.connect().await?;
        let person = match session::check(&mut connection, value).await? {
            Ok(person) if self.account(&person.subject).await?.is_none() => {
                let session = session::hash(value.unwrap_or_default());
                session::end(&mut connection, &session, End::Account).await?;
                Err(Refusal::Revoked)
            }
            checked => checked,
        };
        // The answer is in; how the goodbye goes does not change it.
        let _ = connection.close().await;
        Ok(person)
    }

    fn renewals(&self) -> MutexGuard<'_, HashMap<Vec<u8>, Renewal>> {
        // Nothing can panic while it is held, and the map is whole after every step.
        self.renewals.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Renews `session`, which is due, or waits for that. The identity provider is asked in a
    /// task of its own: what it gives is kept also when no request waits for it any more.
    async fn renew(self: &Arc<Self>, session: Vec<u8>) -> Result<(), Unavailable> {
        let Some(due) = self.due(&session).await? else {
            return Ok(());
        };
        let Some(token) = due.refresh_token else {
            return self.cannot_renew(&session).await;
        };
        let key = session::hash(&token);
        let mut outcome = {
            let mut renewals = self.renewals();
            let first = !renewals.contains_key(&key);
            let renewal = renewals.entry(key.clone()).or_insert_with(|| Renewal {
                unanswered: 0,
                newest: Instant::now(),
                outcome: watch::Sender::new(None),
            });
            // A refresh token is used once, so one request asks. It is asked again only when
            // that one is not done after the time a request waits.
            if first || renewal.newest.elapsed() >= RENEWAL_LIMIT {
                renewal.unanswered += 1;
                renewal.newest = Instant::now();
                let sign_in = Arc::clone(self);
                tokio::spawn(async move { sign_in.ask(session, key, token, due.subject).await });
            }
            renewal.outcome.subscribe()
        };
        let waited = timeout(RENEWAL_LIMIT, outcome.wait_for(Option::is_some)).await;
        let Ok(told) = waited else {
            return Err(Unavailable(
                "the identity provider did not answer a renewal in time",
            ));
        };
        match told.ok().and_then(|outcome| outcome.clone()) {
            Some(outcome) => outcome,
            None => Err(Unavailable("a renewal did not finish")),
        }
    }

    /// Asks the identity provider once for new tokens for `token`, and does what its answer says.
    async fn ask(&self, session: Vec<u8>, key: Vec<u8>, token: String, subject: String) {
        // Another request may have settled it since this one saw it due.
        let answer = match self.due(&session).await {
            Ok(Some(due)) if due.refresh_token.as_ref() == Some(&token) => {
                self.refresh(&token, &subject).await.map(Some)
            }
            Ok(_) => Ok(None),
            Err(why) => Err(why),
        };
        let outcome = match answer {
            Ok(None) => {
                self.answered(&key);
                Ok(())
            }
            Ok(Some(Refreshed::Tokens(renewed))) => {
                // Stored first: until then a refusal of the same token must not end it.
                let stored = self.store(&session, &renewed).await;
                self.answered(&key);
                stored
            }
            Ok(Some(Refreshed::NoMfa)) => {
                tracing::info!("a session ends: its renewal names no MFA");
                // Ended first, as new tokens are stored first.
                let ended = self.end_session(&session, End::MfaMissing).await;
                self.answered(&key);
                ended
            }
            Ok(Some(Refreshed::Refused)) => match self.answered(&key) {
                0 => self.refused(&session, &token).await,
                // Another request for the same token can be the one that used it up.
                _ => Err(Unavailable(
                    "a renewal was refused while another request for it has no answer",
                )),
            },
            Err(why) => {
                self.answered(&key);
                Err(why)
            }
        };
        self.tell(&key, outcome);
    }

    /// Counts one request of a renewal as answered. Returns how many still have no answer.
    fn answered(&self, key: &[u8]) -> usize {
        self.renewals().get_mut(key).map_or(0, |renewal| {
            renewal.unanswered = renewal.unanswered.saturating_sub(1);
            renewal.unanswered
        })
    }

    /// Tells the waiting requests how a renewal turned out, once it is settled or no request of
    /// it is left. Then it is forgotten.
    fn tell(&self, key: &[u8], outcome: Result<(), Unavailable>) {
        let mut renewals = self.renewals();
        let Some(renewal) = renewals.get(key) else {
            return;
        };
        let over = renewal.unanswered == 0;
        if over || outcome.is_ok() {
            renewal.outcome.send_replace(Some(outcome));
        }
        if over {
            renewals.remove(key);
        }
    }

    /// What renewing `session` takes, when it is still to be renewed.
    async fn due(&self, session: &[u8]) -> Result<Option<Due>, Unavailable> {
        let (_turn, mut connection) = self.connect().await?;
        let due = session::due(&mut connection, session).await?;
        let _ = connection.close().await;
        Ok(due)
    }

    async fn store(&self, session: &[u8], renewed: &Renewed) -> Result<(), Unavailable> {
        let (_turn, mut connection) = self.connect().await?;
        session::renew(&mut connection, session, renewed).await?;
        let _ = connection.close().await;
        Ok(())
    }

    /// The identity provider refused `token`. That ends the session, unless the session has
    /// newer tokens by now.
    async fn refused(&self, session: &[u8], token: &str) -> Result<(), Unavailable> {
        match self.due(session).await? {
            Some(due) if due.refresh_token.as_deref() == Some(token) => {
                self.cannot_renew(session).await
            }
            _ => Ok(()),
        }
    }

    async fn cannot_renew(&self, session: &[u8]) -> Result<(), Unavailable> {
        tracing::info!("a session ends: it cannot be renewed");
        self.end_session(session, End::RefreshRefused).await
    }

    async fn end_session(&self, session: &[u8], why: End) -> Result<(), Unavailable> {
        let (_turn, mut connection) = self.connect().await?;
        session::end(&mut connection, session, why).await?;
        let _ = connection.close().await;
        Ok(())
    }

    /// New tokens for `token`, or why there are none. The request is made here because the sign
    /// in library does not tell the status of an answer.
    async fn refresh(&self, token: &str, subject: &str) -> Result<Refreshed, Unavailable> {
        const NOT_RENEWED: Unavailable =
            Unavailable("the identity provider did not renew a session");
        let client = timeout(RENEWAL_LIMIT, self.oidc()).await;
        let client = client.unwrap_or(Err(NOT_RENEWED))?;
        let form = form_urlencoded::Serializer::new(String::new())
            .append_pair("grant_type", "refresh_token")
            .append_pair("refresh_token", token)
            .append_pair("client_id", CLIENT_ID)
            .append_pair("client_secret", &self.client_secret()?)
            .finish();
        let address = client.token_uri().ok_or(NOT_RENEWED)?.as_str();
        let request = axum::http::Request::post(address)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(header::ACCEPT, "application/json")
            .body(form.into_bytes())
            .map_err(|_| NOT_RENEWED)?;
        let sent = Instant::now();
        let answer = timeout(ANSWER_WAIT, self.direct()?.send(request)).await;
        let answer = answer.map_err(|_| NOT_RENEWED)??;
        match answer.status() {
            StatusCode::OK => {}
            // A clear "no" to this token (RFC 6749, 5.2).
            StatusCode::BAD_REQUEST => return Ok(Refreshed::Refused),
            // Anything else, such as a server error, "too many requests" or a secret of the
            // client that it does not take, can be put right.
            _ => return Err(NOT_RENEWED),
        }
        // The error is left out of the log: it can quote the answer.
        let answer: TokenAnswer = serde_json::from_slice(answer.body()).map_err(|_| NOT_RENEWED)?;
        let Some(id_token) = answer.id_token else {
            return Ok(Refreshed::NoMfa);
        };
        if unreadable(&id_token) {
            return Ok(Refreshed::NoMfa);
        }
        let verifier = client
            .id_token_verifier()
            .set_allowed_algs([CoreJwsSigningAlgorithm::EdDsa]);
        // A renewal has no nonce of its own.
        let claims = claims(&id_token, &verifier, |_: Option<&Nonce>| Ok(()))?;
        if claims.subject().as_str() != subject {
            return Ok(Refreshed::Refused);
        }
        if !with_mfa(&claims) && self.security_settings().await?.mfa_required {
            return Ok(Refreshed::NoMfa);
        }
        // The access token's time runs from when it was made, which a late answer is long after.
        let renew_after = renew_after(answer.expires_in.map(Duration::from_secs));
        Ok(Refreshed::Tokens(Renewed {
            access_token: answer.access_token,
            id_token: Some(id_token),
            refresh_token: answer.refresh_token,
            renew_after: renew_after.saturating_sub(sent.elapsed()),
        }))
    }

    /// The account at the identity provider, when it still has it and it is enabled.
    pub async fn account(&self, subject: &str) -> Result<Option<Value>, Unavailable> {
        if !plain(subject) {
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
    pub fn accounts(&self) -> Result<Accounts, Unavailable> {
        let key = identity_setup::key(&self.identity()?.join("keys/dusk"))
            .map_err(|_| Unavailable("the key of the identity provider cannot be read"))?;
        let provider = Provider::new(self.identity_provider.clone());
        Ok(Accounts { provider, key })
    }

    /// Makes an invited person active who did not join yet, once the identity provider shows a
    /// passkey of the account. While MFA is off, the sign in with a password is enough.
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
        if passkeys == 0 && security_settings::read(connection).await?.mfa_required {
            return Ok(());
        }
        Ok(invite::join(connection, issuer, email, subject, passkeys).await?)
    }

    /// Where the identity provider listens for this server.
    pub fn identity_provider(&self) -> Authority {
        self.identity_provider.clone()
    }

    async fn security_settings(&self) -> Result<SecuritySettings, Unavailable> {
        let (_turn, mut connection) = self.connect().await?;
        let settings = security_settings::read(&mut connection).await?;
        let _ = connection.close().await;
        Ok(settings)
    }

    /// The folder of the image's identity provider, with the keys.
    pub fn identity(&self) -> Result<&PathBuf, Unavailable> {
        self.identity
            .as_ref()
            .ok_or(Unavailable("there is no folder of the identity provider"))
    }

    pub fn direct(&self) -> Result<Direct, Unavailable> {
        Ok(Direct {
            client: self.client.clone(),
            identity_provider: self.identity_provider.clone(),
            public_url: self.public_url()?.to_string(),
        })
    }

    pub fn public_url(&self) -> Result<&str, Unavailable> {
        self.public_url
            .as_deref()
            .ok_or(Unavailable("DUSK_PUBLIC_URL is not set"))
    }

    /// The secret of Dusk's own client at the identity provider.
    pub fn client_secret(&self) -> Result<String, Unavailable> {
        let secret = fs::read_to_string(self.identity()?.join("keys/dusk-client"))
            .map_err(|_| Unavailable("the secret of Dusk's client cannot be read"))?;
        Ok(secret.trim().to_string())
    }

    /// Dusk as a client of the identity provider, with what the provider says about itself now.
    async fn oidc(&self) -> Result<OidcClient, Unavailable> {
        let public_url = self.public_url()?;
        let secret = self.client_secret()?;
        let issuer = IssuerUrl::new(format!("{public_url}/auth/v1/"))
            .map_err(|_| Unavailable("DUSK_PUBLIC_URL is not a web address"))?;
        let redirect = RedirectUrl::new(format!("{public_url}/api/sign-in/callback"))
            .map_err(|_| Unavailable("DUSK_PUBLIC_URL is not a web address"))?;
        let http = self.direct()?.http();
        let metadata = CoreProviderMetadata::discover_async(issuer, &http)
            .await
            .map_err(|_| Unavailable("the identity provider did not say how to sign in"))?;
        let secret = ClientSecret::new(secret);
        let id = ClientId::new(CLIENT_ID.to_string());
        Ok(
            CoreClient::from_provider_metadata(metadata, id, Some(secret))
                .set_redirect_uri(redirect),
        )
    }

    /// Whether a sign in may give a session now that MFA is required: the claims say MFA, and it
    /// did not begin while MFA was off. The identity provider fills `amr` from the account as it
    /// is when the code is exchanged, so the claims alone can tell too much of such a sign in.
    fn with_required_mfa(
        &self,
        claims: &SessionClaims,
        attempt: &Attempt,
        settings: SecuritySettings,
    ) -> Result<bool, Unavailable> {
        if !with_mfa(claims) {
            return Ok(false);
        }
        let Some(since) = settings.mfa_since else {
            return Ok(true);
        };
        let began = started(&self.client_secret()?, &attempt.state, &attempt.nonce);
        Ok(began.is_some_and(|began| i64::try_from(began).is_ok_and(|began| began >= since)))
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
            .set_pkce_verifier(PkceCodeVerifier::new(attempt.verifier.clone()))
            .request_async(&http)
            .await;
        let answer = match exchange {
            Ok(answer) => answer,
            // The library reads the ID token with the answer, so an unreadable one fails here.
            Err(RequestTokenError::Parse(_, answer)) if has_unreadable_id_token(&answer) => {
                return Ok(Err(refused_without_mfa()));
            }
            // The error is left out of the log: it can quote the answer.
            Err(_) => {
                return Err(Unavailable(
                    "the identity provider gave no tokens for a code",
                ))
            }
        };
        let id_token = answer
            .id_token()
            .ok_or(Unavailable("the identity provider gave no identity token"))?
            .to_string();
        let verifier = client
            .id_token_verifier()
            .set_allowed_algs([CoreJwsSigningAlgorithm::EdDsa]);
        let claims = claims(&id_token, &verifier, &Nonce::new(attempt.nonce.clone()))?;
        // Before anything is recorded, a joining person included.
        let settings = self.security_settings().await?;
        if settings.mfa_required && !self.with_required_mfa(&claims, &attempt, settings)? {
            return Ok(Err(refused_without_mfa()));
        }
        let methods = claims.auth_method_refs().into_iter().flatten();
        let methods: Vec<String> = methods.map(|method| method.to_string()).collect();
        let subject = claims.subject().as_str();
        let with_passkey = self.used_passkey(subject, &methods, &attempt).await?;
        let signed_in = SignedIn {
            access_token: answer.access_token().secret().clone(),
            refresh_token: answer.refresh_token().map(|token| token.secret().clone()),
            renew_after: renew_after(answer.expires_in()),
            methods,
            with_passkey,
            provider_session: claims.additional_claims().sid.clone(),
            id_token,
        };
        let (_turn, mut connection) = self.connect().await?;
        let issuer = claims.issuer().as_str();
        let mut session = session::create(&mut connection, issuer, subject, &signed_in).await?;
        // An invited person is not a person yet at the first sign in, unless `dusk invite` saw
        // the passkey. Looked again even when nothing was joined here: the command can have done
        // it just now.
        if session == Err(Refusal::Revoked) {
            self.join(&mut connection, issuer, subject).await?;
            session = session::create(&mut connection, issuer, subject, &signed_in).await?;
        }
        let _ = connection.close().await;
        Ok(session)
    }
}

/// Whether the account's identifier can be a part of an address.
fn plain(subject: &str) -> bool {
    !subject.is_empty() && subject.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Whether `path` is a path of Dusk itself, to go back to after a sign in: never an address of
/// another website.
fn own_path(path: &str) -> bool {
    // Visible ASCII, which is what a browser's address holds. No tab or line end, which it drops,
    // and no backslash, which it reads as a slash: both could make `//`, another website.
    let kept = |c: char| c.is_ascii_graphic() && c != '\\';
    path.starts_with('/') && !path.starts_with("//") && path.len() <= 512 && path.chars().all(kept)
}

/// Now, in seconds since 1970.
fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs()
}

/// HMAC-SHA256 (RFC 2104).
fn hmac(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0; 64];
    if key.len() > block.len() {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let inner = Sha256::new()
        .chain_update(block.map(|byte| byte ^ 0x36))
        .chain_update(message)
        .finalize();
    Sha256::new()
        .chain_update(block.map(|byte| byte ^ 0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

/// The nonce of the sign in with `state` that began at `started`. Only this server can make it,
/// so the ID token says when its sign in began, whatever the browser did with it.
fn nonce_of(secret: &str, state: &str, started: u64) -> String {
    let mac = hmac(secret.as_bytes(), format!("{state}.{started}").as_bytes());
    format!("{started}-{}", session::hex(&mac))
}

/// When the sign in with `state` began, when `nonce` is the one this server made for it.
fn started(secret: &str, state: &str, nonce: &str) -> Option<u64> {
    let started = nonce.split_once('-')?.0.parse().ok()?;
    (nonce_of(secret, state, started) == nonce).then_some(started)
}

/// The claims of `id_token`, when it is one of the identity provider for Dusk.
fn claims(
    id_token: &str,
    verifier: &IdTokenVerifier<'_, openidconnect::core::CoreJsonWebKey>,
    nonce: impl NonceVerifier,
) -> Result<SessionClaims, Unavailable> {
    const REFUSED: Unavailable = Unavailable("the identity token was not accepted");
    let id_token: SessionIdToken = id_token.parse().map_err(|_| REFUSED)?;
    id_token.into_claims(verifier, nonce).map_err(|_| REFUSED)
}

/// Whether the claims say that the person used MFA. A missing claim does not say so.
fn with_mfa(claims: &SessionClaims) -> bool {
    let mut methods = claims.auth_method_refs().into_iter().flatten();
    methods.any(|method| method.as_str() == "mfa")
}

/// Whether `id_token` cannot be read, such as one whose `amr` is not a list of texts. It then
/// says nothing of MFA.
fn unreadable(id_token: &str) -> bool {
    id_token.parse::<SessionIdToken>().is_err()
}

/// Whether the answer of the token endpoint holds an ID token that cannot be read.
fn has_unreadable_id_token(answer: &[u8]) -> bool {
    let answer = serde_json::from_slice::<TokenAnswer>(answer).ok();
    let id_token = answer.and_then(|answer| answer.id_token);
    id_token.is_some_and(|id_token| unreadable(&id_token))
}

fn refused_without_mfa() -> Refusal {
    tracing::info!("sign in: refused, the identity provider names no MFA");
    Refusal::Revoked
}

/// How long until a session is due, whose access token expires `lifetime` from now: before it
/// expires. An unknown lifetime is renewed at once.
fn renew_after(lifetime: Option<Duration>) -> Duration {
    let lifetime = lifetime.unwrap_or_default();
    lifetime.saturating_sub(RENEWAL_LEAD).max(lifetime / 2)
}

/// What one sign in has to come back with, as the sign in cookie holds it.
struct Attempt {
    state: String,
    nonce: String,
    verifier: String,
    /// The page to go back to. `None`: the start page.
    back: Option<String>,
}

impl Attempt {
    /// The first parts have no dot, so a dot separates them. The page, which can, comes last.
    fn cookie_value(&self) -> String {
        let value = format!("{}.{}.{}", self.state, self.nonce, self.verifier);
        match &self.back {
            Some(back) => format!("{value}.{back}"),
            None => value,
        }
    }

    fn from_cookie_value(value: &str) -> Option<Self> {
        let mut parts = value.splitn(4, '.').map(str::to_string);
        Some(Self {
            state: parts.next()?,
            nonce: parts.next()?,
            verifier: parts.next()?,
            back: parts.next().filter(|back| own_path(back)),
        })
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
pub fn removal(name: &'static str) -> Cookie<'static> {
    let mut removal = cookie(name, String::new());
    removal.set_max_age(time::Duration::ZERO);
    removal
}

/// Not stored by anything on the way: it is for this browser only.
pub fn private(answer: impl IntoResponse) -> Response {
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
async fn who(State(guard): State<Guard>, jar: CookieJar) -> Result<Response, Response> {
    let person = guard.sign_in.signed_in(&jar).await?;
    let capabilities = guard.capabilities(person.id).await?;
    // The person's own language is theirs to see with `view`, as it is to choose.
    let language = person.language.filter(|_| capabilities.contains(&"view"));
    Ok(private(Json(json!({
        "id": person.id,
        "email": person.email,
        "language": language,
        "capabilities": capabilities,
    }))))
}

/// What a sign in is asked with.
#[derive(Deserialize)]
struct Begin {
    /// Set by a person who is to sign in again: the path of the page to go back to.
    again: Option<String>,
}

/// `GET /api/sign-in`: to the identity provider. With `again=<path>` it is asked to have the
/// person sign in anew, and the browser comes back to that page.
async fn start(
    State(sign_in): State<Arc<SignIn>>,
    Query(begin): Query<Begin>,
    jar: CookieJar,
) -> Response {
    // The identity provider's session of a person who signed out must not let this browser in.
    // What fails here is done again later.
    let _ = timeout(SIGN_OUT_WAIT, sign_out::finish_pending(&sign_in)).await;
    let client = timeout(LIMIT, sign_in.oidc()).await;
    let client = match client.unwrap_or(Err(Unavailable("it took too long"))) {
        Ok(client) => client,
        Err(why) => return cannot_sign_in(why.0),
    };
    let secret = match sign_in.client_secret() {
        Ok(secret) => secret,
        Err(why) => return cannot_sign_in(why.0),
    };
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let state = CsrfToken::new_random();
    let nonce = Nonce::new(nonce_of(&secret, state.secret(), now()));
    let mut request = client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            || state,
            || nonce,
        )
        .add_scope(Scope::new("email".to_string()))
        .set_pkce_challenge(challenge);
    if begin.again.is_some() {
        request = request.add_prompt(CoreAuthPrompt::Login);
    }
    let (address, state, nonce) = request.url();
    let attempt = Attempt {
        state: state.secret().clone(),
        nonce: nonce.secret().clone(),
        verifier: verifier.secret().clone(),
        back: begin.again.filter(|path| own_path(path)),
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

/// `GET /api/sign-in/callback`: back from the identity provider. Ends with a session at the start
/// page, or at the page where the person was asked to sign in again; or at a page without one.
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
    let back = attempt.back.clone();
    let completed = timeout(LIMIT, sign_in.complete(code, attempt)).await;
    match completed.unwrap_or(Err(Unavailable("it took too long"))) {
        Ok(Ok(value)) => {
            let jar = jar.add(cookie(SESSION_COOKIE, value));
            private((jar, Redirect::to(back.as_deref().unwrap_or("/"))))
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
