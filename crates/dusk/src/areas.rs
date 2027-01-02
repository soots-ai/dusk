//! The areas of the server, each in its own file in `areas/`. See docs/areas.md.

use std::{future::Future, pin::Pin, sync::Arc};

use axum::{http::uri::Authority, Router};
use clap::{ArgMatches, Subcommand};

use crate::{ready::Database, sign_in::SignIn};

/// What the routes of an area need from the command line.
pub struct Server {
    pub database: Database,
    /// Where the identity provider listens for HTTP.
    pub identity_provider: Authority,
    /// Who is signed in: an endpoint for a person asks this.
    pub sign_in: Arc<SignIn>,
}

/// What the command line says about the deployment, for a command of an area.
pub struct Deployment {
    /// Where the server and the identity provider listen, when the arguments say so.
    pub served: Option<(Authority, Authority)>,
    /// The database, or why the settings name none that can be used: a command that needs it says
    /// so.
    pub database: Result<Database, String>,
}

/// What an area adds to the server. Leave out what it does not have, with `..Area::EMPTY`.
pub struct Area {
    pub routes: fn(&Server) -> Router,
    pub commands: Option<Commands>,
}

impl Area {
    pub const EMPTY: Self = Self {
        routes: |_| Router::new(),
        commands: None,
    };
}

/// The commands of an area, as an enum that the command line parser derives.
pub trait Run: Subcommand + 'static {
    /// Does the command and returns the exit code.
    async fn run(self, deployment: Deployment) -> i32;
}

type Running = Pin<Box<dyn Future<Output = i32>>>;

pub struct Commands {
    /// Adds the commands to the command line.
    pub add: fn(clap::Command) -> clap::Command,
    /// Whether the command with this name is one of these.
    pub has: fn(&str) -> bool,
    /// Runs the one that the command line names.
    pub run: fn(&ArgMatches, Deployment) -> Running,
}

impl Commands {
    pub const fn of<C: Run>() -> Self {
        Self {
            add: C::augment_subcommands,
            has: C::has_subcommand,
            run: run::<C>,
        }
    }
}

fn run<C: Run>(matches: &ArgMatches, deployment: Deployment) -> Running {
    // Fails only for a command of another area, which `has` rules out.
    let command = C::from_arg_matches(matches).unwrap_or_else(|error| error.exit());
    Box::pin(command.run(deployment))
}

macro_rules! areas {
    ($($name:ident),+ $(,)?) => {
        $(mod $name;)+

        /// Every area. `--help` lists the commands in this order.
        pub const ALL: &[Area] = &[$($name::AREA),+];
    };
}

// One line for each area.
areas! {
    readiness,
    sign_in,
    invitations,
    recovery,
    settings,
    test_action,
    catalog,
    packs,
    procedures,
    inventory,
    risks,
    safeguards,
    checks,
    tasks,
    test_routes,
    security_events,
    checkpoints,
    passkeys,
    default_language,
    organization,
    security_settings,
    account,
    people,
    needs_attention,
}
