//! Procedure packs: says whether a pack zip is acceptable, and what it adds. Nothing of a pack is
//! run or written to disk. See docs/procedure-packs.md.

mod archive;
mod bundled;
mod format;
mod nesting;
mod outline;
mod text;

use std::{fs, io::Read, path::Path};

pub(crate) use bundled::{Bundled, BUNDLED};
pub(crate) use format::Summary;
pub(crate) use outline::{Outline, Plan, Question, Words};

/// An acceptable pack.
#[derive(Debug)]
pub(crate) struct Checked {
    pub summary: Summary,
    /// Gaps in languages other than the default one.
    pub warnings: Vec<String>,
}

/// Why a pack is not acceptable: the file or entry, the key where there is one, and the problem.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(crate) struct Refusal(String);

impl Refusal {
    fn new(at: impl std::fmt::Display, problem: impl std::fmt::Display) -> Self {
        Self(format!("{at}: {problem}"))
    }
}

/// Checks the zip of a pack. Whatever installs a pack asks this first.
pub(crate) fn check(zip: &[u8]) -> Result<Checked, Refusal> {
    format::check(archive::unpack(zip)?)
}

/// Checks the zip in this file, which is not read when it is too large.
pub(crate) fn check_file(path: &Path) -> Result<Checked, Refusal> {
    let name = path.display();
    let unreadable = |error| Refusal::new(&name, format!("cannot be read: {error}"));
    // Asked before opening: opening a pipe would wait for a writer.
    let found = fs::metadata(path).map_err(unreadable)?;
    if !found.is_file() {
        return Err(Refusal::new(&name, "is not a file"));
    }
    let mut zip = Vec::new();
    fs::File::open(path)
        .map_err(unreadable)?
        .take(archive::MAX_PACKED + 1)
        .read_to_end(&mut zip)
        .map_err(unreadable)?;
    check(&zip)
}

/// A line that is safe to print: what a pack holds cannot move the cursor, colour the terminal
/// or turn the reading direction, and does not fill the screen.
pub(crate) fn printable(line: &str) -> String {
    const LONGEST: usize = 500;
    let mut safe = String::new();
    for (count, c) in line.chars().enumerate() {
        if count == LONGEST {
            safe.push('…');
            break;
        }
        if c.is_control()
            || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
            safe.extend(c.escape_default());
        } else {
            safe.push(c);
        }
    }
    safe
}

#[cfg(test)]
mod tests;
