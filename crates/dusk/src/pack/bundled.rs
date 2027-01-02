//! The packs that the server ships. Only these can be installed.

use super::{format, Checked, Refusal};

/// A pack in `bundled/<id>/`, built into the server.
pub(crate) struct Bundled {
    /// What it is installed by.
    pub id: &'static str,
    /// Its files, by their path below that folder.
    files: &'static [(&'static str, &'static str)],
}

impl Bundled {
    /// Checks the pack as a whole, as [`super::check`] checks a zip. Whatever installs a pack
    /// asks this first.
    pub(crate) fn check(&self) -> Result<Checked, Refusal> {
        let files = self.files.iter();
        format::check(
            files
                .map(|(path, content)| (path.to_string(), content.as_bytes().to_vec()))
                .collect(),
        )
    }
}

macro_rules! bundled {
    ($id:literal: $($file:literal),+ $(,)?) => {
        Bundled {
            id: $id,
            files: &[$(($file, include_str!(concat!("bundled/", $id, "/", $file)))),+],
        }
    };
}

pub(crate) const BUNDLED: &[Bundled] = &[bundled!("preparedness-baseline":
    "pack.toml",
    "intake.toml",
    "structure.toml",
    "decisions.toml",
    "questions/intake.toml",
    "languages/en/texts.toml",
    "languages/nl/texts.toml",
)];

#[cfg(test)]
mod tests {
    use super::BUNDLED;

    #[test]
    fn every_bundled_pack_is_accepted_without_a_warning() {
        assert!(!BUNDLED.is_empty());
        for pack in BUNDLED {
            let checked = pack.check().unwrap();
            assert_eq!(checked.warnings, Vec::<String>::new(), "{}", pack.id);
        }
    }
}
