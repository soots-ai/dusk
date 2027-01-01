//! Routes that only try out refusals. There only with the Cargo feature `test-routes`: see
//! docs/refusals.md.

use super::Area;

/// Without the feature the addresses are like any other unknown one.
#[cfg(not(feature = "test-routes"))]
pub const AREA: Area = Area::EMPTY;

#[cfg(feature = "test-routes")]
pub const AREA: Area = Area {
    routes: enabled::routes,
    ..Area::EMPTY
};

#[cfg(feature = "test-routes")]
mod enabled {
    use std::sync::Arc;

    use axum::{
        extract::{Path, State},
        http::StatusCode,
        response::Response,
        routing::{get, post},
        Json, Router,
    };
    use axum_extra::extract::cookie::CookieJar;
    use serde_json::json;
    use sqlx::Connection;
    use uuid::Uuid;

    use crate::{
        areas::Server,
        authorization::{roles, Authorization, Engine, Question},
        refusal::{self, Guard},
        registry::{Link, RecordType},
        sign_in,
    };

    /// Its table is not in the migrations: the SQL in docs/refusals.md makes it.
    const RECORD: RecordType = RecordType {
        name: "test_record",
        table: "test_record",
    };

    /// A policy engine that cannot decide.
    struct Fails;

    impl Engine for Fails {
        fn decide(&self, _: &Question) -> anyhow::Result<bool> {
            anyhow::bail!("the test engine fails")
        }
    }

    #[derive(Clone)]
    struct Guards {
        shipped: Guard,
        failing: Guard,
    }

    pub(super) fn routes(server: &Server) -> Router {
        let shipped = roles::authorization()
            .unwrap_or_else(|error| crate::refuse(&format!("the policies do not load: {error:#}")));
        let failing = Authorization::with_engine(Fails, shipped.policy_version());
        let guard = |authorization| Guard {
            sign_in: Arc::clone(&server.sign_in),
            authorization: Arc::new(authorization),
        };
        Router::new()
            .route("/api/test/invite", post(invite))
            .route("/api/test/engine-error", post(engine_error))
            .route("/api/test/records/{id}", get(view))
            .route("/api/test/records/{id}/edit", post(edit))
            .with_state(Guards {
                shipped: guard(shipped),
                failing: guard(failing),
            })
    }

    async fn invite(State(guards): State<Guards>, jar: CookieJar) -> Result<Response, Response> {
        ask_to_invite(&guards.shipped, &jar).await
    }

    async fn engine_error(
        State(guards): State<Guards>,
        jar: CookieJar,
    ) -> Result<Response, Response> {
        ask_to_invite(&guards.failing, &jar).await
    }

    async fn ask_to_invite(guard: &Guard, jar: &CookieJar) -> Result<Response, Response> {
        let person = guard.sign_in.signed_in(jar).await?;
        guard.require(person.id, "invite_person").await?;
        Ok(sign_in::private(StatusCode::OK))
    }

    async fn view(
        State(guards): State<Guards>,
        Path(id): Path<String>,
        jar: CookieJar,
    ) -> Result<Response, Response> {
        let record = record(&guards.shipped, &jar, &id, "view").await?;
        Ok(sign_in::private(Json(json!({ "title": record.title }))))
    }

    async fn edit(
        State(guards): State<Guards>,
        Path(id): Path<String>,
        jar: CookieJar,
    ) -> Result<Response, Response> {
        record(&guards.shipped, &jar, &id, "edit_records").await?;
        Ok(sign_in::private(StatusCode::OK))
    }

    async fn record(
        guard: &Guard,
        jar: &CookieJar,
        id: &str,
        capability: &'static str,
    ) -> Result<Link, Response> {
        let person = guard.sign_in.signed_in(jar).await?;
        let id: Uuid = id.parse().map_err(|_| refusal::not_found())?;
        if !has_table(guard).await? {
            return Err(refusal::not_found());
        }
        guard
            .require_on_record(person.id, &RECORD, id, capability)
            .await
    }

    /// Before the first record is added there is no table, so no record either.
    async fn has_table(guard: &Guard) -> Result<bool, Response> {
        let unavailable = |_| sign_in::private(StatusCode::SERVICE_UNAVAILABLE);
        let (_turn, mut connection) = guard
            .sign_in
            .connect()
            .await
            .map_err(|_| sign_in::private(StatusCode::SERVICE_UNAVAILABLE))?;
        let there = sqlx::query_scalar("SELECT to_regclass($1) IS NOT NULL")
            .bind(RECORD.table)
            .fetch_one(&mut connection)
            .await
            .map_err(unavailable)?;
        let _ = connection.close().await;
        Ok(there)
    }
}
