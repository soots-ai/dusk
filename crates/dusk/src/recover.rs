//! `dusk recover`: lets a locked out administrator back in from the host's console, and gives the
//! link of a person whose passkeys an administrator reset. It ends the person's sessions, removes the account at the identity provider with its passkeys, makes a new
//! one for the same person and prints a one time link with which they make a passkey again.
//! Person, role and records stay as they are. What it removes, it removes with the recovery key.
//! Nothing is logged: the link and the keys are secrets. Every run is a security event. See
//! docs/image.md.

use std::{fs, path::Path, time::Duration};

use axum::http::{uri::Authority, Method, StatusCode};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{Connection, PgConnection};
use time::{macros::format_description, OffsetDateTime};
use tokio::time::timeout;
use uuid::Uuid;

use crate::{
    authorization::roles,
    config,
    identity_setup::{self, Provider},
    invite::{self, Accounts, Catcher},
    ready::Database,
    security_events::{self, Event},
    session::{self, End},
};

/// How long the database and the mail drop have to answer.
const LIMIT: Duration = Duration::from_secs(10);
/// How long another `dusk recover` may hold up this one.
const TURN_LIMIT: Duration = Duration::from_secs(60);
/// How long the identity provider has to mail the link.
const MAIL_LIMIT: Duration = Duration::from_secs(30);
/// The database lock that lets one `dusk recover`, or one passkey reset, run at a time.
pub(crate) const LOCK: i64 = 0x6475_736b_7265_6376;
/// How long the link lives: `magic_link_pwd_reset` in image/rauthy.toml.
pub(crate) const LINK_LIFETIME: Duration = Duration::from_secs(30 * 60);
/// A capability that only an administrator has.
const CAPABILITY: &str = "manage_security";

/// Why a run did not give a link.
#[derive(Clone, Copy)]
pub(crate) enum Failure {
    NotAnAddress,
    NoDeployment,
    NoRecoveryKey,
    RecoveryKeyRefused,
    NotSetUp,
    NotRunning,
    NoAdministrator,
    NotAdministrator,
    NoAccount,
    Disabled,
    NotCreated,
    Database,
    Permissions,
    ProviderSilent,
    ProviderRefused(StatusCode),
    NoLink,
    NoEvent,
}

impl Failure {
    pub(crate) fn text(self, dutch: bool) -> String {
        let (english, nederlands) = match self {
            Self::NotAnAddress => ("that is not an email address", "dat is geen e-mailadres"),
            Self::NoDeployment => (
                "Dusk is not running: there is no deployment in DUSK_DATA_DIR",
                "Dusk draait niet: in DUSK_DATA_DIR staat geen installatie",
            ),
            Self::NoRecoveryKey => (
                "the recovery key identity/keys/dusk-recovery cannot be read (see docs/image.md)",
                "de herstelsleutel identity/keys/dusk-recovery kan niet worden gelezen \
                 (zie docs/image.md)",
            ),
            Self::RecoveryKeyRefused => (
                "the identity provider does not accept the recovery key (see docs/image.md)",
                "de identiteitsprovider accepteert de herstelsleutel niet (zie docs/image.md)",
            ),
            Self::NotSetUp => (
                "Dusk is not ready: the identity provider is not set up yet",
                "Dusk is nog niet klaar: de identiteitsprovider is nog niet ingericht",
            ),
            Self::NotRunning => (
                "Dusk is not running, or does not answer",
                "Dusk draait niet, of antwoordt niet",
            ),
            Self::NoAdministrator => (
                "this deployment has no administrator",
                "deze installatie heeft geen beheerder",
            ),
            Self::NotAdministrator => (
                "no active administrator, and nobody whose passkeys were reset, has that email \
                 address",
                "geen actieve beheerder, en niemand van wie de passkeys zijn gereset, heeft dat \
                 e-mailadres",
            ),
            Self::NoAccount => (
                "the identity provider has no usable account for this person",
                "de identiteitsprovider heeft geen bruikbaar account voor deze persoon",
            ),
            Self::Disabled => (
                "the account of this person is disabled at the identity provider",
                "het account van deze persoon is uitgeschakeld bij de identiteitsprovider",
            ),
            Self::NotCreated => (
                "the identity provider did not make a new account",
                "de identiteitsprovider maakte geen nieuw account",
            ),
            Self::Database => (
                "the database does not answer (check with dusk ready)",
                "de database antwoordt niet (controleer met dusk ready)",
            ),
            Self::Permissions => (
                "the permissions could not be checked",
                "de rechten konden niet worden gecontroleerd",
            ),
            Self::ProviderSilent => (
                "the identity provider does not answer",
                "de identiteitsprovider antwoordt niet",
            ),
            Self::ProviderRefused(status) => {
                let status = status.as_u16();
                return match dutch {
                    true => {
                        format!("de identiteitsprovider weigerde een verzoek (status {status})")
                    }
                    false => format!("the identity provider refused a request (status {status})"),
                };
            }
            Self::NoLink => (
                "the identity provider did not make a link in time",
                "de identiteitsprovider maakte niet op tijd een link",
            ),
            Self::NoEvent => (
                "the security event could not be written",
                "de beveiligingsgebeurtenis kon niet worden vastgelegd",
            ),
        };
        if dutch { nederlands } else { english }.to_string()
    }
}

