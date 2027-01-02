//! `dusk invite`: invites the first administrator from the host's console, and gives the link of
//! an invitation that was made in the settings. It prints a one time link to set up the account
//! and waits until the person has a passkey. The identity provider mails that link, so the
//! command takes a copy of the mail from the server's mail drop for as long as it runs, and the
//! drop sends that mail nowhere else. Nothing is logged: the link and the key are secrets.
//! Here is also how the invited person joins, which a sign in does too. See docs/image.md.

use std::{
    fs,
    future::Future,
    io::{self, Write},
    path::Path,
    time::Duration,
};

use axum::http::{uri::Authority, HeaderValue, Method, StatusCode};
use serde_json::{json, Value};
use sqlx::{Connection, PgConnection};
use time::{macros::format_description, OffsetDateTime, UtcOffset};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::{sleep, timeout},
};
use uuid::Uuid;

use crate::{
    config,
    identity_setup::{self, Provider},
    invitation_domains, mail_drop,
    ready::Database,
    security_events::{self, Event},
};

/// How long the database and the mail drop have to answer.
const LIMIT: Duration = Duration::from_secs(10);
/// How long another `dusk invite` may hold up this one while it makes its invitation.
const TURN_LIMIT: Duration = Duration::from_secs(60);
/// How long the identity provider has to mail the link.
const MAIL_LIMIT: Duration = Duration::from_secs(30);
/// How long to wait before looking for the passkey again.
const PAUSE: Duration = Duration::from_secs(1);
/// The database lock that lets one `dusk invite`, or one request of the settings, at a time look
/// at and change the invitations.
pub const LOCK: i64 = 0x6475_736b_696e_7674;

/// A connection to the server's mail drop that gets a copy of every mail.
pub struct Catcher(BufReader<TcpStream>);

/// The identity provider and the day to day key.
pub struct Accounts {
    pub provider: Provider,
    pub key: HeaderValue,
}

/// An account that has a passkey.
struct WithPasskey {
    account: String,
    passkeys: i32,
}

struct Invitation {
    link: String,
    expires: OffsetDateTime,
    /// The role of an invitation that was made in the settings.
    role: Option<String>,
}

/// Invites `email` and waits for the person. Returns what to say: that the person finished, or
/// why the command ended without that.
pub async fn run(
    email: &str,
    database: Database,
    identity_provider: Authority,
) -> Result<String, String> {
    let email = address(email).ok_or("that is not an email address")?;
    let wait = config::invite_wait_from_environment()?;
    let (invitation, mut catcher, accounts) =
        invite(&email, database.clone(), identity_provider).await?;

    let expires = written(invitation.expires);
    let link = &invitation.link;
    let minutes_or_seconds = match wait.as_secs() {
        60 => "1 minute".to_string(),
        seconds if seconds % 60 == 0 => format!("{} minutes", seconds / 60),
        seconds => format!("{seconds} seconds"),
    };
    let role = invitation
        .role
        .as_ref()
        .map(|role| format!(" as {role}"))
        .unwrap_or_default();
    let mut output = io::stdout();
    // The exit code still tells when nothing reads the lines.
    let _ = writeln!(
        output,
        "Invitation for {email}{role}. This link works once:\n\n{link}\n\n\
         It expires on {expires}.\n\
         Waiting up to {minutes_or_seconds} for the person to finish."
    );
    let _ = output.flush();

    // Further mail is read and discarded. The connection closes only when the server ends.
    let mut discard = tokio::io::sink();
    let finished = tokio::select! {
        made = accounts.passkey_made(&email) => Ok(made),
        // One made at the last moment counts too.
        () = sleep(wait) => accounts
            .with_passkey(&email)
            .await
            .ok()
            .flatten()
            .ok_or("the person did not finish in time"),
        _ = tokio::io::copy(&mut catcher.0, &mut discard) => Err("Dusk stopped while waiting"),
    };
    let made = finished.map_err(|failure| {
        format!(
            "{failure}. The invitation stays pending until {expires}. \
             Run dusk invite {email} again for a new link."
        )
    })?;
    // The person has finished, whether or not that can be recorded now: their sign in records it
    // when it is not.
    if let Ok(mut connection) = within(LIMIT, database.connect_as_application()).await {
        if let Ok(issuer) = accounts.issuer().await {
            let joined = join(
                &mut connection,
                &issuer,
                &email,
                &made.account,
                made.passkeys,
            );
            let _ = within(LIMIT, joined).await;
        }
        let _ = timeout(LIMIT, connection.close()).await;
    }
    Ok(format!("{email} made a passkey: the account is set up."))
}

