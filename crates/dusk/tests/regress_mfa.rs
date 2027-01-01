//! Only a session with MFA is accepted, at sign in and at every renewal.

mod common;

use deployment::{Database, Deployment, Dusk, EMAIL};
use rauthy::{Browser, Rauthy};
use serde_json::{json, Value};

mod deployment {
    //! Dusk with a PostgreSQL of its own and one active person linked to an account. The identity
    //! provider of `Deployment` is a stand-in, which puts into its signed ID tokens the claims that
    //! a test asks for.

    use std::{
        fs,
        net::{SocketAddr, TcpListener},
        path::{Path, PathBuf},
        process::{Child, Command, Stdio},
        sync::{Arc, Mutex},
        time::{Duration, Instant, SystemTime},
    };

    use axum::{
        extract::State,
        http::{header, StatusCode},
        response::{IntoResponse, Response},
        routing::{get, post},
        Json, Router,
    };
    use openidconnect::{
        core::{CoreEdDsaPrivateSigningKey, CoreJwsSigningAlgorithm},
        JsonWebKeyId, PrivateSigningKey,
    };
    use serde_json::{json, Value};
    use sqlx::{Connection, PgConnection};

    pub const WAIT: Duration = Duration::from_secs(60);
    /// For one request of those that are repeated until the answer is there.
    pub const REQUEST: Duration = Duration::from_secs(5);
    const PUBLIC_URL: &str = "https://dusk.example.test";
    const SUBJECT: &str = "person1";
    pub const EMAIL: &str = "first@example.test";

    pub const STANDARD: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    const FOR_ADDRESSES: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

    /// Base64 without padding.
    pub fn base64(bytes: &[u8], alphabet: &[u8; 64]) -> String {
        let mut text = String::new();
        for part in bytes.chunks(3) {
            let bits = (0..3).fold(0, |bits, i| {
                bits << 8 | usize::from(part.get(i).copied().unwrap_or(0))
            });
            for i in 0..=part.len() {
                text.push(char::from(alphabet[bits >> (18 - 6 * i) & 63]));
            }
        }
        text
    }

    /// What the stand-in answers with from now on.
    struct Answers {
        claims: Value,
        renewal_status: StatusCode,
        /// The one refresh token that it still takes.
        refresh_token: String,
        renewals: usize,
    }

    struct Provider {
        key: CoreEdDsaPrivateSigningKey,
        answers: Mutex<Answers>,
    }

    impl Provider {
        fn new() -> Self {
            // An Ed25519 key in PKCS #8: what such a file starts with, then 32 random bytes.
            let mut file =
                b"\x30\x2e\x02\x01\x00\x30\x05\x06\x03\x2b\x65\x70\x04\x22\x04\x20".to_vec();
            file.extend(rand::random::<[u8; 32]>());
            // 48 bytes, so no padding is missing.
            let label = "PRIVATE KEY";
            let text = base64(&file, STANDARD);
            let pem = format!("-----BEGIN {label}-----\n{text}\n-----END {label}-----\n");
            let id = JsonWebKeyId::new("key1".to_string());
            Self {
                key: CoreEdDsaPrivateSigningKey::from_ed25519_pem(&pem, Some(id)).unwrap(),
                answers: Mutex::new(Answers {
                    claims: json!({}),
                    renewal_status: StatusCode::OK,
                    refresh_token: String::new(),
                    renewals: 0,
                }),
            }
        }

        fn id_token(&self, claims: &Value, nonce: Option<&str>) -> String {
            let now = SystemTime::UNIX_EPOCH.elapsed().unwrap().as_secs();
            let mut all = json!({
                "iss": format!("{PUBLIC_URL}/auth/v1/"), "aud": "dusk", "azp": "dusk",
                "sub": SUBJECT, "sid": "session1", "iat": now, "exp": now + 1800,
            });
            let fields = all.as_object_mut().unwrap();
            if let Some(nonce) = nonce {
                fields.insert("nonce".into(), nonce.into());
            }
            fields.extend(claims.as_object().unwrap().clone());
            let part = |part: &Value| base64(part.to_string().as_bytes(), FOR_ADDRESSES);
            let header = json!({ "alg": "EdDSA", "typ": "JWT", "kid": "key1" });
            let signed = format!("{}.{}", part(&header), part(&all));
            let algorithm = CoreJwsSigningAlgorithm::EdDsa;
            let signature = self.key.sign(&algorithm, signed.as_bytes()).unwrap();
            format!("{signed}.{}", base64(&signature, FOR_ADDRESSES))
        }
    }

    async fn about() -> Json<Value> {
        let address = |path: &str| format!("{PUBLIC_URL}/auth/v1/{path}");
        Json(json!({
            "issuer": address(""),
            "authorization_endpoint": address("oidc/authorize"),
            "token_endpoint": address("oidc/token"),
            "jwks_uri": address("oidc/certs"),
            "response_types_supported": ["code"],
            "subject_types_supported": ["public"],
            "id_token_signing_alg_values_supported": ["EdDSA"],
        }))
    }

    async fn keys(State(provider): State<Arc<Provider>>) -> Json<Value> {
        Json(json!({ "keys": [provider.key.as_verification_key()] }))
    }

    async fn tokens(State(provider): State<Arc<Provider>>, form: String) -> Response {
        let form: Vec<(String, String)> = url::form_urlencoded::parse(form.as_bytes())
            .into_owned()
            .collect();
        let field = |name: &str| {
            let found = form.iter().find(|(field, _)| field == name);
            found.map_or("", |(_, value)| value.as_str())
        };
        let mut answers = provider.answers.lock().unwrap();
        let renewal = field("grant_type") == "refresh_token";
        if renewal {
            answers.renewals += 1;
            if answers.renewal_status != StatusCode::OK {
                return answers.renewal_status.into_response();
            }
            if field("refresh_token") != answers.refresh_token {
                return StatusCode::BAD_REQUEST.into_response();
            }
        }
        answers.refresh_token = format!("refresh{}", rand::random::<u64>());
        let mut answer = json!({
            "access_token": format!("access{}", rand::random::<u64>()),
            "refresh_token": answers.refresh_token,
            "token_type": "Bearer",
            "expires_in": 1800,
        });
        if !answers.claims.is_null() {
            // The code of a sign in is its nonce.
            let nonce = (!renewal).then(|| field("code"));
            answer["id_token"] = provider.id_token(&answers.claims, nonce).into();
        }
        Json(answer).into_response()
    }

