//! The sessions the server keeps, and whether one still gives access. Asked on every request:
//! the person's status and the account at the identity provider count at that moment.
//! See docs/sign-in.md.

use std::time::Duration;

use sha2::{Digest, Sha256};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::{
    security_events::{self, Event},
    security_settings,
};

/// Why there is no access.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    /// No session is known.
    NoSession,
    /// The session is older than it may get.
    Expired,
    /// The session was ended, or its person may not come in.
    Revoked,
    /// The person is suspended.
    Suspended,
}

impl Refusal {
    /// As the client gets it.
    pub fn reason(self) -> &'static str {
        match self {
            Self::NoSession => "none",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
            Self::Suspended => "suspended",
        }
    }
}

/// Why a session ended, as its record keeps it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    /// It reached its stated length.
    Expired,
    /// The identity provider no longer has the account, or it is disabled.
    Account,
    PersonSuspended,
    PersonRemoved,
    /// The person is no longer linked to the account.
    LinkRemoved,
    /// The identity provider refused to renew it, or gave nothing to renew it with.
    RefreshRefused,
    /// A renewal gave no ID token that says the person used MFA.
    MfaMissing,
    /// The person signed out.
    SignedOut,
    /// `dusk recover` was run for the person.
    Recovery,
    /// MFA was turned on again, and the session was made without it.
    MfaRequired,
    /// An administrator reset the person's passkeys.
    PasskeysReset,
}

impl End {
    fn reason(self) -> &'static str {
        match self {
            Self::Expired => "expired",
            Self::Account => "account_unavailable",
            Self::PersonSuspended => "person_suspended",
            Self::PersonRemoved => "person_removed",
            Self::LinkRemoved => "link_removed",
            Self::RefreshRefused => "refresh_refused",
            Self::MfaMissing => "mfa_missing",
            Self::SignedOut => "signed_out",
            Self::Recovery => "recovery",
            Self::MfaRequired => "mfa_required",
            Self::PasskeysReset => "passkeys_reset",
        }
    }
}

/// The person of a session that the database still allows.
pub struct Person {
    pub id: Uuid,
    pub email: String,
    /// The account at the identity provider.
    pub subject: String,
    /// Whether the session is to be renewed at the identity provider before it gives access.
    pub renewal_due: bool,
    /// The language the person chose, if any.
    pub language: Option<String>,
}

/// What the identity provider gave at sign in.
pub struct SignedIn {
    pub access_token: String,
    pub id_token: String,
    pub refresh_token: Option<String>,
    /// How long until the session is due for renewal.
    pub renew_after: Duration,
    /// The authentication methods the person used.
    pub methods: Vec<String>,
    /// The identity provider's own session.
    pub provider_session: Option<String>,
    /// Whether the person used the passkey in this very sign in.
    pub with_passkey: bool,
}

/// What renewing a session takes.
pub struct Due {
    pub subject: String,
    pub refresh_token: Option<String>,
}

/// What the identity provider gave at a renewal. A token it left out stays as it was.
pub struct Renewed {
    pub access_token: String,
    pub id_token: Option<String>,
    pub refresh_token: Option<String>,
    pub renew_after: Duration,
}

/// What ending a signed out session at the identity provider takes.
pub struct ProviderEnd {
    session: Vec<u8>,
    /// The identity provider's own session.
    pub provider_session: Option<String>,
    pub refresh_token: Option<String>,
}