/// Makes the person invited at `email` active, with the account `account` at the identity
/// provider `issuer`, when that is the account the invitation was made for. The caller has seen
/// that the account has `passkeys` passkeys, none only while MFA is off. The person gets the role
/// of the invitation, and a security event says so: both are committed or neither is.
///
/// One statement takes the invitation, so it joins once, also when `dusk invite` and a sign in
/// come here at the same moment. `accepted` is how an earlier version marked an invitation of a
/// person who had a passkey but did not join yet; such an invitation can name no account.
pub async fn join(
    connection: &mut PgConnection,
    issuer: &str,
    email: &str,
    account: &str,
    passkeys: i32,
) -> Result<(), sqlx::Error> {
    // Dropped without a commit, it is rolled back.
    let mut transaction = connection.begin().await?;
    let joined = sqlx::query_as::<_, (Uuid, Uuid, Option<String>)>(
        "WITH joined AS (\
             UPDATE invitation SET status = 'joined' \
             WHERE email = $1 AND status IN ('pending', 'accepted') \
                 AND (account = $2 OR (account IS NULL AND role IS NULL)) \
             RETURNING id, becomes_first_administrator, CASE \
                 WHEN becomes_first_administrator THEN 'administrator' ELSE role \
             END AS role\
         ), given AS (\
             SELECT id, role FROM joined ORDER BY becomes_first_administrator DESC LIMIT 1\
         ), waiting AS (\
             DELETE FROM pending_person WHERE invitation_id IN (SELECT id FROM joined)\
         ), new AS (\
             INSERT INTO person (email, status, passkey_count) \
             SELECT $1, 'active', $4 FROM given WHERE NOT EXISTS (\
                 SELECT FROM person_identity WHERE issuer = $3 AND subject = $2\
             ) \
             RETURNING id\
         ), assigned AS (\
             INSERT INTO role_assignment (person_id, role) \
             SELECT new.id, given.role FROM new, given WHERE given.role IS NOT NULL\
         ), linked AS (\
             INSERT INTO person_identity (issuer, subject, person_id) \
             SELECT $3, $2, id FROM new\
         ) \
         SELECT new.id, given.id, given.role FROM new, given",
    )
    .bind(email)
    .bind(account)
    .bind(issuer)
    .bind(passkeys)
    .fetch_optional(&mut *transaction)
    .await?;
    if let Some((person, invitation, role)) = joined {
        let accepted = Event {
            action: security_events::INVITATION_ACCEPTED,
            actor: Some(person),
            initiator: None,
            payload: json!({ "invitation": invitation, "role": role }),
        };
        security_events::write(&mut transaction, accepted).await?;
    }
    transaction.commit().await
}

/// Makes the invitation, or renews it, with a new link. Leaves nothing behind when it fails.
async fn invite(
    email: &str,
    database: Database,
    identity_provider: Authority,
) -> Result<(Invitation, Catcher, Accounts), String> {
    let data = config::data_dir_from_environment()
        .ok_or("DUSK_DATA_DIR is required, but it is not set or empty")?;
    let identity = data.join("identity");
    let language = config::default_language_from_environment()?.unwrap_or("en");
    let (mut catcher, accounts) = reach(&identity, identity_provider, email).await?;

    let mut connection = within(LIMIT, database.connect_as_application()).await?;
    let invitation = record(&mut connection, &accounts, &mut catcher, email, language).await?;
    // The invitation is in; how the goodbye goes does not change that.
    let _ = timeout(LIMIT, connection.close()).await;
    Ok((invitation, catcher, accounts))
}

/// Checks that the deployment in the `identity` folder runs and that its identity provider
/// answers, before anything is changed. The mail drop keeps the mail to `email` for this command.
async fn reach(
    identity: &Path,
    identity_provider: Authority,
    email: &str,
) -> Result<(Catcher, Accounts), String> {
    let key_file = identity.join("keys/dusk");
    let (Ok(line), Ok(key)) = (
        fs::read_to_string(&key_file),
        identity_setup::key(&key_file),
    ) else {
        return Err(
            "Dusk is not running: there is no deployment in DUSK_DATA_DIR \
                    whose key can be read"
                .into(),
        );
    };
    if identity.join(identity_setup::PENDING).exists() {
        return Err("Dusk is not ready: the identity provider is not set up yet".into());
    }
    let catcher = timeout(LIMIT, Catcher::open(line.trim(), email))
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or("Dusk is not running, or does not answer")?;
    let provider = Provider::new(identity_provider);
    if !provider.healthy().await {
        return Err("the identity provider does not answer".into());
    }
    Ok((catcher, Accounts { provider, key }))
}