/// What a run works with, once everything it needs is there.
struct Ready {
    person: Uuid,
    /// The address of the person, as the command takes it.
    address: String,
    /// The name of the identity provider, as it stands in a sign in.
    issuer: String,
    /// The accounts at the identity provider that the new one replaces: their IDs.
    accounts: Vec<String>,
    /// The email address and the language of the new account.
    email: String,
    language: String,
    /// The identity provider with the recovery key, which removes.
    recovery: Accounts,
    /// The identity provider with the day to day key, which makes the new account.
    day_to_day: Accounts,
    /// Gets a copy of the mails of this run.
    catcher: Catcher,
    /// Never read. For each connection that names the address, the mail drop keeps one mail to
    /// it from the mail server, and a run has two sent: for the new account and with the link.
    _second_hold: Catcher,
}

/// Recovers the administrator, or the person whose passkeys were reset, with the address `email`. Returns what to say: the link, or why
/// there is none.
pub async fn run(
    email: &str,
    database: Database,
    identity_provider: Authority,
) -> Result<String, String> {
    let dutch = config::default_language_from_environment()? == Some("nl");
    let unchanged = |failure: Failure| {
        let nothing = match dutch {
            true => "Er is niets veranderd.",
            false => "Nothing was changed.",
        };
        format!("{}. {nothing}", failure.text(dutch))
    };
    // Added when a run that is to be in the security events is not.
    let unrecorded = |message: String| {
        let event = Failure::NoEvent.text(dutch);
        let mut letters = event.chars();
        let first = letters.next().map(char::to_uppercase).into_iter().flatten();
        let event: String = first.chain(letters).collect();
        format!("{message} {event}.")
    };

    let mut connection = within(database.connect_as_application())
        .await
        .map_err(|failure| unrecorded(unchanged(failure)))?;
    let lock = sqlx::query("SELECT pg_advisory_lock($1)").bind(LOCK);
    timeout(TURN_LIMIT, lock.execute(&mut connection))
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or_else(|| unrecorded(unchanged(Failure::Database)))?;

    let mut known = None;
    let mut ready = match prepare(&mut connection, email, identity_provider, &mut known).await {
        Ok(ready) => ready,
        Err(failure) => {
            // Nothing else happens, whether or not this can be recorded.
            let message = unchanged(failure);
            return Err(match record(&mut connection, "refused", known).await {
                Ok(()) => message,
                Err(_) => unrecorded(message),
            });
        }
    };
    let person = Some(ready.person);
    // Without this event nothing is removed.
    record(&mut connection, "started", person)
        .await
        .map_err(unchanged)?;

    let recovered = recover(&mut connection, &mut ready).await;
    if let Ok((_, expires)) = recovered {
        // The page says until when the link is valid. The link does not depend on that.
        let _ = within(link_until(&mut connection, ready.person, expires)).await;
    }
    let outcome = match recovered {
        Ok(_) => "done",
        Err(_) => "failed",
    };
    let recorded = record(&mut connection, outcome, person).await;
    // The outcome is known; how the goodbye goes does not change it.
    let _ = timeout(LIMIT, connection.close()).await;

    let again = || {
        let address = &ready.address;
        match dutch {
            true => format!(
                "Passkeys en sessies zijn mogelijk al verwijderd: voer dusk recover {address} \
                 opnieuw uit."
            ),
            false => format!(
                "Passkeys and sessions may be removed already: run dusk recover {address} again."
            ),
        }
    };
    let (link, expires) = match (recovered, recorded) {
        (Ok(recovered), Ok(())) => recovered,
        // No link without the event that says it was given.
        (Ok(_), Err(failure)) => return Err(format!("{}. {}", failure.text(dutch), again())),
        (Err(failure), recorded) => {
            let message = format!("{}. {}", failure.text(dutch), again());
            return Err(match recorded {
                Ok(()) => message,
                Err(_) => unrecorded(message),
            });
        }
    };
    let email = ready.email;
    let expires = written(expires, dutch);
    Ok(match dutch {
        true => format!(
            "Herstel voor {email}. De passkeys zijn verwijderd en de sessies zijn beëindigd.\n\
             Deze link werkt één keer:\n\n{link}\n\n\
             De link is 30 minuten geldig, tot {expires}. Geef hem alleen aan die persoon.\n"
        ),
        false => format!(
            "Recovery for {email}. The passkeys are removed and the sessions are ended.\n\
             This link works once:\n\n{link}\n\n\
             It lasts 30 minutes, until {expires}. Give it to that person only.\n"
        ),
    })
}

