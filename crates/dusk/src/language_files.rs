//! Checks that the two language files of the web client agree. See docs/languages.md.

use std::{collections::BTreeMap, env, fs, path::Path};

const FILES: [&str; 2] = ["locales/en.json", "locales/nl.json"];

fn texts(file: &str) -> BTreeMap<String, String> {
    let server = env::var("CARGO_MANIFEST_DIR").expect("cargo names the package folder");
    let path = Path::new(&server).join("../client").join(file);
    let text = fs::read_to_string(path).expect("a language file can be read");
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{file}: {error}"))
}

/// The `{name}` placeholders of a text, in order of name.
fn placeholders(text: &str) -> Vec<&str> {
    let mut names: Vec<&str> = text
        .split('{')
        .skip(1)
        .filter_map(|part| part.split_once('}').map(|(name, _)| name))
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn both_language_files_hold_the_same_keys() {
    let [english, dutch] = FILES.map(texts);
    let mut missing = Vec::new();
    for (file, has, other) in [(FILES[0], &english, &dutch), (FILES[1], &dutch, &english)] {
        for key in other.keys().filter(|key| !has.contains_key(*key)) {
            missing.push(format!("crates/client/{file} lacks {key}"));
        }
    }
    assert!(!english.is_empty(), "no text was checked");
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}

#[test]
fn a_text_has_the_same_placeholders_in_both_languages() {
    let [english, dutch] = FILES.map(texts);
    let mut different = Vec::new();
    for (key, text) in &english {
        let Some(other) = dutch.get(key) else {
            continue;
        };
        let (here, there) = (placeholders(text), placeholders(other));
        if here != there {
            different.push(format!("{key}: {here:?} in English, {there:?} in Dutch"));
        }
    }
    assert!(!english.is_empty(), "no text was checked");
    assert!(different.is_empty(), "{}", different.join("\n"));
}