/// Records the invitation of `email` and makes its account, both or neither. An invitation made
/// in the settings keeps its role. Without one, the person is invited as the first administrator.
async fn record(
    connection: &mut PgConnection,
    accounts: &Accounts,
    catcher: &mut Catcher,
    email: &str,
    language: &str,
) -> Result<Invitation, String> {
    // Dropped without a commit, it is rolled back.
    let mut transaction = within(LIMIT, connection.begin()).await?;
    let lock = sqlx::query("SELECT pg_advisory_xact_lock($1)").bind(LOCK);
    within(TURN_LIMIT, lock.execute(&mut *transaction)).await?;

    let in_settings = sqlx::query_as::<_, (Uuid, String, bool)>(
        "SELECT id, role, expires_at <= clock_timestamp() FROM invitation \
         WHERE email = $1 AND NOT becomes_first_administrator \
             AND status IN ('pending', 'expired') AND role IS NOT NULL",
    )
    .bind(email);
    let in_settings = within(LIMIT, in_settings.fetch_optional(&mut *transaction)).await?;

    // The first administrator is never limited to the domains, also when invited again. Anyone
    // else outside them is refused before anything else is said.
    let first = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM invitation WHERE email = $1 AND becomes_first_administrator \
             AND status IN ('pending', 'accepted', 'joined') LIMIT 1",
    )
    .bind(email);
    let first = within(LIMIT, first.fetch_optional(&mut *transaction)).await?;
    if in_settings.is_some() || first.is_none() {
        let refusing = invitation_domains::refusing(&mut transaction, email);
        if let Some(domains) = within(LIMIT, refusing).await? {
            return Err(format!(
                "Use a work address at {}. Invitations are limited to your organization's \
                 domains.",
                domains.join(" or ")
            ));
        }
    }

    match &in_settings {
        // Only the settings send an expired invitation again.
        Some((_, _, true)) => {
            return Err(format!(
                "the invitation of {email} has expired: send it again in Settings, Invitations, \
                 first"
            ));
        }
        Some(_) => {}
        None => {
            // There is one first administrator. The person can finish after the command ended,
            // so the identity provider is asked about every address that was invited.
            let invited = sqlx::query_as::<_, (String, bool, bool)>(
                "SELECT email, bool_or(status = 'joined'), bool_or(status = 'accepted') \
                 FROM invitation WHERE becomes_first_administrator GROUP BY email",
            );
            let invited = within(LIMIT, invited.fetch_all(&mut *transaction)).await?;
            for (invited, joined, accepted) in invited {
                // Joining happens once: nothing changes for a person who joined.
                let made = match joined {
                    true => None,
                    false => accounts.with_passkey(&invited).await?,
                };
                if joined || accepted || made.is_some() {
                    if let Some(made) = made {
                        let issuer = accounts.issuer().await?;
                        let joined = join(
                            &mut transaction,
                            &issuer,
                            &invited,
                            &made.account,
                            made.passkeys,
                        );
                        within(LIMIT, joined).await?;
                        within(LIMIT, transaction.commit()).await?;
                    }
                    return Err(format!(
                        "the first administrator is already there, and {email} has no \
                         invitation: invite the person in Settings, Invitations"
                    ));
                }
            }

            let expire = sqlx::query(
                "UPDATE invitation SET status = 'expired' \
                 WHERE becomes_first_administrator AND status = 'pending' \
                     AND expires_at <= clock_timestamp()",
            );
            within(LIMIT, expire.execute(&mut *transaction)).await?;
            let others = sqlx::query_as::<_, (String, OffsetDateTime)>(
                "SELECT email, expires_at FROM invitation \
                 WHERE becomes_first_administrator AND status = 'pending' AND email <> $1",
            )
            .bind(email);
            let other = within(LIMIT, others.fetch_optional(&mut *transaction)).await?;
            if let Some((other, expires)) = other {
                return Err(format!(
                    "another invitation is pending: {other}, until {}. Only that address can be \
                     invited again until then.",
                    written(expires)
                ));
            }
        }
    }

    accounts.remove_unused(email).await?;
    let user = accounts.create(email, language).await?;
    let invitation = async {
        let link = timeout(MAIL_LIMIT, catcher.link(&user))
            .await
            .ok()
            .and_then(Result::ok)
            .ok_or("the identity provider did not make a link in time")?;
        let (expires, role, payload) = match in_settings {
            // The link lives 3 days from now, so the invitation does too.
            Some((id, role, _)) => {
                let renew = sqlx::query_scalar::<_, OffsetDateTime>(
                    "UPDATE invitation \
                     SET expires_at = clock_timestamp() + interval '3 days', account = $2, \
                         status = 'pending' \
                     WHERE id = $1 RETURNING expires_at",
                )
                .bind(id)
                .bind(&user);
                let expires = within(LIMIT, renew.fetch_one(&mut *transaction)).await?;
                (expires, Some(role), json!({ "invitation": id }))
            }
            None => {
                let expires = first_administrator(&mut transaction, email, &user).await?;
                (expires, None, json!({ "account": user }))
            }
        };
        let sent = Event {
            action: security_events::INVITATION_SENT,
            actor: None,
            initiator: None,
            payload,
        };
        within(LIMIT, security_events::write(&mut transaction, sent)).await?;
        within(LIMIT, transaction.commit()).await?;
        Ok(Invitation {
            link,
            expires,
            role,
        })
    }
    .await;
    if invitation.is_err() {
        // The failure is what gets reported; a left over account is replaced the next time.
        let _ = accounts.delete(&user).await;
    }
    invitation
}

