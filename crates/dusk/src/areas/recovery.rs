//! Recovery: `dusk recover`.

use std::io::Write;

use axum::http::uri::Authority;
use clap::Subcommand;

use super::{Area, Commands, Deployment, Run};
use crate::{recover, refuse, BUNDLED_IDENTITY_PROVIDER};

pub const AREA: Area = Area {
    commands: Some(Commands::of::<Command>()),
    ..Area::EMPTY
};

#[derive(Subcommand)]
enum Command {
    /// Let a locked out administrator back in, or a person whose passkeys were reset: remove
    /// their passkeys, end their sessions and print a one time link to make a new passkey. The
    /// link lasts 30 minutes. No mail is sent. Run it on the host of a running deployment.
    Recover {
        /// The email address of the person.
        email: String,
    },
}

impl Run for Command {
    async fn run(self, deployment: Deployment) -> i32 {
        let Self::Recover { email } = self;
        let database = deployment
            .database
            .unwrap_or_else(|message| refuse(&message));
        let identity_provider = deployment.served.map_or_else(
            || Authority::from_static(BUNDLED_IDENTITY_PROVIDER),
            |(_, identity_provider)| identity_provider,
        );
        match recover::run(&email, database, identity_provider).await {
            Ok(said) => {
                // The exit code still tells when nothing reads the lines.
                let _ = std::io::stdout().write_all(said.as_bytes());
                0
            }
            Err(message) => {
                eprintln!("dusk: {message}");
                1
            }
        }
    }
}
