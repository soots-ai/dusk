//! The link of an invitation is a page of the identity provider, which says of every link that
//! lets nobody join that it has expired. Dusk shows a page of its own there with the reason:
//! the link was used, it expired, or its invitation is gone. See docs/sign-in.md.

use std::{collections::BTreeMap, sync::Arc};

use axum::{http::StatusCode, response::Response};
use sqlx::Connection;
use tokio::time::timeout;

use crate::{
    sign_in::{self, SignIn, Unavailable},
    web,
};

const ENGLISH: &str = include_str!("../../client/locales/invitations/en.json");
const DUTCH: &str = include_str!("../../client/locales/invitations/nl.json");

/// Why a link lets nobody join.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Over {
    Used,
    Expired,
    /// The invitation was removed, or has a newer link.
    Gone,
}

/// The account whose set up link has this path: `/auth/v1/users/<account>/reset/<token>`.
pub fn account_of(path: &str) -> Option<&str> {
    let mut parts = path.strip_prefix("/auth/v1/users/")?.split('/');
    let (account, reset, token) = (parts.next()?, parts.next()?, parts.next()?);
    let account_id = !account.is_empty() && account.chars().all(|c| c.is_ascii_alphanumeric());
    (account_id && reset == "reset" && !token.is_empty() && parts.next().is_none())
        .then_some(account)
}

/// Gives the pages of the links that are over.
#[derive(Clone)]
pub struct Links {
    sign_in: Arc<SignIn>,
    /// The configured default language, which counts until an administrator has chosen.
    language: Option<&'static str>,
}

impl Links {
    pub fn new(sign_in: Arc<SignIn>, language: Option<&'static str>) -> Self {
        Self { sign_in, language }
    }

    /// The page to show instead of the identity provider's answer `status` to the link of
    /// `account`. None when its answer stands, also when Dusk cannot find out.
    pub async fn page(&self, account: &str, status: StatusCode) -> Option<Response> {
        let over = timeout(sign_in::LIMIT, self.over(account, status)).await;
        let over = over.unwrap_or(Err(Unavailable("it took too long")));
        let over = over
            .inspect_err(|why| tracing::warn!("a link could not be checked: {why}"))
            .ok()
            .flatten()?;
        let language = web::language_now(self.language);
        Some(page(over, language))
    }

    async fn over(&self, account: &str, status: StatusCode) -> Result<Option<Over>, Unavailable> {
        let refused = status.is_client_error();
        if !refused && !status.is_success() {
            return Ok(None);
        }
        let (_turn, mut connection) = self.sign_in.connect().await?;
        let invitation = sqlx::query_as::<_, (String, bool)>(
            "SELECT status, expires_at <= clock_timestamp() FROM invitation \
             WHERE account = $1 ORDER BY expires_at DESC LIMIT 1",
        )
        .bind(account)
        .fetch_optional(&mut connection)
        .await?;
        // A link of `dusk recover` has this path too.
        let recovery: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT FROM recovery_account WHERE account = $1)")
                .bind(account)
                .fetch_one(&mut connection)
                .await?;
        // The link of a passkey reset has no invitation, and runs out too.
        let reset_expired: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM passkey_reset \
                 WHERE account = $1 AND expires_at <= clock_timestamp())",
        )
        .bind(account)
        .fetch_one(&mut connection)
        .await?;
        let _ = connection.close().await;
        let (joined, expired) = match &invitation {
            Some((status, past)) => (
                status == "joined",
                status == "expired" || (status != "joined" && *past),
            ),
            None => (false, reset_expired),
        };
        // A link that the identity provider takes is over only when the invitation is.
        if !refused && !expired {
            return Ok(None);
        }
        if joined {
            return Ok(Some(Over::Used));
        }
        let found = self.sign_in.accounts()?.account(account).await;
        let found = found.map_err(|_| Unavailable("the identity provider gave no account"))?;
        Ok(match found {
            None if expired => Some(Over::Expired),
            // A later run replaced it, or it ran out: it is of no invitation.
            None if recovery => None,
            None => Some(Over::Gone),
            // Set up already. A link that still works then is one to set a new password.
            Some(user) if user["account_type"] != "new" => refused.then_some(Over::Used),
            Some(_) => expired.then_some(Over::Expired),
        })
    }
}

fn page(over: Over, language: &str) -> Response {
    let file = if language == "nl" { DUTCH } else { ENGLISH };
    // A file that cannot be read gives the keys. The repository's tests refuse such a file.
    let texts: BTreeMap<String, String> = serde_json::from_str(file).unwrap_or_default();
    let text = |key: &str| texts.get(key).map_or(key, String::as_str).to_string();
    let (title, explanation) = match over {
        Over::Used => ("invitations.link.used.title", "invitations.link.used.text"),
        Over::Expired => ("invitations.link.expired.title", "invitations.link.ask"),
        Over::Gone => ("invitations.link.gone.title", "invitations.link.ask"),
    };
    let sign_in = (over == Over::Used).then(|| ("/signin", text("invitations.link.sign-in")));
    web::notice_page(
        StatusCode::GONE,
        language,
        &text(title),
        &text(explanation),
        sign_in.as_ref().map(|(to, label)| (*to, label.as_str())),
    )
}