/// Makes or renews the invitation of the first administrator. Returns when it expires.
async fn first_administrator(
    connection: &mut PgConnection,
    email: &str,
    account: &str,
) -> Result<OffsetDateTime, String> {
    let renew = sqlx::query_scalar::<_, OffsetDateTime>(
        "UPDATE invitation \
         SET expires_at = clock_timestamp() + interval '3 days', account = $2 \
         WHERE becomes_first_administrator AND status = 'pending' AND email = $1 \
         RETURNING expires_at",
    )
    .bind(email)
    .bind(account);
    if let Some(expires) = within(LIMIT, renew.fetch_optional(&mut *connection)).await? {
        return Ok(expires);
    }
    let new = sqlx::query_scalar::<_, OffsetDateTime>(
        "WITH new AS (\
             INSERT INTO invitation \
                 (email, account, becomes_first_administrator, status, expires_at) \
             VALUES ($1, $2, true, 'pending', clock_timestamp() + interval '3 days') \
             RETURNING id, expires_at\
         ), person AS (\
             INSERT INTO pending_person (invitation_id) SELECT id FROM new\
         ) \
         SELECT expires_at FROM new",
    )
    .bind(email)
    .bind(account);
    within(LIMIT, new.fetch_one(connection)).await
}

impl Accounts {
    /// Removes the account of `email` when the person has not set it up, so that the link it got
    /// stops working.
    pub async fn remove_unused(&self, email: &str) -> Result<(), String> {
        let Some(user) = self.find(email).await? else {
            return Ok(());
        };
        if user["account_type"] != "new" {
            return Err(format!("{email} has already set up an account"));
        }
        self.delete(&user_id(&user)?).await
    }

    /// The account `id`, when there is one. `id` must be letters and digits.
    pub async fn account(&self, id: &str) -> Result<Option<Value>, String> {
        let path = format!("/auth/v1/users/{id}");
        let (status, user) = self.send(Method::GET, &path, "").await?;
        match status {
            StatusCode::NOT_FOUND => Ok(None),
            StatusCode::OK => serde_json::from_slice(&user)
                .map(Some)
                .map_err(|_| "the identity provider gave no account".into()),
            _ => Err(refused("look up the account", status)),
        }
    }

    /// The account of `email`, when there is one.
    pub async fn find(&self, email: &str) -> Result<Option<Value>, String> {
        let path = format!("/auth/v1/users/email/{}", path_segment(email));
        let (status, user) = self.send(Method::GET, &path, "").await?;
        match status {
            StatusCode::NOT_FOUND => Ok(None),
            StatusCode::OK => Ok(Some(serde_json::from_slice(&user).unwrap_or_default())),
            _ => Err(refused("look up the account", status)),
        }
    }

