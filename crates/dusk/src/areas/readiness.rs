//! Readiness: `GET /ready` and `dusk ready`.

use std::{io::Write, sync::Arc};

use axum::{http::uri::Authority, routing::get, Router};
use clap::Subcommand;

use super::{Area, Commands, Deployment, Run, Server};
use crate::{
    address_and_port, config,
    ready::{self, Check},
    refuse, BUNDLED_IDENTITY_PROVIDER,
};

pub const AREA: Area = Area {
    routes,
    commands: Some(Commands::of::<Command>()),
};

fn routes(server: &Server) -> Router {
    let check = Arc::new(Check::new(
        server.database.clone(),
        server.identity_provider.clone(),
        config::data_dir_from_environment(),
    ));
    Router::new()
        .route("/ready", get(ready::answer))
        .with_state(check)
}

#[derive(Subcommand)]
enum Command {
    /// Say whether the server, the database and the identity provider answer. Exits 0 only when
    /// all do. Give it the settings of the server.
    Ready,
}

impl Run for Command {
    /// Prints whether all parts answer. Without addresses in the arguments, they are those of
    /// the image.
    async fn run(self, deployment: Deployment) -> i32 {
        let database = deployment
            .database
            .unwrap_or_else(|message| refuse(&message));
        let (server, identity_provider) = deployment.served.unwrap_or_else(|| {
            let port = config::port_from_environment().unwrap_or_else(|message| refuse(&message));
            let server = address_and_port(&format!("127.0.0.1:{port}"));
            (
                server.unwrap_or_else(|message| refuse(&message)),
                Authority::from_static(BUNDLED_IDENTITY_PROVIDER),
            )
        });
        let data = config::data_dir_from_environment();
        let check = Check::new(database, identity_provider, data);
        let (line, all) = ready::command(&server, &check).await;
        // The exit code still tells when nothing reads the line.
        let _ = std::io::stdout().write_all(line.as_bytes());
        if all {
            0
        } else {
            1
        }
    }
}
