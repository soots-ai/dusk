//! The organization's security settings as the database holds them. An administrator changes
//! them: see `areas/security_settings.rs` and docs/sign-in.md.

use sqlx::PgConnection;

/// What a session may last at most, in hours.
pub const SESSION_HOURS: [i32; 4] = [8, 12, 24, 168];

#[derive(Clone, Copy, Debug, PartialEq, sqlx::FromRow)]
pub struct SecuritySettings {
    pub mfa_required: bool,
    pub strict_confirmation: bool,
    pub session_hours: i32,
    /// When MFA was last turned on again, in seconds since 1970.
    pub mfa_since: Option<i64>,
}

impl Default for SecuritySettings {
    fn default() -> Self {
        Self {
            mfa_required: true,
            strict_confirmation: false,
            session_hours: 12,
            mfa_since: None,
        }
    }
}

const READ: &str = "SELECT mfa_required, strict_confirmation, session_hours, mfa_since \
                    FROM security_settings";

/// The settings now.
pub async fn read(connection: &mut PgConnection) -> Result<SecuritySettings, sqlx::Error> {
    let found = sqlx::query_as(READ).fetch_optional(connection).await?;
    Ok(found.unwrap_or_default())
}

/// The settings, which then stay as they are until the transaction of `connection` ends.
pub async fn hold(connection: &mut PgConnection) -> Result<SecuritySettings, sqlx::Error> {
    let found = sqlx::query_as::<_, SecuritySettings>(
        "SELECT mfa_required, strict_confirmation, session_hours, mfa_since \
         FROM security_settings FOR SHARE",
    )
    .fetch_optional(connection)
    .await?;
    Ok(found.unwrap_or_default())
}