    /// The account of `email`, when there is one with a passkey. It is looked up by address each
    /// time, because inviting the address again makes a new account.
    async fn with_passkey(&self, email: &str) -> Result<Option<WithPasskey>, String> {
        let Some(user) = self.find(email).await? else {
            return Ok(None);
        };
        let account = user_id(&user)?;
        let passkeys = self.passkeys(&account).await?;
        Ok((passkeys > 0).then_some(WithPasskey { account, passkeys }))
    }

    /// How many passkeys the account `id` has.
    pub async fn passkeys(&self, id: &str) -> Result<i32, String> {
        i32::try_from(self.passkey_list(id).await?.len())
            .map_err(|_| "the identity provider gave no list of passkeys".into())
    }

    /// When the account `id` last used one of its passkeys, in seconds since 1970.
    pub async fn passkey_last_used(&self, id: &str) -> Result<Option<u64>, String> {
        let passkeys = self.passkey_list(id).await?;
        let used = passkeys
            .iter()
            .filter_map(|passkey| passkey["last_used"].as_u64());
        Ok(used.max())
    }

    async fn passkey_list(&self, id: &str) -> Result<Vec<Value>, String> {
        let path = format!("/auth/v1/users/{id}/webauthn");
        let (status, passkeys) = self.send(Method::GET, &path, "").await?;
        if status != StatusCode::OK {
            return Err(refused("list the passkeys", status));
        }
        serde_json::from_slice(&passkeys)
            .map_err(|_| "the identity provider gave no list of passkeys".into())
    }

    /// The name the identity provider gives itself, as it stands in a sign in.
    pub async fn issuer(&self) -> Result<String, String> {
        let path = "/auth/v1/.well-known/openid-configuration";
        let (status, answer) = self.send(Method::GET, path, "").await?;
        if status != StatusCode::OK {
            return Err(refused("say who it is", status));
        }
        serde_json::from_slice::<Value>(&answer)
            .ok()
            .and_then(|answer| answer["issuer"].as_str().map(str::to_string))
            .ok_or_else(|| "the identity provider did not say who it is".into())
    }

    /// Ends once the account of `email` has a passkey. No answer is not the end of the wait: the
    /// identity provider can be back at the next look.
    async fn passkey_made(&self, email: &str) -> WithPasskey {
        loop {
            if let Ok(Some(made)) = self.with_passkey(email).await {
                return made;
            }
            sleep(PAUSE).await;
        }
    }

    /// Makes an account, for which the identity provider mails a link. Returns its ID.
    pub async fn create(&self, email: &str, language: &str) -> Result<String, String> {
        let user = json!({ "email": email, "language": language, "roles": [] });
        let (status, user) = self
            .send(Method::POST, "/auth/v1/users", user.to_string())
            .await?;
        match status {
            StatusCode::OK => user_id(&serde_json::from_slice(&user).unwrap_or_default()),
            StatusCode::BAD_REQUEST => {
                Err("the identity provider does not accept that email address".into())
            }
            _ => Err(refused("make the account", status)),
        }
    }

    /// Removes the account `id`. One that is not there is as good as removed.
    pub async fn delete(&self, id: &str) -> Result<(), String> {
        let path = format!("/auth/v1/users/{id}");
        let (status, _) = self.send(Method::DELETE, &path, "").await?;
        if !status.is_success() && status != StatusCode::NOT_FOUND {
            return Err(refused("remove the account", status));
        }
        Ok(())
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        json: impl Into<String>,
    ) -> Result<(StatusCode, Vec<u8>), String> {
        self.provider
            .send(method, path, Some(&self.key), json)
            .await
            .ok_or_else(|| "the identity provider does not answer".into())
    }
}

fn refused(what: &str, status: StatusCode) -> String {
    format!("the identity provider did not {what}: status {status}")
}

pub fn user_id(user: &Value) -> Result<String, String> {
    user["id"]
        .as_str()
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()))
        .map(str::to_string)
        .ok_or_else(|| "the identity provider gave no user ID".into())
}

