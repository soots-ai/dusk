//! The texts of the client, in the language of this device. See `docs/languages.md`.

use std::{
    collections::BTreeMap,
    sync::{LazyLock, OnceLock},
};

use leptos::prelude::{document, window};

use crate::areas;

/// Where the person's choice is stored: a language code, such as `nl`.
const STORAGE_KEY: &str = "dusk.language";
/// The attribute of the root element in which the server names the configured default.
const DEFAULT_ATTRIBUTE: &str = "data-default-language";

type Texts = LazyLock<BTreeMap<String, String>>;

static ENGLISH: Texts = LazyLock::new(|| texts(0, include_str!("../locales/en.json")));
static DUTCH: Texts = LazyLock::new(|| texts(1, include_str!("../locales/nl.json")));
/// The language of the page. English until [`init`] has picked one.
static CURRENT: OnceLock<Language> = OnceLock::new();

/// A language that has a file.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Language {
    #[default]
    English,
    Dutch,
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Dutch => "nl",
        }
    }
}

/// The person's choice, else the configured default. English when there is neither, or when the
/// one that counts is a language without a file.
pub fn pick(stored: Option<&str>, default: Option<&str>) -> Language {
    match stored.or(default) {
        Some("nl") => Language::Dutch,
        _ => Language::English,
    }
}

/// The default of everyone who has not chosen a language of their own, as the server named it
/// when it served the page.
pub fn default_language() -> Language {
    let root = document().document_element();
    let named = root.and_then(|root| root.get_attribute(DEFAULT_ATTRIBUTE));
    pick(None, named.as_deref())
}

/// Picks the language of this page and names it on the root element.
pub fn init() {
    // None when there is no choice, or when storage cannot be read.
    let stored = window()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|storage| storage.get_item(STORAGE_KEY).ok().flatten());
    let default = default_language();
    let language = *CURRENT.get_or_init(|| pick(stored.as_deref(), Some(default.code())));
    if let Some(root) = document().document_element() {
        // Fails only for an invalid attribute name, which this is not.
        let _ = root.set_attribute("lang", language.code());
    }
}

/// The text of `key` in the language of the page.
pub fn t(key: &str) -> String {
    t_with(key, &[])
}

/// The text of `key` with each `{name}` replaced by its value.
pub fn t_with(key: &str, values: &[(&str, &str)]) -> String {
    fill(
        lookup(CURRENT.get().copied().unwrap_or_default(), key),
        values,
    )
}

/// The English text stands in for a missing one, and the key for a text in neither file.
fn lookup(language: Language, key: &str) -> &str {
    if language == Language::Dutch {
        if let Some(text) = DUTCH.get(key) {
            return text;
        }
        leptos::logging::error!("no Dutch text for {key}, the English one is shown");
    }
    ENGLISH.get(key).map_or(key, String::as_str)
}

/// Goes through the text once, so a value is shown as it is, also when it holds braces.
fn fill(text: &str, values: &[(&str, &str)]) -> String {
    let mut filled = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        let Some((name, after)) = after.split_once('}') else {
            break;
        };
        filled.push_str(before);
        match values.iter().find(|(value_name, _)| *value_name == name) {
            Some((_, value)) => filled.push_str(value),
            None => filled.extend(["{", name, "}"]),
        }
        rest = after;
    }
    filled.push_str(rest);
    filled
}

/// The texts of one language: those of the `shared` file and those of every area, whose file of
/// this language is at `language` in [`areas::Area::texts`].
fn texts(language: usize, shared: &str) -> BTreeMap<String, String> {
    let mut texts = parse(shared);
    for area in areas::ALL {
        texts.extend(parse(area.texts[language]));
    }
    texts
}

/// A file that cannot be read gives no texts. The repository's tests refuse such a file.
fn parse(file: &str) -> BTreeMap<String, String> {
    serde_json::from_str(file).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{fill, pick, Language};

    #[test]
    fn the_stored_choice_wins_then_the_default_and_anything_unknown_is_english() {
        for (stored, default, language) in [
            (None, None, Language::English),
            (None, Some("nl"), Language::Dutch),
            (None, Some(""), Language::English),
            (Some("en"), Some("nl"), Language::English),
            (Some("nl"), None, Language::Dutch),
            (Some("xx"), Some("nl"), Language::English),
        ] {
            assert_eq!(pick(stored, default), language, "{stored:?} {default:?}");
        }
    }

    #[test]
    fn a_value_is_put_in_its_place_as_it_is() {
        assert_eq!(
            fill("{a} and {b}", &[("a", "{b}"), ("b", "two")]),
            "{b} and two"
        );
    }
}
