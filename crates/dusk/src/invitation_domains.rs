//! The limit of invitations to the organization's email domains: the one check that every new
//! invitation and every new link passes, of the settings and of `dusk invite`. It is asked in the
//! transaction that makes the invitation. The first administrator is never limited. See
//! docs/invitations.md.

use sqlx::PgConnection;

/// The domains that refuse `email`, in the order they were saved. `None`: it can be invited,
/// because it is at one of them, the limit is off or no domains are known.
pub async fn refusing(
    connection: &mut PgConnection,
    email: &str,
) -> Result<Option<Vec<String>>, sqlx::Error> {
    let domains: Option<Vec<String>> =
        sqlx::query_scalar("SELECT domains FROM organization WHERE limit_invitations")
            .fetch_optional(connection)
            .await?;
    Ok(domains.filter(|domains| !is_at(email, domains)))
}

/// Whether the part of `email` after the `@` is one of `domains`. A subdomain is another domain.
fn is_at(email: &str, domains: &[String]) -> bool {
    let domain = email.rsplit_once('@').map(|(_, domain)| domain);
    domain.is_some_and(|domain| domains.iter().any(|listed| listed == domain))
}