impl Catcher {
    pub async fn open(key: &str, email: &str) -> io::Result<Self> {
        let mut stream = BufReader::new(TcpStream::connect(mail_drop::ADDRESS).await?);
        let mut reply = String::new();
        // The greeting.
        stream.read_line(&mut reply).await?;
        let catch = format!("{} {key} {email}\r\n", mail_drop::CATCH);
        stream.write_all(catch.as_bytes()).await?;
        reply.clear();
        stream.read_line(&mut reply).await?;
        if !reply.starts_with("250") {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(Self(stream))
    }

    /// The link to set up the account `user`, from the mail that has it. Other mail is skipped.
    pub async fn link(&mut self, user: &str) -> io::Result<String> {
        let mut mail = Vec::new();
        loop {
            let start = mail.len();
            if self.0.read_until(b'\n', &mut mail).await? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            if matches!(&mail[start..], b".\r\n" | b".\n") {
                if let Some(link) = link_in(&text_of(&mail[..start]), user) {
                    return Ok(link);
                }
                mail.clear();
            }
        }
    }
}

/// The text of a mail: without the dots that SMTP adds, and out of quoted-printable.
fn text_of(mail: &[u8]) -> String {
    let mut text = Vec::with_capacity(mail.len());
    for line in mail.split_inclusive(|byte| *byte == b'\n') {
        let line = line.strip_prefix(b".").unwrap_or(line).trim_ascii_end();
        // A `=` at the end joins the line to the next.
        let (mut rest, joined) = match line.strip_suffix(b"=") {
            Some(line) => (line, true),
            None => (line, false),
        };
        while let Some((&byte, after)) = rest.split_first() {
            let hex = after
                .get(..2)
                .filter(|hex| byte == b'=' && hex.iter().all(u8::is_ascii_hexdigit))
                .and_then(|hex| std::str::from_utf8(hex).ok())
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            match hex {
                Some(decoded) => {
                    text.push(decoded);
                    rest = &after[2..];
                }
                None => {
                    text.push(byte);
                    rest = after;
                }
            }
        }
        if !joined {
            text.push(b'\n');
        }
    }
    String::from_utf8_lossy(&text).into_owned()
}

/// The web address in `text` that sets up the account `user`.
fn link_in(text: &str, user: &str) -> Option<String> {
    let at = text.find(&format!("/auth/v1/users/{user}/reset/"))?;
    let start = text[..at].rfind("https://")?;
    let ends = |c: char| c.is_whitespace() || "\"<>".contains(c);
    let end = text[at..].find(ends).map_or(text.len(), |end| at + end);
    Some(text[start..end].to_string())
}

/// The address in lower case, as the identity provider keeps it, when it is an email address.
pub fn address(given: &str) -> Option<String> {
    let (local, domain) = given.split_once('@')?;
    let local_character = |c: char| c.is_alphanumeric() || "!#$%&'*+-/=?^_`{|}~".contains(c);
    let part = |part: &str| !part.is_empty() && part.chars().all(local_character);
    let label =
        |label: &str| !label.is_empty() && label.chars().all(|c| c.is_alphanumeric() || c == '-');
    // The lengths that a mail server takes.
    (local.len() <= 64
        && given.len() <= 254
        && local.split('.').all(part)
        && domain.split('.').all(label))
    .then(|| given.to_lowercase())
}

/// `dusk <name> <email>`, as whoever runs the server types it. A shell takes no part of the
/// address for its own.
pub fn command_line(name: &str, email: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "@._+-".contains(c);
    let argument = match email.chars().all(plain) {
        true => email.to_string(),
        false => format!("'{}'", email.replace('\'', r"'\''")),
    };
    // Nor does `dusk` take it for an option.
    let end_of_options = if email.starts_with('-') { "-- " } else { "" };
    format!("dusk {name} {end_of_options}{argument}")
}

/// `text` as one part of a path.
pub fn path_segment(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~@".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn written(moment: OffsetDateTime) -> String {
    let format = format_description!("[year]-[month]-[day] at [hour]:[minute] UTC");
    moment
        .to_offset(UtcOffset::UTC)
        .format(format)
        .unwrap_or_else(|_| moment.to_string())
}

/// The result of a request to the database, when it comes in time.
async fn within<T>(
    limit: Duration,
    request: impl Future<Output = Result<T, sqlx::Error>>,
) -> Result<T, String> {
    match timeout(limit, request).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(match error.as_database_error().and_then(|e| e.code()) {
            // The database's own message is left out: it can quote a value.
            Some(code) => {
                format!("the database could not be used (SQLSTATE {code}): check with dusk ready")
            }
            None => "the database does not answer: check with dusk ready".into(),
        }),
        Err(_) => Err("the database does not answer: check with dusk ready".into()),
    }
}
