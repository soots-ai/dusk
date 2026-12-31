//! The sessions the server keeps, and whether one still gives access. Asked on every request:
//! the person's status and the account at the identity provider count at that moment.
//! See docs/sign-in.md.

use sha2::{Digest, Sha256};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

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

/// The person of a session that the database still allows.
pub struct Person {
    pub id: Uuid,
    pub email: String,
    /// The account at the identity provider.
    pub subject: String,
}

/// What the identity provider gave at sign in.
pub struct Tokens {
    pub access_token: String,
    pub id_token: String,
    pub refresh_token: Option<String>,
}

/// A value for a new cookie: 256 random bits.
fn new_value() -> String {
    hex(&rand::random::<[u8; 32]>())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What the database holds of a cookie's value, so that reading it gives nobody a session.
fn hash(value: &str) -> Vec<u8> {
    Sha256::digest(value.as_bytes()).to_vec()
}

/// Makes a session for the person linked to `issuer` and `subject`, when that person is active.
/// Returns the value for the cookie. Nothing about persons changes.
pub async fn create(
    connection: &mut PgConnection,
    issuer: &str,
    subject: &str,
    tokens: &Tokens,
) -> Result<Result<String, Refusal>, sqlx::Error> {
    let mut transaction = connection.begin().await?;
    let person = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT person.id, person.status FROM person_identity \
         JOIN person ON person.id = person_identity.person_id \
         WHERE person_identity.issuer = $1 AND person_identity.subject = $2",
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

    // Kept for a day after they expire, so that the person is told why.
    sqlx::query("DELETE FROM session WHERE expires_at < clock_timestamp() - interval '1 day'")
        .execute(&mut *transaction)
        .await?;
    let value = new_value();
    sqlx::query(
        "INSERT INTO session (token_hash, issuer, subject, person_id, access_token, id_token, \
         refresh_token, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, clock_timestamp() + interval '12 hours')",
    )
    .bind(hash(&value))
    .bind(issuer)
    .bind(subject)
    .bind(person)
    .bind(&tokens.access_token)
    .bind(&tokens.id_token)
    .bind(&tokens.refresh_token)
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(Ok(value))
}

/// The person of the session with the cookie value `value`, when the database allows it.
/// Without a value it still asks the database: without that nobody knows about sessions.
pub async fn check(
    connection: &mut PgConnection,
    value: Option<&str>,
) -> Result<Result<Person, Refusal>, sqlx::Error> {
    type Row = (
        bool,
        bool,
        String,
        Option<Uuid>,
        Option<String>,
        Option<String>,
    );
    let row = sqlx::query_as::<_, Row>(
        "SELECT session.ended, session.expires_at <= clock_timestamp(), session.subject, \
         person.id, person.email, person.status FROM session \
         LEFT JOIN person_identity AS link ON link.issuer = session.issuer \
             AND link.subject = session.subject AND link.person_id = session.person_id \
         LEFT JOIN person ON person.id = link.person_id \
         WHERE session.token_hash = $1",
    )
    .bind(hash(value.unwrap_or_default()))
    .fetch_optional(&mut *connection)
    .await?;
    let Some((ended, expired, subject, id, email, status)) = row else {
        return Ok(Err(Refusal::NoSession));
    };
    let refusal = match (status.as_deref(), id, email) {
        (Some("suspended"), ..) => Refusal::Suspended,
        (Some("active"), Some(id), Some(email)) if !ended => {
            return Ok(if expired {
                Err(Refusal::Expired)
            } else {
                Ok(Person { id, email, subject })
            });
        }
        _ => Refusal::Revoked,
    };
    end(connection, value.unwrap_or_default()).await?;
    Ok(Err(refusal))
}

/// Ends the session for good.
pub async fn end(connection: &mut PgConnection, value: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE session SET ended = true WHERE token_hash = $1")
        .bind(hash(value))
        .execute(connection)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{hash, new_value};

    #[test]
    fn each_session_value_is_new_and_the_database_gets_another() {
        let value = new_value();
        assert_eq!(value.len(), 64, "{value}");
        assert_ne!(value, new_value());
        assert_ne!(hash(&value), value.as_bytes());
    }
}
