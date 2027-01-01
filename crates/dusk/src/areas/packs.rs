//! Procedure packs: `dusk vet`.

use std::{io::Write, path::PathBuf};

use clap::Subcommand;

use super::{Area, Commands, Deployment, Run};
use crate::pack::{self, Checked};

pub const AREA: Area = Area {
    commands: Some(Commands::of::<Command>()),
    ..Area::EMPTY
};

#[derive(Subcommand)]
enum Command {
    /// Say whether a procedure pack is acceptable, and what it adds. Exits 0 only when it is.
    /// It installs nothing, and needs no running deployment and no settings.
    Vet {
        /// The zip of the pack.
        zip: PathBuf,
    },
}

impl Run for Command {
    async fn run(self, _deployment: Deployment) -> i32 {
        let Self::Vet { zip } = self;
        match pack::check_file(&zip) {
            Ok(checked) => {
                // A report that cannot be written is no answer.
                let mut out = std::io::stdout().lock();
                let written = out
                    .write_all(report(&checked).as_bytes())
                    .and_then(|()| out.flush());
                i32::from(written.is_err())
            }
            Err(refusal) => {
                let line = pack::printable(&refusal.to_string());
                // The exit code still tells when nothing reads the line.
                let _ = writeln!(std::io::stderr(), "dusk: the pack is refused: {line}");
                1
            }
        }
    }
}

fn report(checked: &Checked) -> String {
    let summary = &checked.summary;
    let mut languages = vec![format!("{} (default)", summary.default_language)];
    languages.extend(summary.languages.iter().cloned());
    let mut lines = vec![
        "The pack is acceptable.".to_string(),
        format!("Name:      {}", summary.name),
        format!("Version:   {}", summary.version),
        format!("Author:    {}", summary.author),
        format!("Languages: {}", languages.join(", ")),
        "It adds:".to_string(),
    ];
    for (what, ids) in &summary.adds {
        if !ids.is_empty() {
            lines.push(format!("  {what} ({}): {}", ids.len(), ids.join(", ")));
        }
    }
    lines.extend(
        checked
            .warnings
            .iter()
            .map(|warning| format!("warning: {warning}")),
    );
    lines
        .iter()
        .map(|line| pack::printable(line) + "\n")
        .collect()
}
