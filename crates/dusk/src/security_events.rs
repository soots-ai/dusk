//! Security events: a chain without gaps, in which each hash covers the one before, so that a
//! change or a removal shows. The application database role can only add to it. A payload never
//! holds a secret, a link, a token, a key or an email address: rows cannot be erased.
//! See docs/security-events.md, which says how each hash is made.

use std::sync::OnceLock;

use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::authorization::roles;

/// The action keys.
pub const INVITATION_SENT: &str = "invitation.sent";
pub const PERSON_SIGNED_IN: &str = "person.signed_in";

/// The database lock that lets one transaction at a time add to the chain.
const LOCK: i64 = 0x6475_736b_6576_6e74;

/// What happened.
pub struct Event {
    pub action: &'static str,
    /// The acting person. None when nobody is signed in, as on the host's console.
    pub actor: Option<Uuid>,
    /// The person who started it, kept only when that is not the acting person.
    pub initiator: Option<Uuid>,
    pub payload: Value,
}

/// Adds `event` to the chain, in the transaction of the change it records: both are committed or
/// neither is. Other writers wait until the transaction ends, so call this last.
pub async fn write(
    transaction: &mut Transaction<'_, Postgres>,
    event: Event,
) -> Result<(), sqlx::Error> {
    let policy_version = policy_version()?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK)
        .execute(&mut **transaction)
        .await?;
    // Read after the lock, so it sees what the writer before committed.
    let last = sqlx::query_as::<_, (i64, Vec<u8>)>(
        "SELECT sequence, hash FROM security_event ORDER BY sequence DESC LIMIT 1",
    )
    .fetch_optional(&mut **transaction)
    .await?;
    let (sequence, previous_hash) = match last {
        Some((sequence, hash)) => (sequence + 1, hash),
        None => (1, vec![0; 32]),
    };

    // Whole microseconds, which is what the database keeps.
    let now = OffsetDateTime::now_utc();
    let occurred_at = now - time::Duration::nanoseconds(i64::from(now.nanosecond() % 1000));
    let initiator = event.initiator.filter(|id| Some(*id) != event.actor);
    let content = event.payload.to_string();
    let payload_hash = Sha256::digest(content.as_bytes()).to_vec();
    let hash = chain_hash([
        Some(sequence.to_string().as_bytes()),
        Some(
            (occurred_at.unix_timestamp_nanos() / 1000)
                .to_string()
                .as_bytes(),
        ),
        event
            .actor
            .map(|id| id.to_string())
            .as_deref()
            .map(str::as_bytes),
        initiator
            .map(|id| id.to_string())
            .as_deref()
            .map(str::as_bytes),
        Some(event.action.as_bytes()),
        Some(policy_version.as_bytes()),
        Some(&payload_hash),
        Some(&previous_hash),
    ]);

    sqlx::query(
        "INSERT INTO security_event (sequence, occurred_at, actor_id, initiator_id, action, \
         policy_version, payload_hash, previous_hash, hash) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(sequence)
    .bind(occurred_at)
    .bind(event.actor)
    .bind(initiator)
    .bind(event.action)
    .bind(policy_version)
    .bind(&payload_hash)
    .bind(&previous_hash)
    .bind(hash)
    .execute(&mut **transaction)
    .await?;
    sqlx::query("INSERT INTO security_event_payload (sequence, content) VALUES ($1, $2)")
        .bind(sequence)
        .bind(content)
        .execute(&mut **transaction)
        .await?;
    Ok(())
}

/// SHA-256 over the fields in their order, each after its length, so that no two lists of fields
/// give the same bytes. An empty column has the length 0xFFFFFFFF and no bytes.
fn chain_hash(fields: [Option<&[u8]>; 8]) -> Vec<u8> {
    let mut hash = Sha256::new();
    for field in fields {
        let length = field.map_or(u32::MAX, |bytes| bytes.len() as u32);
        hash.update(length.to_be_bytes());
        hash.update(field.unwrap_or_default());
    }
    hash.finalize().to_vec()
}

/// The version of the policies that the server ships.
fn policy_version() -> Result<&'static str, sqlx::Error> {
    static VERSION: OnceLock<String> = OnceLock::new();
    if let Some(version) = VERSION.get() {
        return Ok(version);
    }
    let shipped =
        roles::authorization().map_err(|error| sqlx::Error::Configuration(error.into()))?;
    Ok(VERSION.get_or_init(|| shipped.policy_version().to_string()))
}

#[cfg(test)]
mod tests;
