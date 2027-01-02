//! Security events: a chain without gaps, in which each hash covers the one before, so that a
//! change or a removal shows. The application database role can only add to it. A payload never
//! holds a secret, a link, a token, a key or an email address: rows cannot be erased.
//! See docs/security-events.md, which says how each hash is made.

use std::sync::OnceLock;

use futures::TryStreamExt;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::authorization::roles;

/// The action keys.
pub const INVITATION_SENT: &str = "invitation.sent";
pub const INVITATION_RESENT: &str = "invitation.resent";
pub const INVITATION_REMOVED: &str = "invitation.removed";
pub const INVITATION_ACCEPTED: &str = "invitation.accepted";
pub const ACCOUNT_RECOVERY: &str = "account.recovery";
pub const PERSON_SIGNED_IN: &str = "person.signed_in";
pub const CHAIN_CHECKED: &str = "chain.checked";
pub const CHECKPOINT_EXPORTED: &str = "checkpoint.exported";
pub const DEFAULT_LANGUAGE_CHANGED: &str = "default_language.changed";
pub const ORGANIZATION_SET_UP: &str = "organization.set_up";
pub const ORGANIZATION_CHANGED: &str = "organization.changed";
pub const INVITATION_LIMIT_ON: &str = "invitation_limit.turned_on";
pub const INVITATION_LIMIT_OFF: &str = "invitation_limit.turned_off";
pub const MFA_REQUIREMENT_CHANGED: &str = "mfa_requirement.changed";
pub const CONFIRMATION_STRENGTH_CHANGED: &str = "confirmation_strength.changed";
pub const SESSION_LENGTH_CHANGED: &str = "session_length.changed";
pub const RISK_ADDED: &str = "risk.added";
pub const RISK_CHANGED: &str = "risk.changed";
pub const SAFEGUARD_ADDED: &str = "safeguard.added";
pub const SAFEGUARD_CHANGED: &str = "safeguard.changed";
pub const SAFEGUARD_LINKED: &str = "safeguard.linked";
pub const SAFEGUARD_UNLINKED: &str = "safeguard.unlinked";
pub const CHECK_APPLIED: &str = "check.applied";
pub const CHECK_ASSESSED: &str = "check.assessed";
pub const ROLE_CHANGED: &str = "role.changed";
pub const PERSON_SUSPENDED: &str = "person.suspended";
pub const PERSON_RESTORED: &str = "person.restored";
pub const PERSON_REMOVED: &str = "person.removed";
pub const ITEMS_REASSIGNED: &str = "items.reassigned";
pub const PACK_INSTALLED: &str = "pack.installed";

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
    let (last, previous_hash) = newest(transaction).await?;
    let sequence = last + 1;
    let occurred_at = now();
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

/// The number and the hash of the newest event, or 0 and 32 zero bytes without one. No other
/// writer adds an event until the transaction ends.
pub async fn newest(
    transaction: &mut Transaction<'_, Postgres>,
) -> Result<(i64, Vec<u8>), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK)
        .execute(&mut **transaction)
        .await?;
    // Read after the lock, so it sees what the writer before committed.
    let newest = sqlx::query_as::<_, (i64, Vec<u8>)>(
        "SELECT sequence, hash FROM security_event ORDER BY sequence DESC LIMIT 1",
    )
    .fetch_optional(&mut **transaction)
    .await?;
    Ok(newest.unwrap_or_else(|| (0, vec![0; 32])))
}

/// The time now, in whole microseconds, which is what the database keeps.
pub fn now() -> OffsetDateTime {
    let now = OffsetDateTime::now_utc();
    now - time::Duration::nanoseconds(i64::from(now.nanosecond() % 1000))
}

/// What a check of the chain found. A number that fails is the first one that does.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// The chain is whole, with this many events.
    Verified(i64),
    /// The event, its payload or its link to the one before is not what was written.
    Changed(i64),
    /// There is no event with this number, and there are later ones or its payload.
    Gap(i64),
}

impl Verdict {
    /// The payload of the event that records the check.
    pub fn payload(self) -> Value {
        match self {
            Self::Verified(events) => json!({ "result": "verified", "events": events }),
            Self::Changed(sequence) => json!({ "result": "changed", "sequence": sequence }),
            Self::Gap(sequence) => json!({ "result": "gap", "sequence": sequence }),
        }
    }
}

/// A number of the chain as the database has it. A column is empty only after a change.
#[derive(sqlx::FromRow)]
struct Link {
    sequence: i64,
    /// Whether the event is there, and not only a payload with its number.
    recorded: bool,
    /// In microseconds since 1970, as text: also a time that no program can hold.
    microseconds: Option<String>,
    actor: Option<String>,
    initiator: Option<String>,
    action: Option<String>,
    policy_version: Option<String>,
    payload_hash: Option<Vec<u8>>,
    previous_hash: Option<Vec<u8>>,
    hash: Option<Vec<u8>>,
    content: Option<String>,
}

impl Link {
    /// Whether the hashes are what the row gives, after an event with the hash `previous`.
    fn fits(&self, previous: &[u8]) -> bool {
        let content = self.content.as_ref();
        let payload_hash = content.map(|content| Sha256::digest(content.as_bytes()).to_vec());
        let hash = chain_hash([
            Some(self.sequence.to_string().as_bytes()),
            self.microseconds.as_deref().map(str::as_bytes),
            self.actor.as_deref().map(str::as_bytes),
            self.initiator.as_deref().map(str::as_bytes),
            self.action.as_deref().map(str::as_bytes),
            self.policy_version.as_deref().map(str::as_bytes),
            self.payload_hash.as_deref(),
            self.previous_hash.as_deref(),
        ]);
        payload_hash.is_some()
            && payload_hash == self.payload_hash
            && self.previous_hash.as_deref() == Some(previous)
            && self.hash == Some(hash)
    }
}

/// Recomputes every hash of the chain and checks that no number is missing. It only reads, in one
/// statement, so events that are written meanwhile are no part of it.
pub async fn verify(connection: &mut PgConnection) -> Result<Verdict, sqlx::Error> {
    let (verdict, _) = verify_through(connection, i64::MAX).await?;
    Ok(verdict)
}

/// [`verify`] for the events up to the number `last`. Also gives the hash of the newest event
/// that it found whole.
pub async fn verify_through(
    connection: &mut PgConnection,
    last: i64,
) -> Result<(Verdict, Vec<u8>), sqlx::Error> {
    // With the payloads too: one without its event shows that the event was removed.
    let mut links = sqlx::query_as::<_, Link>(
        "SELECT sequence, e.sequence IS NOT NULL AS recorded, \
         trunc(extract(epoch FROM occurred_at) * 1000000)::text AS microseconds, \
         actor_id::text AS actor, initiator_id::text AS initiator, action, policy_version, \
         payload_hash, previous_hash, hash, content \
         FROM security_event e FULL JOIN security_event_payload p USING (sequence) \
         WHERE sequence <= $1 ORDER BY sequence",
    )
    .bind(last)
    .fetch(connection);
    let mut events = 0;
    let mut previous = vec![0; 32];
    while let Some(link) = links.try_next().await? {
        let expected = events + 1;
        if link.sequence > expected || !link.recorded {
            return Ok((Verdict::Gap(expected), previous));
        }
        if link.sequence < expected || !link.fits(&previous) {
            return Ok((Verdict::Changed(link.sequence), previous));
        }
        events = expected;
        previous = link.hash.unwrap_or_default();
    }
    Ok((Verdict::Verified(events), previous))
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
