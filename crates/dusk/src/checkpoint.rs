//! A checkpoint of the chain of security events: the number and the hash of its newest event, and
//! when and by whom they were exported. A copy kept outside the database shows later that the
//! chain was written again. See docs/security-events.md.

use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{Connection, PgConnection};
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::{
    security_events::{self, Event, Verdict},
    session,
};

/// What an exported file holds.
#[derive(Serialize)]
pub struct Checkpoint {
    sequence: i64,
    /// In 64 lower case hexadecimal digits.
    hash: String,
    /// In UTC, to the microsecond.
    time: String,
    /// The `id` of the person.
    exported_by: String,
}

/// Adds a checkpoint of the newest event to the table and the export to the chain: both or
/// neither. The checkpoint is of the event before the one that records the export.
pub async fn export(
    connection: &mut PgConnection,
    person: Uuid,
) -> Result<Checkpoint, sqlx::Error> {
    let mut transaction = connection.begin().await?;
    let (sequence, hash) = security_events::newest(&mut transaction).await?;
    let exported_at = security_events::now();
    let time = exported_at
        .format(&Rfc3339)
        .map_err(|error| sqlx::Error::Encode(error.into()))?;
    sqlx::query(
        "INSERT INTO checkpoint (sequence, hash, exported_at, exported_by) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(sequence)
    .bind(&hash)
    .bind(exported_at)
    .bind(person)
    .execute(&mut *transaction)
    .await?;
    let exported = Event {
        action: security_events::CHECKPOINT_EXPORTED,
        actor: Some(person),
        initiator: None,
        payload: json!({}),
    };
    security_events::write(&mut transaction, exported).await?;
    transaction.commit().await?;
    Ok(Checkpoint {
        sequence,
        hash: session::hex(&hash),
        time,
        exported_by: person.to_string(),
    })
}

/// What a file claims about the chain.
#[derive(Deserialize)]
pub struct Claim {
    pub sequence: i64,
    hash: String,
}

impl Claim {
    /// The claim of the text of a checkpoint file. `None`: it is no checkpoint.
    pub fn parse(file: &str) -> Option<Self> {
        let claim: Self = serde_json::from_str(file).ok()?;
        let hash = claim.hash.len() == 64 && claim.hash.bytes().all(|b| b.is_ascii_hexdigit());
        (claim.sequence >= 0 && hash).then_some(claim)
    }

    /// Why the chain does not match the checkpoint. `None`: every event up to its number is whole
    /// and the one with that number has its hash.
    pub async fn mismatch(
        &self,
        connection: &mut PgConnection,
    ) -> Result<Option<String>, sqlx::Error> {
        let (verdict, hash) = security_events::verify_through(connection, self.sequence).await?;
        Ok(match verdict {
            Verdict::Changed(number) => Some(format!(
                "event {number}, or its link to the event before, was changed"
            )),
            Verdict::Gap(number) => Some(format!("event {number} is missing")),
            Verdict::Verified(events) if events < self.sequence => {
                Some(format!("the chain ends at event {events}"))
            }
            Verdict::Verified(_) if !session::hex(&hash).eq_ignore_ascii_case(&self.hash) => {
                Some(format!("event {} has another hash", self.sequence))
            }
            Verdict::Verified(_) => None,
        })
    }
}
