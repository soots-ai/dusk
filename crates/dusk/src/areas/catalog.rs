//! The catalog for procedure packs: `dusk catalog`.

use std::io::Write;

use clap::Subcommand;

use super::{Area, Commands, Deployment, Run};
use crate::catalog;

pub const AREA: Area = Area {
    commands: Some(Commands::of::<Command>()),
    ..Area::EMPTY
};

#[derive(Subcommand)]
enum Command {
    /// Print the catalog as JSON: every key that a procedure pack may name. It needs no running
    /// deployment and no settings.
    Catalog,
}

impl Run for Command {
    async fn run(self, _deployment: Deployment) -> i32 {
        match print() {
            Ok(()) => 0,
            Err(error) => {
                // The exit code still tells when nothing reads the line.
                let _ = writeln!(std::io::stderr(), "dusk: cannot print the catalog: {error}");
                1
            }
        }
    }
}

/// Fails unless the whole catalog is written: the reader relies on the file.
fn print() -> std::io::Result<()> {
    let mut json = serde_json::to_vec_pretty(&catalog::catalog())?;
    json.push(b'\n');
    let mut out = std::io::stdout().lock();
    out.write_all(&json)?;
    out.flush()
}