    pub fn free_address() -> SocketAddr {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        free.local_addr().unwrap()
    }

    /// A folder for Dusk's data, with what it needs to ask the identity provider: the API key, as
    /// `<name>$<value>`, and the secret of its client.
    pub fn data_folder(api_key: &str, client_secret: &str) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        let keys = folder.path().join("identity/keys");
        fs::create_dir_all(&keys).unwrap();
        fs::write(keys.join("dusk"), api_key).unwrap();
        fs::write(keys.join("dusk-client"), client_secret).unwrap();
        folder
    }

    /// A program of PostgreSQL: where Debian puts those of version 17, or else on the PATH.
    fn postgres_program(name: &str) -> Command {
        let debian = Path::new("/usr/lib/postgresql/17/bin").join(name);
        Command::new(if debian.is_file() {
            debian
        } else {
            name.into()
        })
    }

    /// A PostgreSQL server of its own.
    pub struct Database {
        url: String,
        data: PathBuf,
        server: Child,
    }

    impl Drop for Database {
        fn drop(&mut self) {
            // A fast shutdown, so that no shared memory is left behind.
            let stopped = postgres_program("pg_ctl")
                .args(["stop", "-m", "fast", "-D"])
                .arg(&self.data)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if !stopped.is_ok_and(|status| status.success()) {
                let _ = self.server.kill();
            }
            let _ = self.server.wait();
        }
    }

    impl Database {
        /// Starts one with its data in `folder` and waits until it answers.
        pub async fn start(folder: &Path) -> Self {
            let data = folder.join("postgres");
            let made = postgres_program("initdb")
                .arg("-D")
                .arg(&data)
                .args(["--username=postgres", "--auth=trust", "--encoding=UTF8"])
                .args(["--locale=C", "--no-sync"])
                .output()
                .expect("this test needs PostgreSQL 17: initdb runs");
            assert!(made.status.success(), "{made:?}");
            let log = folder.join("postgres.log");
            let read = || fs::read_to_string(&log).unwrap_or_default();
            // Another program can take a free port first, and the one it was for then ends.
            for _ in 0..5 {
                let port = free_address().port();
                let server = postgres_program("postgres")
                    .arg("-D")
                    .arg(&data)
                    .args(["-p", &port.to_string(), "-c", "listen_addresses=127.0.0.1"])
                    .args(["-c", "unix_socket_directories=", "-c", "fsync=off"])
                    .stdout(Stdio::null())
                    .stderr(fs::File::create(&log).unwrap())
                    .spawn()
                    .unwrap();
                let mut database = Self {
                    url: format!("postgres://postgres@127.0.0.1:{port}/postgres"),
                    data: data.clone(),
                    server,
                };
                let start = Instant::now();
                loop {
                    // Its own log first: another PostgreSQL that took the port would answer too.
                    if read().contains("ready to accept connections")
                        && PgConnection::connect(&database.url).await.is_ok()
                    {
                        return database;
                    }
                    let ended = database.server.try_wait().unwrap();
                    if ended.is_some() && read().contains("could not create any TCP/IP sockets") {
                        break;
                    }
                    assert!(
                        ended.is_none() && start.elapsed() < WAIT,
                        "PostgreSQL does not answer: {}",
                        read()
                    );
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
            panic!("PostgreSQL did not start: each of 5 free ports was taken");
        }

        pub async fn connect(&self) -> PgConnection {
            PgConnection::connect(&self.url).await.unwrap()
        }

        /// Makes an active person with the account `subject` of `issuer`. Dusk has made the
        /// tables by then.
        pub async fn link(&self, issuer: &str, subject: &str) {
            sqlx::query(
                "WITH new AS (INSERT INTO person (email, status) VALUES ($1, 'active') \
                 RETURNING id) \
                 INSERT INTO person_identity (issuer, subject, person_id) \
                 SELECT $2, $3, id FROM new",
            )
            .bind(EMAIL)
            .bind(issuer)
            .bind(subject)
            .execute(&mut self.connect().await)
            .await
            .unwrap();
        }

        /// Makes every session due for renewal, as docs/sign-in.md does.
        pub async fn make_due(&self) {
            sqlx::query("UPDATE session SET renew_at = now() WHERE ended_at IS NULL")
                .execute(&mut self.connect().await)
                .await
                .unwrap();
        }

        /// How many sessions have not ended.
        pub async fn active_sessions(&self) -> i64 {
            sqlx::query_scalar("SELECT count(*) FROM session WHERE ended_at IS NULL")
                .fetch_one(&mut self.connect().await)
                .await
                .unwrap()
        }
    }

    /// An answer of Dusk: its status, its `Location` and its body.
    pub struct Answer {
        pub status: u16,
        pub location: String,
        pub body: Value,
    }

    /// A running Dusk server.
    pub struct Dusk {
        _server: crate::common::Server,
        address: SocketAddr,
    }

    impl Dusk {
        /// Starts one and waits until it is ready.
        pub async fn start(
            folder: &Path,
            database: &Database,
            identity_provider: &str,
            public_url: &str,
        ) -> Self {
            let (address, server) = crate::common::start("127.0.0.1", WAIT, None, |listen| {
                let mut command = Command::new(env!("CARGO_BIN_EXE_dusk"));
                command
                    .args(["--listen", &listen.to_string(), "--database", &database.url])
                    .args(["--identity-provider", identity_provider])
                    .env("DUSK_PUBLIC_URL", public_url)
                    .env("DUSK_DATA_DIR", folder)
                    .env("DUSK_DEFAULT_LANGUAGE", "en")
                    .env_remove("DUSK_LOG_LEVEL");
                command
            });
            let dusk = Self {
                _server: server,
                address,
            };
            let client = reqwest::Client::builder().timeout(REQUEST).build().unwrap();
            let start = Instant::now();
            loop {
                let ready = client.get(format!("http://{address}/ready")).send().await;
                if ready.is_ok_and(|ready| ready.status() == 200) {
                    return dusk;
                }
                assert!(start.elapsed() < WAIT, "Dusk is not ready");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }

        /// Asks for `path` with the cookies `cookies` and the headers `headers`. Also returns the
        /// cookies that the answer sets, each as `name=value`.
        pub async fn get(
            &self,
            path: &str,
            cookies: &str,
            headers: &[(&str, &str)],
        ) -> (Answer, Vec<String>) {
            let client = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(WAIT)
                .build()
                .unwrap();
            let mut request = client
                .get(format!("http://{}{path}", self.address))
                .header(header::COOKIE, cookies);
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            let answer = request.send().await.unwrap();
            let texts = |name| {
                let values = answer.headers().get_all(name).into_iter();
                values.map(|value| value.to_str().unwrap().to_string())
            };
            let location = texts(header::LOCATION).next().unwrap_or_default();
            let set = texts(header::SET_COOKIE)
                .map(|cookie| cookie.split(';').next().unwrap().to_string())
                .collect();
            let status = answer.status().as_u16();
            let body = answer.json().await.unwrap_or_default();
            let answer = Answer {
                status,
                location,
                body,
            };
            (answer, set)
        }

        /// Begins a sign in: the address at the identity provider and the cookies of the browser.
        pub async fn begin_sign_in(
            &self,
            query: &str,
            cookies: &str,
            headers: &[(&str, &str)],
        ) -> (url::Url, String) {
            let path = format!("/api/sign-in{query}");
            let (start, set) = self.get(&path, cookies, headers).await;
            let address =
                url::Url::parse(&start.location).expect("the way to the identity provider");
            (address, set.join("; "))
        }

        /// Comes back to `callback`, a path with its query. Returns how the sign in ended, and the
        /// session cookie as `name=value` when it gave one.
        pub async fn finish_sign_in(
            &self,
            callback: &str,
            cookies: &str,
            headers: &[(&str, &str)],
        ) -> (Answer, Option<String>) {
            let (end, set) = self.get(callback, cookies, headers).await;
            let session = set.into_iter().find(|cookie| {
                let value = cookie.strip_prefix("__Host-dusk_session=");
                value.is_some_and(|value| !value.is_empty())
            });
            (end, session)
        }

        /// What `GET /api/session` answers for the session cookie `session`.
        pub async fn session(&self, session: &str) -> Answer {
            self.get("/api/session", session, &[]).await.0
        }
    }

    /// Dropped in this order: Dusk, its database, their folder.
    pub struct Deployment {
        provider: Arc<Provider>,
        pub dusk: Dusk,
        pub database: Database,
        _folder: tempfile::TempDir,
    }

    impl Deployment {
        /// Starts one and waits until it is ready.
        pub async fn start() -> Self {
            let folder = data_folder("dusk$key", "secret");
            let provider = Arc::new(Provider::new());
            let account = json!({ "id": SUBJECT, "email": EMAIL, "enabled": true });
            let app = Router::new()
                .route("/auth/v1/.well-known/openid-configuration", get(about))
                .route("/auth/v1/oidc/certs", get(keys))
                .route("/auth/v1/oidc/token", post(tokens))
                .route("/auth/v1/health", get(|| async { "{}" }))
                .route(
                    &format!("/auth/v1/users/{SUBJECT}/webauthn"),
                    get(|| async { Json(json!([])) }),
                )
                .route(
                    &format!("/auth/v1/users/{SUBJECT}"),
                    get(|| async { Json(account) }),
                )
                .with_state(Arc::clone(&provider));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let provider_address = listener.local_addr().unwrap().to_string();
            tokio::spawn(async move { axum::serve(listener, app).await });

            let database = Database::start(folder.path()).await;
            let dusk = Dusk::start(folder.path(), &database, &provider_address, PUBLIC_URL).await;
            database
                .link(&format!("{PUBLIC_URL}/auth/v1/"), SUBJECT)
                .await;
            Self {
                provider,
                dusk,
                database,
                _folder: folder,
            }
        }

        /// From now on the ID tokens hold `claims`, such as `{"amr": ["mfa"]}`, next to those that
        /// each one has. With `null` the identity provider gives no ID token.
        pub fn claims(&self, claims: Value) {
            self.provider.answers.lock().unwrap().claims = claims;
        }

        /// From now on the identity provider answers a renewal with this status. Tokens come with 200.
        pub fn renewal_status(&self, status: u16) {
            self.provider.answers.lock().unwrap().renewal_status =
                StatusCode::from_u16(status).unwrap();
        }

        /// How many renewals the identity provider was asked for.
        pub fn renewals(&self) -> usize {
            self.provider.answers.lock().unwrap().renewals
        }

        /// Signs in with a browser of its own. Returns how the sign in ended, and the session cookie
        /// as `name=value` when it gave one.
        pub async fn sign_in(&self) -> (Answer, Option<String>) {
            self.sign_in_sending("", "", &[]).await
        }

        /// A sign in whose two requests also have `query` (empty, or from `&` on), the cookie
        /// `cookie` and the headers `headers`.
        pub async fn sign_in_sending(
            &self,
            query: &str,
            cookie: &str,
            headers: &[(&str, &str)],
        ) -> (Answer, Option<String>) {
            let first = query.replacen('&', "?", 1);
            let (address, cookies) = self.dusk.begin_sign_in(&first, cookie, headers).await;
            let sent = |name: &str| {
                let found = address.query_pairs().find(|(field, _)| field == name);
                found.unwrap().1.into_owned()
            };
            let callback = format!(
                "/api/sign-in/callback?code={}&state={}{query}",
                sent("nonce"),
                sent("state")
            );
            let cookies = format!("{cookies}; {cookie}");
            self.dusk.finish_sign_in(&callback, &cookies, headers).await
        }
    }
}

mod rauthy {
    //! The identity provider of the image, with headless Chrome as the browsers of a person.

    use std::{
        env,
        fs::{self, File},
        io::{self, BufRead, BufReader, Write},
        net::{TcpListener, TcpStream},
        path::PathBuf,
        process::{Child, Command},
        sync::{Arc, Mutex},
        thread,
        time::{Duration, Instant},
    };

    use chromiumoxide::{
        cdp::browser_protocol::{
            network::EventRequestWillBeSent,
            web_authn::{
                AddVirtualAuthenticatorParams, AuthenticatorProtocol, AuthenticatorTransport,
                EnableParams, VirtualAuthenticatorOptions,
            },
        },
        BrowserConfig, Element, Page,
    };
    use futures::StreamExt;
    use openidconnect::{
        core::{CoreIdToken, CoreIdTokenVerifier},
        Nonce,
    };
    use serde_json::{json, Value};

    use super::deployment::{base64, free_address, REQUEST, STANDARD, WAIT};

    /// The verifier and the challenge of RFC 7636, appendix B.
    const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

    /// Enrols a passkey for the account that the browser is signed in to, as the account page of
    /// the identity provider does.
    const ENROL: &str = r#"async (password, csrf) => {
        const bytes = (text) => Uint8Array.from(
            atob(text.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));
        const text = (buffer) => btoa(String.fromCharCode(...new Uint8Array(buffer)))
            .replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
        const session = await (await fetch('/auth/v1/oidc/sessioninfo')).json();
        const post = async (path, body) => {
            const answer = await fetch('/auth/v1/users/' + session.user_id + path, {
                method: 'POST',
                headers: { 'content-type': 'application/json', 'x-csrf-token': csrf },
                body: JSON.stringify(body),
            });
            if (!answer.ok) throw new Error(path + ' ' + answer.status + ' ' + await answer.text());
            return answer.text();
        };
        const token = JSON.parse(await post('/mfa_token', { password })).id;
        const start = { passkey_name: 'second', mfa_mod_token_id: token };
        const options = JSON.parse(await post('/webauthn/register/start', start)).publicKey;
        options.challenge = bytes(options.challenge);
        options.user.id = bytes(options.user.id);
        for (const known of options.excludeCredentials || []) known.id = bytes(known.id);
        const made = await navigator.credentials.create({ publicKey: options });
        await post('/webauthn/register/finish', {
            passkey_name: 'second',
            data: {
                id: made.id,
                rawId: text(made.rawId),
                type: made.type,
                extensions: {},
                response: {
                    attestationObject: text(made.response.attestationObject),
                    clientDataJSON: text(made.response.clientDataJSON),
                },
            },
        });
        return true;
    }"#;

    fn secret() -> String {
        (0..4)
            .map(|_| format!("{:016x}", rand::random::<u64>()))
            .collect()
    }

    fn on_path(name: &str) -> PathBuf {
        let path = env::var_os("PATH").unwrap_or_default();
        env::split_paths(&path)
            .map(|folder| folder.join(name))
            .find(|program| program.is_file())
            .unwrap_or_else(|| panic!("this test needs {name} on the PATH"))
    }

    /// Takes one mail and drops it: the identity provider does not start without a mail server.
    fn take_mail(mut stream: TcpStream) -> io::Result<()> {
        let lines = BufReader::new(stream.try_clone()?).lines();
        stream.write_all(b"220 localhost\r\n")?;
        let mut data = false;
        for line in lines {
            let line = line?;
            let answer = if data {
                if line != "." {
                    continue;
                }
                data = false;
                "250 OK"
            } else if line.starts_with("DATA") {
                data = true;
                "354 go on"
            } else if line.starts_with("QUIT") {
                "221 bye"
            } else {
                "250 OK"
            };
            write!(stream, "{answer}\r\n")?;
        }
        Ok(())
    }

    fn mail_server() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                thread::spawn(move || take_mail(stream));
            }
        });
        port
    }

    /// A client of the identity provider, such as image/start.sh makes it.
    fn client(id: &str, secret: &str, redirect_uri: &str, force_mfa: bool) -> Value {
        json!({
            "id": id, "name": id, "secret": { "Plain": secret },
            "redirect_uris": [redirect_uri], "enabled": true,
            "flows_enabled": ["authorization_code", "refresh_token"],
            "access_token_alg": "EdDSA", "id_token_alg": "EdDSA", "auth_code_lifetime": 60,
            "access_token_lifetime": 1800, "scopes": ["openid", "email"],
            "default_scopes": ["openid"], "challenges": ["S256"], "force_mfa": force_mfa,
        })
    }

    /// A running Rauthy with the configuration of the image. It has two clients: `dusk`, which
    /// does not ask for MFA, so that a session without it gets as far as Dusk, and `as-image`,
    /// which asks for it as the image's client does.
    pub struct Rauthy {
        process: Child,
        /// Where it listens for Dusk.
        pub address: String,
        /// Where browsers reach it, with a certificate that it made itself.
        pub public_url: String,
        pub api_key: String,
        pub client_secret: String,
        _folder: tempfile::TempDir,
    }

    impl Drop for Rauthy {
        fn drop(&mut self) {
            let _ = self.process.kill();
            let _ = self.process.wait();
        }
    }

    impl Rauthy {
        /// Starts one and waits until it answers. A test that needs it fails without it.
        pub async fn start() -> Self {
            let mail = mail_server();
            let mut log = String::new();
            // Another program can take a free port first.
            for _ in 0..3 {
                let folder = tempfile::tempdir().unwrap();
                let [http, https, raft, cluster] = [(); 4].map(|()| free_address().port());
                let public_url = format!("https://localhost:{https}");

                let mut config = include_str!("../../../image/rauthy.toml").to_string();
                for (from, to) in [
                    ("127.0.0.1:8100", format!("127.0.0.1:{raft}")),
                    ("127.0.0.1:8200", format!("127.0.0.1:{cluster}")),
                    ("smtp_port = 8025", format!("smtp_port = {mail}")),
                    (
                        "port_http = 8081",
                        format!("port_http = {http}\nport_https = {https}"),
                    ),
                    ("scheme = \"http\"", "scheme = \"http_https\"".to_string()),
                    ("@PUBLIC_AUTHORITY@", format!("localhost:{https}")),
                    ("https://@PUBLIC_HOST@:@PUBLIC_PORT@", public_url.clone()),
                    ("@PUBLIC_HOST@", "localhost".to_string()),
                ] {
                    assert!(config.contains(from), "image/rauthy.toml has no {from}");
                    config = config.replace(from, &to);
                }
                config.push_str("\n[tls]\ngenerate_self_signed = true\n");
                fs::write(folder.path().join("rauthy.toml"), config).unwrap();

                let api_value = secret();
                let client_secret = secret();
                let callback = format!("{public_url}/api/sign-in/callback");
                let keys = json!([{
                    "name": "dusk", "secret": { "Plain": api_value },
                    "access": [
                        { "group": "Users", "access_rights": ["read", "create", "update", "delete"] },
                        { "group": "Sessions", "access_rights": ["read", "delete"] },
                    ],
                }]);
                let clients = json!([
                    client("dusk", &client_secret, &callback, false),
                    client("as-image", &client_secret, &callback, true),
                ]);
                let bootstrap = folder.path().join("bootstrap");
                fs::create_dir(&bootstrap).unwrap();
                fs::write(bootstrap.join("api_keys.json"), keys.to_string()).unwrap();
                fs::write(bootstrap.join("clients.json"), clients.to_string()).unwrap();

                let key = base64(&rand::random::<[u8; 32]>(), STANDARD);
                let output = File::create(folder.path().join("log")).unwrap();
                let process = Command::new("rauthy")
                    .args(["serve", "-c", "rauthy.toml"])
                    .current_dir(folder.path())
                    .env("ENC_KEYS", format!("keytest/{key}="))
                    .env("ENC_KEY_ACTIVE", "keytest")
                    .env("HQL_SECRET_RAFT", secret())
                    .env("HQL_SECRET_API", secret())
                    .env("BOOTSTRAP_ADMIN_PASSWORD_PLAIN", secret())
                    .env("SQLITE_TMPDIR", folder.path())
                    .env("DISABLE_APP_VERSION_CHECK", "true")
                    .env("NO_COLOR", "1")
                    .stdout(output.try_clone().unwrap())
                    .stderr(output)
                    .spawn()
                    .expect("this test needs Rauthy: rauthy is on the PATH");
                let mut rauthy = Self {
                    process,
                    address: format!("127.0.0.1:{http}"),
                    public_url,
                    api_key: format!("dusk${api_value}"),
                    client_secret,
                    _folder: folder,
                };
                let health = format!("http://{}/auth/v1/health", rauthy.address);
                let client = reqwest::Client::builder().timeout(REQUEST).build().unwrap();
                let start = Instant::now();
                while rauthy.process.try_wait().unwrap().is_none() {
                    let answer = client.get(&health).send().await;
                    if answer.is_ok_and(|answer| answer.status() == 200) {
                        return rauthy;
                    }
                    assert!(start.elapsed() < WAIT, "Rauthy does not answer");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                log = fs::read_to_string(rauthy._folder.path().join("log")).unwrap_or_default();
            }
            panic!("Rauthy did not start:\n{log}");
        }

        async fn users(&self, method: reqwest::Method, path: &str, body: &Value) -> Value {
            let address = format!("http://{}/auth/v1/users{path}", self.address);
            let answer = reqwest::Client::new()
                .request(method, address)
                .header("authorization", format!("API-Key {}", self.api_key))
                .json(body)
                .send()
                .await
                .unwrap();
            assert_eq!(answer.status(), 200, "{path}");
            answer.json().await.unwrap()
        }

        /// Makes an account with a password and no passkey. Returns its identifier.
        pub async fn account(&self, email: &str, password: &str) -> String {
            let mut user = json!({
                "email": email, "given_name": "First", "language": "en", "roles": ["user"],
            });
            let made = self.users(reqwest::Method::POST, "", &user).await;
            let id = made["id"].as_str().unwrap().to_string();
            user["enabled"] = true.into();
            user["email_verified"] = true.into();
            user["password"] = password.into();
            self.users(reqwest::Method::PUT, &format!("/{id}"), &user)
                .await;
            id
        }

        pub async fn passkeys(&self, subject: &str) -> usize {
            let path = format!("/{subject}/webauthn");
            let list = self.users(reqwest::Method::GET, &path, &Value::Null).await;
            list.as_array().unwrap().len()
        }

        /// Where a browser asks for a code for the client `client`, to be exchanged by the test.
        pub fn authorize(&self, client: &str) -> url::Url {
            let callback = format!("{}/api/sign-in/callback", self.public_url);
            url::Url::parse_with_params(
                &format!("{}/auth/v1/oidc/authorize", self.public_url),
                [
                    ("client_id", client),
                    ("redirect_uri", &callback),
                    ("response_type", "code"),
                    ("scope", "openid email"),
                    ("state", &secret()),
                    ("nonce", &secret()),
                    ("code_challenge", CHALLENGE),
                    ("code_challenge_method", "S256"),
                ],
            )
            .unwrap()
        }

        /// Exchanges what `grant` holds as the client `dusk`. Returns the `amr` of the ID token
        /// and the refresh token.
        async fn tokens(&self, grant: &[(&str, &str)]) -> (Vec<String>, String) {
            let mut form = vec![
                ("client_id", "dusk"),
                ("client_secret", self.client_secret.as_str()),
            ];
            form.extend_from_slice(grant);
            let answer = reqwest::Client::new()
                .post(format!("http://{}/auth/v1/oidc/token", self.address))
                .form(&form)
                .send()
                .await
                .unwrap();
            assert_eq!(answer.status(), 200, "no tokens");
            let answer: Value = answer.json().await.unwrap();
            let id_token: CoreIdToken = answer["id_token"].as_str().unwrap().parse().unwrap();
            // It came straight from the identity provider, and only its `amr` is looked at.
            let verifier = CoreIdTokenVerifier::new_insecure_without_verification();
            let claims = id_token
                .into_claims(&verifier, |_: Option<&Nonce>| Ok(()))
                .unwrap();
            let methods = claims.auth_method_refs().into_iter().flatten();
            (
                methods.map(|method| method.to_string()).collect(),
                answer["refresh_token"].as_str().unwrap().to_string(),
            )
        }

        /// The tokens for the code in `callback`.
        pub async fn exchange(&self, callback: &url::Url) -> (Vec<String>, String) {
            let code = callback.query_pairs().find(|(name, _)| name == "code");
            let redirect = format!("{}/api/sign-in/callback", self.public_url);
            self.tokens(&[
                ("grant_type", "authorization_code"),
                ("code", &code.unwrap().1),
                ("redirect_uri", &redirect),
                ("code_verifier", VERIFIER),
            ])
            .await
        }

        pub async fn renew(&self, refresh_token: &str) -> (Vec<String>, String) {
            self.tokens(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
            ])
            .await
        }
    }

    /// A browser with cookies of its own.
    pub struct Browser {
        _chrome: chromiumoxide::Browser,
        page: Page,
        /// The address of every request that the browser made.
        requests: Arc<Mutex<Vec<String>>>,
        /// How the address of Dusk's callback begins.
        callback: String,
        /// The token that the sign in page holds against forged requests.
        csrf: String,
        _profile: tempfile::TempDir,
    }

    impl Browser {
        pub async fn open(rauthy: &Rauthy) -> Self {
            let profile = tempfile::tempdir().unwrap();
            let config = BrowserConfig::builder()
                .chrome_executable(on_path("chrome-headless-shell"))
                .no_sandbox()
                .user_data_dir(profile.path())
                .args([
                    "--disable-gpu",
                    "--disable-dev-shm-usage",
                    "--ignore-certificate-errors",
                ])
                .build()
                .unwrap();
            let (chrome, mut handler) = chromiumoxide::Browser::launch(config).await.unwrap();
            tokio::spawn(async move { while handler.next().await.is_some() {} });
            let page = chrome.new_page("about:blank").await.unwrap();
            let mut events = page
                .event_listener::<EventRequestWillBeSent>()
                .await
                .unwrap();
            let requests = Arc::new(Mutex::new(Vec::new()));
            let seen = Arc::clone(&requests);
            tokio::spawn(async move {
                while let Some(event) = events.next().await {
                    seen.lock().unwrap().push(event.request.url.clone());
                }
            });
            Self {
                _chrome: chrome,
                page,
                requests,
                callback: format!("{}/api/sign-in/callback?", rauthy.public_url),
                csrf: String::new(),
                _profile: profile,
            }
        }

        async fn go(&self, address: &url::Url) {
            // Does not wait for the load: the pages that the identity provider sends a browser on
            // to are not there. What counts is the requests that the browser makes.
            let go = format!(
                "setTimeout(() => location.assign({}))",
                json!(address.as_str())
            );
            // While an earlier load replaces the page, it runs no script.
            let start = Instant::now();
            while let Err(error) = self.page.evaluate(go.as_str()).await {
                assert!(start.elapsed() < WAIT, "the browser goes nowhere: {error}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }

        /// Whether `script` gives true in the page.
        async fn is_true(&self, script: &str) -> bool {
            let value = self.page.evaluate(script).await;
            value.is_ok_and(|value| value.value() == Some(&Value::Bool(true)))
        }

        /// How many requests the browser made whose address `counts`.
        fn made(&self, counts: impl Fn(&str) -> bool) -> usize {
            let requests = self.requests.lock().unwrap();
            requests.iter().filter(|address| counts(address)).count()
        }

        /// How often Dusk's callback was asked for.
        fn codes(&self) -> usize {
            self.made(|address| address.starts_with(&self.callback))
        }

        /// Waits until the callback that answers `address` was asked for.
        async fn callback(&self, address: &url::Url) -> url::Url {
            let state = |address: &url::Url| {
                let found = address.query_pairs().find(|(name, _)| name == "state");
                found.map(|(_, value)| value.into_owned())
            };
            let start = Instant::now();
            loop {
                let requests = self.requests.lock().unwrap().clone();
                let found = requests
                    .iter()
                    .filter(|request| request.starts_with(&self.callback))
                    .filter_map(|request| url::Url::parse(request).ok())
                    .find(|callback| state(callback) == state(address));
                if let Some(callback) = found {
                    return callback;
                }
                assert!(start.elapsed() < WAIT, "the identity provider gave no code");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }

        async fn element(&self, selector: &str) -> Element {
            let start = Instant::now();
            loop {
                if let Ok(element) = self.page.find_element(selector).await {
                    return element;
                }
                assert!(start.elapsed() < WAIT, "the page has no {selector}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }

        /// Puts `text` into the field `name` of the sign in page and sends the form, once the
        /// page is ready to.
        async fn send(&self, name: &str, text: &str) {
            self.element(&format!("input[name={name}]")).await;
            let type_in = format!(
                "(() => {{ const field = document.querySelector('input[name={name}]'); \
                 const button = document.querySelector('button[name=Login][type=submit]'); \
                 field.value = {text}; \
                 field.dispatchEvent(new Event('input', {{ bubbles: true }})); \
                 return !button.disabled; }})()",
                text = json!(text)
            );
            let start = Instant::now();
            loop {
                tokio::time::sleep(Duration::from_millis(200)).await;
                if self.is_true(&type_in).await {
                    break;
                }
                assert!(start.elapsed() < WAIT, "the sign in page takes no {name}");
            }
            let button = self.element("button[name=Login][type=submit]").await;
            button.click().await.unwrap();
        }

        /// Goes to `address` and signs in there with the password. Returns the callback.
        pub async fn sign_in_with_password(
            &mut self,
            address: &url::Url,
            email: &str,
            password: &str,
        ) -> url::Url {
            self.go(address).await;
            self.element("#tpl_csrf_token").await;
            let token = "document.getElementById('tpl_csrf_token').innerHTML";
            let token = self.page.evaluate(token).await.unwrap();
            self.csrf = token.into_value().unwrap();
            self.send("email", email).await;
            self.send("password", password).await;
            self.callback(address).await
        }

        /// Goes to `address` with the session that the browser has. Returns the callback.
        pub async fn visit(&self, address: &url::Url) -> url::Url {
            self.go(address).await;
            self.callback(address).await
        }

        /// Goes to `address` with the session that the browser has and expects no code. The
        /// identity provider has seen that session once the browser asks for `then`.
        async fn gets_no_code(&self, address: &url::Url, then: &str) {
            let asked = |address: &str| address.ends_with(then);
            let (before, codes) = (self.made(asked), self.codes());
            self.go(address).await;
            let start = Instant::now();
            while self.made(asked) == before {
                assert!(start.elapsed() < WAIT, "the browser did not ask for {then}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
            assert_eq!(self.codes(), codes, "a code came");
        }

        /// The identity provider refuses the session of this browser a code for `address`,
        /// because it holds no MFA and the account has no passkey.
        pub async fn is_refused(&self, address: &url::Url) {
            self.gets_no_code(address, "/auth/v1/oidc/authorize/refresh")
                .await;
        }

        /// The identity provider asks the session of this browser for the passkey before it
        /// gives a code for `address`, and this browser has none.
        pub async fn is_asked_for_passkey(&self, address: &url::Url) {
            self.gets_no_code(address, "/auth/v1/users/webauthn_start")
                .await;
        }

        /// Gives the browser an authenticator and enrols a passkey of it for the account that it
        /// signed in to with `password`.
        pub async fn enrol_passkey(&self, rauthy: &Rauthy, password: &str) {
            let page = format!("{}/auth/v1/health", rauthy.public_url);
            self.go(&url::Url::parse(&page).unwrap()).await;
            let there = format!(
                "location.href === {} && document.readyState === 'complete'",
                json!(page)
            );
            let start = Instant::now();
            while !self.is_true(&there).await {
                assert!(start.elapsed() < WAIT, "the browser did not get to {page}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            self.page.execute(EnableParams::default()).await.unwrap();
            let authenticator = VirtualAuthenticatorOptions::builder()
                .protocol(AuthenticatorProtocol::Ctap2)
                .transport(AuthenticatorTransport::Internal)
                .has_resident_key(true)
                .has_user_verification(true)
                .is_user_verified(true)
                .automatic_presence_simulation(true)
                .build()
                .unwrap();
            let add = AddVirtualAuthenticatorParams::new(authenticator);
            self.page.execute(add).await.unwrap();
            let enrol = format!("({ENROL})({}, {})", json!(password), json!(self.csrf));
            self.page.evaluate(enrol).await.expect("a passkey");
        }
    }
}

const REFUSED: (u16, &str) = (303, "/signed-out?reason=revoked");

/// Claims that do not say that MFA was used, among them every kind that cannot be read.
fn without_mfa() -> [Value; 5] {
    [
        json!({}),
        json!({ "amr": null }),
        json!({ "amr": "mfa" }),
        json!({ "amr": { "mfa": true } }),
        json!({ "amr": [1, "mfa"] }),
    ]
}

/// The one session in the database: its access token, its end and why it ended.
async fn record(database: &Database) -> (String, String, Option<String>) {
    sqlx::query_as("SELECT access_token, expires_at::text, end_reason FROM session")
        .fetch_one(&mut database.connect().await)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_session_with_mfa_is_opened_and_renewed() {
    let deployment = Deployment::start().await;
    deployment.claims(json!({ "amr": ["mfa"] }));
    let (end, session) = deployment.sign_in().await;
    assert_eq!((end.status, end.location.as_str()), (303, "/"));
    let session = session.expect("a session cookie");
    let answer = deployment.dusk.session(&session).await;
    assert_eq!((answer.status, &answer.body["email"]), (200, &json!(EMAIL)));
    let (mut token, expires, _) = record(&deployment.database).await;

    // MFA counts wherever it is in the list.
    for (renewals, methods) in [(1, json!(["mfa"])), (2, json!(["pwd", "mfa"]))] {
        deployment.claims(json!({ "amr": methods }));
        deployment.database.make_due().await;
        let answer = deployment.dusk.session(&session).await;
        assert_eq!((answer.status, &answer.body["email"]), (200, &json!(EMAIL)));
        assert_eq!(deployment.renewals(), renewals);
        let (renewed, same, ended) = record(&deployment.database).await;
        assert_ne!(renewed, token, "the new tokens were not kept");
        assert_eq!((same, ended), (expires.clone(), None));
        token = renewed;
    }
}

#[tokio::test]
async fn a_renewal_that_fails_ends_no_session_and_one_that_is_refused_does() {
    let deployment = Deployment::start().await;
    deployment.claims(json!({ "amr": ["mfa"] }));
    let session = deployment.sign_in().await.1.expect("a session cookie");

    deployment.renewal_status(500);
    deployment.database.make_due().await;
    assert_eq!(deployment.dusk.session(&session).await.status, 503);
    assert_eq!(record(&deployment.database).await.2, None);
    deployment.renewal_status(200);
    assert_eq!(deployment.dusk.session(&session).await.status, 200);

    deployment.renewal_status(400);
    deployment.database.make_due().await;
    let answer = deployment.dusk.session(&session).await;
    assert_eq!(
        (answer.status, answer.body),
        (403, json!({ "reason": "revoked" }))
    );
    assert_eq!(
        record(&deployment.database).await.2.as_deref(),
        Some("refresh_refused")
    );
}

#[tokio::test]
async fn a_sign_in_without_mfa_is_refused_and_records_no_session() {
    let deployment = Deployment::start().await;
    let named = [
        json!({ "amr": ["pwd"] }),
        json!({ "amr": ["hwk"] }),
        json!({ "amr": [] }),
    ];
    for claims in named.into_iter().chain(without_mfa()) {
        deployment.claims(claims.clone());
        let (end, session) = deployment.sign_in().await;
        assert_eq!((end.status, end.location.as_str()), REFUSED, "{claims}");
        assert_eq!(session, None, "{claims}");
        assert_eq!(deployment.database.active_sessions().await, 0, "{claims}");
    }
}

#[tokio::test]
async fn the_client_cannot_skip_the_check() {
    let deployment = Deployment::start().await;
    deployment.claims(json!({ "amr": ["pwd"] }));
    let (end, session) = deployment
        .sign_in_sending("&amr=mfa&mfa=true&acr=mfa", "amr=mfa", &[("amr", "mfa")])
        .await;
    assert_eq!((end.status, end.location.as_str()), REFUSED);
    assert_eq!(session, None);
    assert_eq!(deployment.database.active_sessions().await, 0);
}

#[tokio::test]
async fn a_renewal_without_mfa_ends_the_session_for_good() {
    let deployment = Deployment::start().await;
    // With null the identity provider gives no ID token at all.
    let all = [json!({ "amr": ["pwd"] }), Value::Null];
    for claims in all.into_iter().chain(without_mfa()) {
        deployment.claims(json!({ "amr": ["mfa"] }));
        let session = deployment.sign_in().await.1.expect("a session cookie");
        deployment.claims(claims.clone());
        deployment.database.make_due().await;
        let renewals = deployment.renewals();
        let first = deployment.dusk.session(&session).await;
        // The session does not come back when the identity provider says MFA again.
        deployment.claims(json!({ "amr": ["mfa"] }));
        let second = deployment.dusk.session(&session).await;
        for answer in [first, second] {
            assert_eq!(
                (answer.status, answer.body),
                (403, json!({ "reason": "revoked" })),
                "{claims}"
            );
        }
        assert_eq!(deployment.renewals(), renewals + 1, "{claims}");
        let ended: (bool, Option<String>) = sqlx::query_as(
            "SELECT ended_at IS NOT NULL, end_reason FROM session ORDER BY issued_at DESC LIMIT 1",
        )
        .fetch_one(&mut deployment.database.connect().await)
        .await
        .unwrap();
        assert_eq!(ended, (true, Some("mfa_missing".to_string())), "{claims}");
    }
}

/// With the real identity provider. One person signs in with a password in two browsers, and the
/// second enrols a passkey.
///
/// The identity provider fills `amr` from the account at the moment a code is exchanged: a code
/// that it gave before a passkey existed says `mfa` when it is exchanged after one was enrolled.
/// So a session without MFA must get no code at all, which the client setting `force_mfa` of the
/// image sees to. The test shows that, and uses a client without it to hand Dusk a code of such a
/// session.
#[tokio::test]
async fn a_factor_enrolled_in_a_second_session_gives_the_first_no_mfa() {
    const PASSWORD: &str = "Correct-horse-9-battery";
    let mfa = "mfa".to_string();

    let rauthy = Rauthy::start().await;
    let folder = deployment::data_folder(&rauthy.api_key, &rauthy.client_secret);
    let database = Database::start(folder.path()).await;
    let dusk = Dusk::start(
        folder.path(),
        &database,
        &rauthy.address,
        &rauthy.public_url,
    )
    .await;
    let subject = rauthy.account(EMAIL, PASSWORD).await;
    database
        .link(&format!("{}/auth/v1/", rauthy.public_url), &subject)
        .await;

    // The first session: a password, no passkey.
    let mut first = Browser::open(&rauthy).await;
    let address = rauthy.authorize("dusk");
    let callback = first.sign_in_with_password(&address, EMAIL, PASSWORD).await;
    let (methods, refresh_token) = rauthy.exchange(&callback).await;
    assert!(!methods.contains(&mfa), "{methods:?}");

    let (address, cookies) = dusk.begin_sign_in("", "", &[]).await;
    let callback = first.visit(&address).await;
    let (end, session) = dusk
        .finish_sign_in(&path_of(&callback), &cookies, &[])
        .await;
    assert_eq!(
        (end.status, end.location.as_str()),
        REFUSED,
        "Dusk did not refuse the first session"
    );
    assert_eq!(session, None, "Dusk did not refuse the first session");
    assert_eq!(database.active_sessions().await, 0);

    // With the image's client a password session gets no code, also while there is no passkey.
    let mut signed_in = Browser::open(&rauthy).await;
    let address = rauthy.authorize("dusk");
    signed_in
        .sign_in_with_password(&address, EMAIL, PASSWORD)
        .await;
    signed_in.is_refused(&rauthy.authorize("as-image")).await;

    // The second session of the same person enrols a passkey.
    let mut second = Browser::open(&rauthy).await;
    let address = rauthy.authorize("dusk");
    second
        .sign_in_with_password(&address, EMAIL, PASSWORD)
        .await;
    assert_eq!(rauthy.passkeys(&subject).await, 0);
    second.enrol_passkey(&rauthy, PASSWORD).await;
    assert_eq!(rauthy.passkeys(&subject).await, 1);

    // The first session gets no MFA: not at a renewal, and no code for a new request.
    let (methods, _) = rauthy.renew(&refresh_token).await;
    assert!(!methods.contains(&mfa), "{methods:?}");
    let (address, _) = dusk.begin_sign_in("", "", &[]).await;
    first.is_asked_for_passkey(&address).await;
    for client in ["dusk", "as-image"] {
        first.is_asked_for_passkey(&rauthy.authorize(client)).await;
    }
    assert_eq!(database.active_sessions().await, 0);

    // The session that used the passkey gets MFA, and Dusk takes it, at a renewal too.
    let (address, cookies) = dusk.begin_sign_in("", "", &[]).await;
    let callback = second.visit(&address).await;
    let (end, session) = dusk
        .finish_sign_in(&path_of(&callback), &cookies, &[])
        .await;
    assert_eq!((end.status, end.location.as_str()), (303, "/"));
    let session = session.expect("a session cookie");
    let (token, _) = active_record(&database).await;
    database.make_due().await;
    let answer = dusk.session(&session).await;
    assert_eq!((answer.status, &answer.body["email"]), (200, &json!(EMAIL)));
    let (renewed, methods) = active_record(&database).await;
    assert_ne!(renewed, token, "the session was not renewed");
    assert!(methods.contains(&mfa), "{methods:?}");
}

/// The path and query of `address`.
fn path_of(address: &url::Url) -> String {
    format!("{}?{}", address.path(), address.query().unwrap_or_default())
}

/// The one session that has not ended: its access token and how its person signed in.
async fn active_record(database: &Database) -> (String, Vec<String>) {
    sqlx::query_as("SELECT access_token, auth_methods FROM session WHERE ended_at IS NULL")
        .fetch_one(&mut database.connect().await)
        .await
        .unwrap()
}