/// A value for a new cookie: 256 random bits.
fn new_value() -> String {
    hex(&rand::random::<[u8; 32]>())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What the database holds of a cookie's value, so that reading it gives nobody a session.
pub fn hash(value: &str) -> Vec<u8> {
    Sha256::digest(value.as_bytes()).to_vec()
}

/// Makes a session for the person linked to `issuer` and `subject`, when that person is active.
/// Returns the value for the cookie. Nothing about persons changes here. The security settings
/// say how long the session lasts, and whether one without MFA is made at all.
pub async fn create(
    connection: &mut PgConnection,
    issuer: &str,
    subject: &str,
    signed_in: &SignedIn,
) -> Result<Result<String, Refusal>, sqlx::Error> {
    let mut transaction = connection.begin().await?;
    // First, and held until the session is made: a change of the settings waits, and then also
    // ends this session when it is to.
    let settings = security_settings::hold(&mut transaction).await?;
    // The person's row is held too: a suspension waits, and then ends this session.
    let person = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT person.id, person.status FROM person_identity \
         JOIN person ON person.id = person_identity.person_id \
         WHERE person_identity.issuer = $1 AND person_identity.subject = $2 \
         FOR SHARE OF person",
    )
    .bind(issuer)
    .bind(subject)
    .fetch_optional(&mut *transaction)
    .await?;
    let person = match person {
        Some((id, status)) if status == "active" => id,
        Some((_, status)) if status == "suspended" => return Ok(Err(Refusal::Suspended)),
        _ => return Ok(Err(Refusal::Revoked)),
    };
    if settings.mfa_required && !signed_in.methods.iter().any(|method| method == "mfa") {
        return Ok(Err(Refusal::Revoked));
    }
    // Asked again now that the person is held: a reset of their passkeys can have replaced the
    // account while this sign in waited. During one, only the new account signs the person in.
    let may_sign_in: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM person_identity \
             WHERE issuer = $1 AND subject = $2 AND person_id = $3) \
         AND NOT EXISTS (SELECT FROM passkey_reset \
             WHERE person_id = $3 AND account IS DISTINCT FROM $2)",
    )
    .bind(issuer)
    .bind(subject)
    .bind(person)
    .fetch_one(&mut *transaction)
    .await?;
    if !may_sign_in {
        return Ok(Err(Refusal::Revoked));
    }
    // The person has enrolled again.
    sqlx::query("DELETE FROM passkey_reset WHERE person_id = $1")
        .bind(person)
        .execute(&mut *transaction)
        .await?;
    // Kept for a day after they expire, so that the person is told why.
    sqlx::query("DELETE FROM session WHERE expires_at < clock_timestamp() - interval '1 day'")
        .execute(&mut *transaction)
        .await?;
    let value = new_value();
    // `now()` is one moment for the whole transaction: the session ends exactly the maximum
    // length after its issue.
    sqlx::query(
        "INSERT INTO session (token_hash, issuer, subject, person_id, access_token, id_token, \
         refresh_token, issued_at, expires_at, last_seen_at, renew_at, auth_methods, \
         provider_session, passkey_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, now(), now() + make_interval(hours => $12), now(), \
         now() + make_interval(secs => $8), $9, $10, CASE WHEN $11 THEN now() END)",
    )
    .bind(hash(&value))
    .bind(issuer)
    .bind(subject)
    .bind(person)
    .bind(&signed_in.access_token)
    .bind(&signed_in.id_token)
    .bind(&signed_in.refresh_token)
    .bind(signed_in.renew_after.as_secs_f64())
    .bind(&signed_in.methods)
    .bind(&signed_in.provider_session)
    .bind(signed_in.with_passkey)
    .bind(settings.session_hours)
    .execute(&mut *transaction)
    .await?;
    let signed = Event {
        action: security_events::PERSON_SIGNED_IN,
        actor: Some(person),
        initiator: None,
        payload: serde_json::json!({}),
    };
    security_events::write(&mut transaction, signed).await?;
    transaction.commit().await?;
    Ok(Ok(value))
}

/// The person of the session with the cookie value `value`, when the database allows it. A
/// session that it does not allow is ended. Without a value it still asks the database: without
/// that nobody knows about sessions.
pub async fn check(
    connection: &mut PgConnection,
    value: Option<&str>,
) -> Result<Result<Person, Refusal>, sqlx::Error> {
    type Row = (
        Option<String>,
        bool,
        bool,
        String,
        Option<Uuid>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let session = hash(value.unwrap_or_default());
    let row = sqlx::query_as::<_, Row>(
        "SELECT session.end_reason, session.expires_at <= clock_timestamp(), \
         session.renew_at <= clock_timestamp(), session.subject, \
         person.id, person.email, person.status, person.language FROM session \
         LEFT JOIN person_identity AS link ON link.issuer = session.issuer \
             AND link.subject = session.subject AND link.person_id = session.person_id \
         LEFT JOIN person ON person.id = link.person_id \
         WHERE session.token_hash = $1",
    )
    .bind(&session)
    .fetch_optional(&mut *connection)
    .await?;
    let Some((ended, expired, renewal_due, subject, id, email, status, language)) = row else {
        return Ok(Err(Refusal::NoSession));
    };
    // After a sign out the cookie is worth nothing, whatever is true of its person.
    if ended.as_deref() == Some(End::SignedOut.reason()) {
        return Ok(Err(Refusal::NoSession));
    }
    let (refusal, why) = match (status.as_deref(), id, email) {
        (Some("suspended"), ..) => (Refusal::Suspended, End::PersonSuspended),
        (Some("active"), Some(id), Some(email)) => match ended {
            // The person is told the same at every later request.
            Some(reason) if reason == End::Expired.reason() => return Ok(Err(Refusal::Expired)),
            Some(_) => return Ok(Err(Refusal::Revoked)),
            None if expired => (Refusal::Expired, End::Expired),
            None => {
                sqlx::query(
                    "UPDATE session SET last_seen_at = clock_timestamp() WHERE token_hash = $1",
                )
                .bind(&session)
                .execute(&mut *connection)
                .await?;
                return Ok(Ok(Person {
                    id,
                    email,
                    subject,
                    renewal_due,
                    language,
                }));
            }
        },
        (Some(_), ..) => (Refusal::Revoked, End::PersonRemoved),
        (None, ..) => (Refusal::Revoked, End::LinkRemoved),
    };
    end(connection, &session, why).await?;
    Ok(Err(refusal))
}

/// What renewing `session` takes, when it is still to be renewed.
pub async fn due(
    connection: &mut PgConnection,
    session: &[u8],
) -> Result<Option<Due>, sqlx::Error> {
    let due = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT subject, refresh_token FROM session WHERE token_hash = $1 \
         AND ended_at IS NULL AND expires_at > clock_timestamp() \
         AND renew_at <= clock_timestamp()",
    )
    .bind(session)
    .fetch_optional(connection)
    .await?;
    Ok(due.map(|(subject, refresh_token)| Due {
        subject,
        refresh_token,
    }))
}