/// Looks for everything that can stop a run, without changing anything. `known` is set to the
/// person with the address, also when that person is refused.
async fn prepare(
    connection: &mut PgConnection,
    email: &str,
    identity_provider: Authority,
    known: &mut Option<Uuid>,
) -> Result<Ready, Failure> {
    let address = invite::address(email).ok_or(Failure::NotAnAddress)?;
    let identity = config::data_dir_from_environment()
        .ok_or(Failure::NoDeployment)?
        .join("identity");
    let key = identity_setup::key(&identity.join("keys/dusk-recovery"))
        .map_err(|_| Failure::NoRecoveryKey)?;
    let person = recoverable(connection, &address, known).await?;
    if identity.join(identity_setup::PENDING).exists() {
        return Err(Failure::NotSetUp);
    }
    let provider = Provider::new(identity_provider.clone());
    if !provider.healthy().await {
        return Err(Failure::ProviderSilent);
    }
    let recovery = Accounts { provider, key };
    let day_to_day = Accounts {
        provider: Provider::new(identity_provider),
        key: identity_setup::key(&identity.join("keys/dusk")).map_err(|_| Failure::NotRunning)?,
    };

    let issuer = recovery
        .issuer()
        .await
        .map_err(|_| Failure::ProviderSilent)?;
    let Replaced {
        accounts,
        email,
        language,
    } = replaced(connection, &recovery, person, &issuer, &address).await?;

    let catcher = mail_connection(&identity, &email).await?;
    let second_hold = mail_connection(&identity, &email).await?;

    Ok(Ready {
        person,
        address,
        issuer,
        accounts,
        email,
        language,
        recovery,
        day_to_day,
        catcher,
        _second_hold: second_hold,
    })
}

/// The accounts that a new one replaces, and what the new one gets.
pub(crate) struct Replaced {
    /// Their IDs.
    pub(crate) accounts: Vec<String>,
    /// The email address and the language of the new account.
    pub(crate) email: String,
    pub(crate) language: String,
}

