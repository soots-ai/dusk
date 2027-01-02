//! Invitations: those of the settings, and `dusk invite`.

mod requests;

use std::io::Write;

use axum::http::uri::Authority;
use clap::Subcommand;

use super::{Area, Commands, Deployment, Run};
use crate::{invite, refuse, BUNDLED_IDENTITY_PROVIDER};

pub const AREA: Area = Area {
    routes: requests::routes,
    commands: Some(Commands::of::<Command>()),
};

#[derive(Subcommand)]
enum Command {
    /// Invite the first administrator: print a one time link to set up the account, and wait for
    /// the person. Exits 0 once the person has a passkey. No mail is sent. Run it on the host of
    /// a running deployment.
    Invite {
        /// The email address of the person.
        email: String,
    },
}

impl Run for Command {
    async fn run(self, deployment: Deployment) -> i32 {
        let Self::Invite { email } = self;
        let database = deployment
            .database
            .unwrap_or_else(|message| refuse(&message));
        let identity_provider = deployment.served.map_or_else(
            || Authority::from_static(BUNDLED_IDENTITY_PROVIDER),
            |(_, identity_provider)| identity_provider,
        );
        match invite::run(&email, database, identity_provider).await {
            Ok(finished) => {
                // The exit code still tells when nothing reads the line.
                let _ = std::io::stdout().write_all(format!("{finished}\n").as_bytes());
                0
            }
            Err(message) => {
                eprintln!("dusk: {message}");
                1
            }
        }
    }
}