/// Keeps what a renewal gave. The session's end stays where it is. When the person signed out
/// while it ran, the new tokens are to be ended at the identity provider too.
pub async fn renew(
    connection: &mut PgConnection,
    session: &[u8],
    renewed: &Renewed,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE session SET access_token = $2, id_token = COALESCE($3, id_token), \
         refresh_token = COALESCE($4, refresh_token), \
         renew_at = clock_timestamp() + make_interval(secs => $5), \
         provider_end_due = ended_at IS NOT NULL \
         WHERE token_hash = $1 AND (ended_at IS NULL OR end_reason = $6)",
    )
    .bind(session)
    .bind(&renewed.access_token)
    .bind(&renewed.id_token)
    .bind(&renewed.refresh_token)
    .bind(renewed.renew_after.as_secs_f64())
    .bind(End::SignedOut.reason())
    .execute(connection)
    .await?;
    Ok(())
}

/// Ends the session because its person signed out, and notes that the identity provider is to
/// end its side. An end that is there already stays. `None`: no such session.
pub async fn sign_out(
    connection: &mut PgConnection,
    session: &[u8],
) -> Result<Option<ProviderEnd>, sqlx::Error> {
    // One statement: the end is never recorded without what is left to do.
    let row = sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "UPDATE session SET \
         ended_at = COALESCE(ended_at, LEAST(expires_at, clock_timestamp())), \
         end_reason = COALESCE(end_reason, \
             CASE WHEN expires_at <= clock_timestamp() THEN $2 ELSE $3 END), \
         provider_end_due = true \
         WHERE token_hash = $1 RETURNING provider_session, refresh_token",
    )
    .bind(session)
    .bind(End::Expired.reason())
    .bind(End::SignedOut.reason())
    .fetch_optional(connection)
    .await?;
    Ok(row.map(|(provider_session, refresh_token)| ProviderEnd {
        session: session.to_vec(),
        provider_session,
        refresh_token,
    }))
}

/// The sessions that the identity provider is still to end.
pub async fn pending_ends(connection: &mut PgConnection) -> Result<Vec<ProviderEnd>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (Vec<u8>, Option<String>, Option<String>)>(
        "SELECT token_hash, provider_session, refresh_token FROM session WHERE provider_end_due",
    )
    .fetch_all(connection)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(session, provider_session, refresh_token)| ProviderEnd {
            session,
            provider_session,
            refresh_token,
        })
        .collect())
}

/// Records that the identity provider has ended its side. Not when a renewal brought a newer
/// refresh token meanwhile.
pub async fn ended_at_provider(
    connection: &mut PgConnection,
    end: &ProviderEnd,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE session SET provider_end_due = false \
         WHERE token_hash = $1 AND refresh_token IS NOT DISTINCT FROM $2",
    )
    .bind(&end.session)
    .bind(&end.refresh_token)
    .execute(connection)
    .await?;
    Ok(())
}

/// Ends every session of the person. An end that is there already stays.
pub async fn end_all(
    connection: &mut PgConnection,
    person: Uuid,
    why: End,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE session SET ended_at = LEAST(expires_at, clock_timestamp()), \
         end_reason = CASE WHEN expires_at <= clock_timestamp() THEN $2 ELSE $3 END \
         WHERE person_id = $1 AND ended_at IS NULL",
    )
    .bind(person)
    .bind(End::Expired.reason())
    .bind(why.reason())
    .execute(connection)
    .await?;
    Ok(())
}

/// Ends every session that was made without MFA. An end that is there already stays.
pub async fn end_without_mfa(connection: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE session SET ended_at = LEAST(expires_at, clock_timestamp()), \
         end_reason = CASE WHEN expires_at <= clock_timestamp() THEN $1 ELSE $2 END \
         WHERE ended_at IS NULL AND NOT ('mfa' = ANY (auth_methods))",
    )
    .bind(End::Expired.reason())
    .bind(End::MfaRequired.reason())
    .execute(connection)
    .await?;
    Ok(())
}

/// Ends the session for good. The first end stays. One that is past its stated length ended
/// then, whatever is noticed later.
pub async fn end(
    connection: &mut PgConnection,
    session: &[u8],
    why: End,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE session SET ended_at = LEAST(expires_at, clock_timestamp()), \
         end_reason = CASE WHEN expires_at <= clock_timestamp() THEN $2 ELSE $3 END \
         WHERE token_hash = $1 AND ended_at IS NULL",
    )
    .bind(session)
    .bind(End::Expired.reason())
    .bind(why.reason())
    .execute(connection)
    .await?;
    Ok(())
}