/// The accounts at the identity provider `issuer` that stand in the way of a new account for
/// `person`, whose address is `address`. A disabled one stops this.
pub(crate) async fn replaced(
    connection: &mut PgConnection,
    reader: &Accounts,
    person: Uuid,
    issuer: &str,
    address: &str,
) -> Result<Replaced, Failure> {
    let subjects = sqlx::query_scalar::<_, String>(
        "SELECT subject FROM person_identity WHERE person_id = $1 AND issuer = $2 \
         ORDER BY subject",
    )
    .bind(person)
    .bind(issuer);
    let linked = within(subjects.fetch_all(&mut *connection)).await?;
    if linked.is_empty() {
        return Err(Failure::NoAccount);
    }

    // A linked account can be gone: the identity provider removes one whose link ran out before
    // the person had a passkey again.
    let mut accounts = Vec::new();
    let mut found = None;
    for subject in &linked {
        // It becomes a part of an address.
        if !plain(subject) {
            return Err(Failure::NoAccount);
        }
        let path = format!("/auth/v1/users/{subject}");
        if let Some(user) = account(reader, &path).await? {
            accounts.push(subject.clone());
            found.get_or_insert(user);
        }
    }
    let text = |field: &str| found.as_ref()?[field].as_str().map(str::to_string);
    let email = text("email").unwrap_or_else(|| address.to_string());
    let language = match text("language") {
        Some(language) => language,
        None => config::default_language_from_environment()
            .ok()
            .flatten()
            .unwrap_or("en")
            .to_string(),
    };

    // A run that stopped half way can have left an account with the address, linked to nobody.
    let path = format!("/auth/v1/users/email/{}", invite::path_segment(&email));
    if let Some(user) = account(reader, &path).await? {
        let id = user["id"].as_str().filter(|id| plain(id));
        let id = id.ok_or(Failure::NoAccount)?.to_string();
        if !accounts.contains(&id) {
            let others = sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM person_identity WHERE issuer = $1 AND subject = $2",
            )
            .bind(issuer)
            .bind(&id);
            if user["account_type"] != "new" || within(others.fetch_one(connection)).await? > 0 {
                return Err(Failure::NoAccount);
            }
            accounts.push(id);
        }
    }
    Ok(Replaced {
        accounts,
        email,
        language,
    })
}

