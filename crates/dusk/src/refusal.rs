//! A refusal for lack of a capability, in one place: an endpoint asks here, and every deny is
//! recorded as a security event before the person is answered. See docs/refusals.md.

use std::{future::Future, sync::Arc};

use axum::{http::StatusCode, response::Response, Json};
use serde_json::json;
use sqlx::Connection;
use tokio::time::timeout;
use uuid::Uuid;

use crate::{
    authorization::{roles, Authorization, Question},
    registry::{self, Access, Link, RecordType},
    security_events::{self, Event},
    sign_in::{self, SignIn, Unavailable},
};

/// What asking takes. The endpoint has checked the session: [`SignIn::signed_in`] names the
/// person.
#[derive(Clone)]
pub(crate) struct Guard {
    pub(crate) sign_in: Arc<SignIn>,
    pub(crate) authorization: Arc<Authorization>,
}

impl Guard {
    /// The guard with the policies the server ships, without which it does not start.
    pub(crate) fn shipped(sign_in: Arc<SignIn>) -> Self {
        let authorization = roles::authorization()
            .unwrap_or_else(|error| crate::refuse(&format!("the policies do not load: {error:#}")));
        Self {
            sign_in,
            authorization: Arc::new(authorization),
        }
    }

    /// Every capability that `person` has in the organization now, as [`Guard::require`] would
    /// decide it. Nothing is refused here, so nothing is recorded. 503 when it cannot be checked.
    pub(crate) async fn capabilities(&self, person: Uuid) -> Result<Vec<&'static str>, Response> {
        checked(async {
            let (_turn, mut connection) = self.sign_in.connect().await?;
            let question = roles::question(&mut connection, person, "view").await?;
            let _ = connection.close().await;
            let mut held = Vec::new();
            for capability in roles::capabilities() {
                let question = Question {
                    action: capability.to_string(),
                    ..question.clone()
                };
                if self.authorization.decide(question).await.is_allowed() {
                    held.push(capability);
                }
            }
            Ok(held)
        })
        .await
    }

    /// Whether `person` may do `action` on the record now, as [`Guard::require_on_record`] would
    /// decide it. Nothing is refused here, so nothing is recorded. 503 when it cannot be checked.
    pub(crate) async fn may_on_record(
        &self,
        person: Uuid,
        record_type: &RecordType,
        id: Uuid,
        action: &str,
    ) -> Result<bool, Response> {
        let access = self.access(person, record_type, id, action).await?;
        Ok(matches!(access, Access::Allowed(_)))
    }

    async fn access(
        &self,
        person: Uuid,
        record_type: &RecordType,
        id: Uuid,
        action: &str,
    ) -> Result<Access, Response> {
        checked(async {
            let (_turn, mut connection) = self.sign_in.connect().await?;
            let authorization = &self.authorization;
            let access = registry::access(
                &mut connection,
                authorization,
                person,
                record_type,
                id,
                action,
            )
            .await
            .map_err(|_| Unavailable("the record could not be read"))?;
            let _ = connection.close().await;
            Ok(access)
        })
        .await
    }

    /// May `person` do `capability` in the organization? When not, the answer is 403 and says
    /// which roles can. 503 when that cannot be checked.
    pub(crate) async fn require(
        &self,
        person: Uuid,
        capability: &'static str,
    ) -> Result<(), Response> {
        let allowed = checked(async {
            let (_turn, mut connection) = self.sign_in.connect().await?;
            let question = roles::question(&mut connection, person, capability).await?;
            let _ = connection.close().await;
            Ok(self.authorization.decide(question).await.is_allowed())
        })
        .await?;
        if allowed {
            return Ok(());
        }
        self.record(person, capability).await;
        Err(forbidden(capability))
    }

    /// May `person` do `capability` on the record? A person who may not view it gets the answer
    /// for a record that does not exist.
    pub(crate) async fn require_on_record(
        &self,
        person: Uuid,
        record_type: &RecordType,
        id: Uuid,
        capability: &'static str,
    ) -> Result<Link, Response> {
        let access = self.access(person, record_type, id, capability).await?;
        let refused = match access {
            Access::Allowed(link) => return Ok(link),
            Access::Missing => return Err(not_found()),
            Access::Hidden => not_found(),
            Access::Refused => forbidden(capability),
        };
        self.record(person, capability).await;
        Err(refused)
    }

    /// Writes the denial, in a task of its own: also when the client no longer waits. The
    /// refusal stands when the event cannot be written.
    async fn record(&self, person: Uuid, capability: &'static str) {
        let sign_in = Arc::clone(&self.sign_in);
        let writing = tokio::spawn(async move {
            let written = timeout(sign_in::LIMIT, write(&sign_in, person, capability)).await;
            if let Err(why) = written.unwrap_or(Err(Unavailable("it took too long"))) {
                tracing::error!("a denial of {capability} to {person} was not recorded: {why}");
            }
        });
        if let Err(error) = writing.await {
            tracing::error!("a denial of {capability} to {person} was not recorded: {error}");
        }
    }
}

async fn write(
    sign_in: &SignIn,
    person: Uuid,
    capability: &'static str,
) -> Result<(), Unavailable> {
    let (_turn, mut connection) = sign_in.connect().await?;
    let mut transaction = connection.begin().await?;
    let denied = Event {
        action: capability,
        actor: Some(person),
        initiator: None,
        payload: json!({ "outcome": "denied" }),
    };
    security_events::write(&mut transaction, denied).await?;
    transaction.commit().await?;
    let _ = connection.close().await;
    Ok(())
}

/// What `check` finds, or 503 when it cannot find it in time: nothing is allowed then.
async fn checked<T>(check: impl Future<Output = Result<T, Unavailable>>) -> Result<T, Response> {
    let found = timeout(sign_in::LIMIT, check).await;
    found
        .unwrap_or(Err(Unavailable("the check took too long")))
        .map_err(|why| {
            tracing::warn!("a capability could not be checked: {why}");
            sign_in::private(StatusCode::SERVICE_UNAVAILABLE)
        })
}

/// Says which roles can do it, never which capability it takes.
fn forbidden(capability: &str) -> Response {
    let body = json!({ "reason": "not_allowed", "who": roles::holders(capability) });
    sign_in::private((StatusCode::FORBIDDEN, Json(body)))
}

/// The one answer for a record that does not exist and for one that the person may not view.
pub(crate) fn not_found() -> Response {
    sign_in::private((StatusCode::NOT_FOUND, "Not found.\n"))
}