/// Whether `id` can be the ID of an account: letters and digits only.
fn plain(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The account at `path`, when there is one, asked for with the recovery key. A disabled one stops
/// the run: a new account in its place would lift that block.
async fn account(recovery: &Accounts, path: &str) -> Result<Option<Value>, Failure> {
    let (status, user) = send(recovery, Method::GET, path, "").await?;
    match status {
        StatusCode::OK => {
            let user: Value =
                serde_json::from_slice(&user).map_err(|_| Failure::ProviderRefused(status))?;
            match user["enabled"] == true {
                true => Ok(Some(user)),
                false => Err(Failure::Disabled),
            }
        }
        StatusCode::NOT_FOUND => Ok(None),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(Failure::RecoveryKeyRefused),
        _ => Err(Failure::ProviderRefused(status)),
    }
}

/// The person whom the command is for: an active administrator with the address `email`, or an
/// active person with it whose passkeys were reset.
async fn recoverable(
    connection: &mut PgConnection,
    email: &str,
    known: &mut Option<Uuid>,
) -> Result<Uuid, Failure> {
    let refused = match administrator(connection, email, known).await {
        Ok(person) => return Ok(person),
        Err(refused @ (Failure::NotAdministrator | Failure::NoAdministrator)) => refused,
        Err(failure) => return Err(failure),
    };
    let reset = sqlx::query_scalar::<_, Uuid>(
        "SELECT person.id FROM person \
         JOIN passkey_reset ON passkey_reset.person_id = person.id \
         WHERE lower(person.email) = $1 AND person.status = 'active'",
    )
    .bind(email);
    let person = within(reset.fetch_optional(connection))
        .await?
        .ok_or(refused)?;
    *known = Some(person);
    Ok(person)
}

/// The active person with the address `email` who may do what only an administrator may.
async fn administrator(
    connection: &mut PgConnection,
    email: &str,
    known: &mut Option<Uuid>,
) -> Result<Uuid, Failure> {
    let authorization = roles::authorization().map_err(|_| Failure::Permissions)?;
    // Those with the address come first.
    let persons = sqlx::query_as::<_, (Uuid, bool)>(
        "SELECT id, lower(email) = $1 FROM person WHERE status = 'active' \
         ORDER BY lower(email) = $1 DESC",
    )
    .bind(email);
    for (person, named) in within(persons.fetch_all(&mut *connection)).await? {
        if named {
            *known = Some(person);
        }
        let question = within(roles::question(connection, person, CAPABILITY)).await?;
        if authorization.decide(question).await.is_allowed() {
            return match named {
                true => {
                    *known = Some(person);
                    Ok(person)
                }
                false => Err(Failure::NotAdministrator),
            };
        }
    }
    Err(Failure::NoAdministrator)
}

/// A connection to the mail drop that keeps a mail to `email` for this run.
pub(crate) async fn mail_connection(identity: &Path, email: &str) -> Result<Catcher, Failure> {
    // The mail drop takes the day to day key.
    let key = fs::read_to_string(identity.join("keys/dusk")).map_err(|_| Failure::NotRunning)?;
    timeout(LIMIT, Catcher::open(key.trim(), email))
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or(Failure::NotRunning)
}

/// Puts a new account in the place of the person's account, and gets a link for it. Returns the
/// link and when it expires.
async fn recover(
    connection: &mut PgConnection,
    ready: &mut Ready,
) -> Result<(String, OffsetDateTime), Failure> {
    within(session::end_all(connection, ready.person, End::Recovery)).await?;
    remove_accounts(&ready.recovery, &ready.accounts).await?;
    let account = new_account(
        connection,
        &ready.day_to_day,
        &mut ready.catcher,
        ready.person,
        &ready.issuer,
        &ready.email,
        &ready.language,
    )
    .await?;
    // The mail goes to the mail drop, where only this run reads it.
    let provider = &ready.recovery.provider;
    send_link(provider, &mut ready.catcher, &ready.email, &account).await
}

/// Removes the accounts, each as a whole: with it go its passkeys, its sessions and every link
/// that was made for it before, which nothing else ends.
pub(crate) async fn remove_accounts(
    remover: &Accounts,
    accounts: &[String],
) -> Result<(), Failure> {
    for account in accounts {
        // The sessions first: this revokes their refresh tokens.
        remove(remover, &format!("/auth/v1/sessions/{account}")).await?;
        remove(remover, &format!("/auth/v1/users/{account}")).await?;
    }
    Ok(())
}

/// Makes a new account for the person, whose mails `catcher` gets a copy of, and links the person
/// to it. Returns its ID.
pub(crate) async fn new_account(
    connection: &mut PgConnection,
    day_to_day: &Accounts,
    catcher: &mut Catcher,
    person: Uuid,
    issuer: &str,
    email: &str,
    language: &str,
) -> Result<String, Failure> {
    let account = day_to_day
        .create(email, language)
        .await
        .map_err(|_| Failure::NotCreated)?;
    // The identity provider mails a link for every account it makes. That one lives for days, so
    // it is read here and used nowhere.
    let linked = match mailed_link(catcher, &account).await {
        // The person, with the role and the records, signs in with the new account from here on.
        Ok(_) => relink(connection, person, issuer, &account).await,
        Err(failure) => Err(failure),
    };
    if let Err(failure) = linked {
        // Nobody is to get that link after all. The next run removes an account that stays.
        let _ = day_to_day.delete(&account).await;
        return Err(failure);
    }
    Ok(account)
}

/// Has the identity provider mail a link that lasts 30 minutes to `email`, for its account
/// `account`. Returns the link, from the copy of the mail, and when it expires.
pub(crate) async fn send_link(
    provider: &Provider,
    catcher: &mut Catcher,
    email: &str,
    account: &str,
) -> Result<(String, OffsetDateTime), Failure> {
    // The identity provider mails a link to set up an account to anyone who asks for the address
    // and shows a proof of work.
    let (status, challenge) = provider
        .send(Method::POST, "/auth/v1/pow", None, "")
        .await
        .ok_or(Failure::ProviderSilent)?;
    let challenge = String::from_utf8(challenge)
        .ok()
        .filter(|_| status == StatusCode::OK)
        .ok_or(Failure::ProviderRefused(status))?;
    let proof = tokio::task::spawn_blocking(move || solve(&challenge))
        .await
        .ok()
        .flatten()
        .ok_or(Failure::ProviderRefused(status))?;
    let request = json!({ "email": email, "pow": proof }).to_string();
    let expires = OffsetDateTime::now_utc() + LINK_LIFETIME;
    let path = "/auth/v1/users/request_reset";
    let (status, _) = provider
        .send(Method::POST, path, None, request)
        .await
        .ok_or(Failure::ProviderSilent)?;
    if !status.is_success() {
        return Err(Failure::ProviderRefused(status));
    }
    let link = mailed_link(catcher, account).await?;
    Ok((link, expires))
}

/// Keeps until when the link of an open reset of `person` is valid.
pub(crate) async fn link_until(
    connection: &mut PgConnection,
    person: Uuid,
    expires: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE passkey_reset SET expires_at = $2 WHERE person_id = $1")
        .bind(person)
        .bind(expires)
        .execute(connection)
        .await?;
    Ok(())
}

/// The link in the next mail to the account `id` that has one.
async fn mailed_link(catcher: &mut Catcher, id: &str) -> Result<String, Failure> {
    timeout(MAIL_LIMIT, catcher.link(id))
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or(Failure::NoLink)
}

/// Removes what is at `path` at the identity provider, with the recovery key. That it is gone
/// already is as good.
async fn remove(recovery: &Accounts, path: &str) -> Result<(), Failure> {
    let (status, _) = send(recovery, Method::DELETE, path, "").await?;
    match status.is_success() || status == StatusCode::NOT_FOUND {
        true => Ok(()),
        false => Err(Failure::ProviderRefused(status)),
    }
}

/// Links the person to the account `account` of the identity provider `issuer`, and no longer to
/// any other of it.
async fn relink(
    connection: &mut PgConnection,
    person: Uuid,
    issuer: &str,
    account: &str,
) -> Result<(), Failure> {
    let relinked = async {
        let mut transaction = connection.begin().await?;
        sqlx::query("DELETE FROM person_identity WHERE person_id = $1 AND issuer = $2")
            .bind(person)
            .bind(issuer)
            .execute(&mut *transaction)
            .await?;
        sqlx::query("INSERT INTO person_identity (issuer, subject, person_id) VALUES ($1, $2, $3)")
            .bind(issuer)
            .bind(account)
            .bind(person)
            .execute(&mut *transaction)
            .await?;
        // An open reset of the passkeys now waits for this account, which has no link yet.
        sqlx::query(
            "UPDATE passkey_reset SET account = $2, expires_at = NULL WHERE person_id = $1",
        )
        .bind(person)
        .bind(account)
        .execute(&mut *transaction)
        .await?;
        // Its links are told from those of a removed invitation by this.
        sqlx::query("INSERT INTO recovery_account (account) VALUES ($1)")
            .bind(account)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await
    };
    within(relinked).await
}

/// A request to the identity provider with the recovery key.
async fn send(
    recovery: &Accounts,
    method: Method,
    path: &str,
    json: &str,
) -> Result<(StatusCode, Vec<u8>), Failure> {
    recovery
        .provider
        .send(method, path, Some(&recovery.key), json)
        .await
        .ok_or(Failure::ProviderSilent)
}

/// The proof of work for a challenge of the identity provider, which names its difficulty in bits:
/// four counters, each of which gives the text up to it a SHA-256 hash that starts with two zero
/// bits fewer than that.
fn solve(challenge: &str) -> Option<String> {
    let difficulty: u32 = challenge.split(':').nth(1)?.parse().ok()?;
    // More would take too long.
    let zeros = difficulty
        .checked_sub(2)
        .filter(|zeros| (1..=26).contains(zeros))?;
    let mut proof = challenge.to_string();
    for round in 0..4 {
        if round > 0 {
            proof.push(':');
        }
        let so_far = Sha256::new_with_prefix(&proof);
        let counter = (0..u32::MAX).find(|counter| {
            let hash = so_far.clone().chain_update(counter.to_string()).finalize();
            let start = hash
                .iter()
                .take(4)
                .fold(0, |all, &byte| all << 8 | u32::from(byte));
            start.leading_zeros() >= zeros
        })?;
        proof.push_str(&counter.to_string());
    }
    Some(proof)
}

/// Adds the run to the security events. It names the person by ID only.
async fn record(
    connection: &mut PgConnection,
    outcome: &str,
    person: Option<Uuid>,
) -> Result<(), Failure> {
    let mut payload = json!({ "outcome": outcome });
    if let Some(person) = person {
        payload["person"] = person.to_string().into();
    }
    let event = Event {
        action: security_events::ACCOUNT_RECOVERY,
        // Nobody is signed in on the host's console.
        actor: None,
        initiator: None,
        payload,
    };
    let written = async {
        let mut transaction = connection.begin().await?;
        security_events::write(&mut transaction, event).await?;
        transaction.commit().await
    };
    within(written).await.map_err(|_| Failure::NoEvent)
}

/// The result of a request to the database, when it comes in time. The database's own message is
/// left out: it can quote a value.
async fn within<T>(
    request: impl std::future::Future<Output = Result<T, sqlx::Error>>,
) -> Result<T, Failure> {
    timeout(LIMIT, request)
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or(Failure::Database)
}

fn written(moment: OffsetDateTime, dutch: bool) -> String {
    let format = match dutch {
        true => format_description!("[year]-[month]-[day] om [hour]:[minute] UTC"),
        false => format_description!("[year]-[month]-[day] at [hour]:[minute] UTC"),
    };
    // `now_utc` is in UTC already.
    moment.format(format).unwrap_or_else(|_| moment.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tests::Postgres17;

    #[tokio::test]
    async fn only_administrators_and_people_who_were_reset_get_a_link() {
        let postgres = Postgres17::start().await;
        let mut connection = postgres.connect().await;
        for (name, role, status, reset) in [
            ("admin", "administrator", "active", false),
            ("member", "member", "active", false),
            ("reset", "member", "active", true),
            ("gone", "member", "suspended", true),
        ] {
            sqlx::query(
                "WITH new AS (INSERT INTO person (email, status) \
                     VALUES ($1 || '@example.test', $3) RETURNING id), \
                 given AS (INSERT INTO role_assignment (person_id, role) \
                     SELECT id, $2 FROM new) \
                 INSERT INTO passkey_reset (person_id) SELECT id FROM new WHERE $4",
            )
            .bind(name)
            .bind(role)
            .bind(status)
            .bind(reset)
            .execute(&mut connection)
            .await
            .unwrap();
        }
        for (name, allowed) in [
            ("admin", true),
            ("member", false),
            ("reset", true),
            ("gone", false),
            ("nobody", false),
        ] {
            let address = format!("{name}@example.test");
            let mut known = None;
            let person = recoverable(&mut connection, &address, &mut known).await;
            match allowed {
                true => assert!(
                    matches!(person, Ok(person) if known == Some(person)),
                    "{name}"
                ),
                false => assert!(matches!(person, Err(Failure::NotAdministrator)), "{name}"),
            }
        }
    }
}
