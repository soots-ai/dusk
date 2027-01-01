//! Checks that the language files of the web client agree. See docs/languages.md.

use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
};

const FILES: [&str; 2] = ["en.json", "nl.json"];

pub type Texts = BTreeMap<String, String>;

fn client() -> PathBuf {
    let server = env::var("CARGO_MANIFEST_DIR").expect("cargo names the package folder");
    Path::new(&server).join("../client")
}

/// `locales` of the client, which holds the shared files, and the folder of each area in it.
fn folders() -> Vec<PathBuf> {
    let shared = client().join("locales");
    let mut folders: Vec<PathBuf> = fs::read_dir(&shared)
        .expect("the language folder can be listed")
        .map(|entry| entry.expect("the language folder can be listed").path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders.insert(0, shared);
    folders
}

/// The path as it is named in a message.
fn named(path: &Path) -> String {
    let path = path.strip_prefix(client()).unwrap_or(path);
    format!("crates/client/{}", path.display())
}

fn texts(path: &Path) -> Texts {
    let file = named(path);
    let text = fs::read_to_string(path).unwrap_or_else(|error| panic!("{file}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{file}: {error}"))
}

/// The English and the Dutch texts of every folder together. A key belongs to one folder.
pub fn all_texts() -> [Texts; 2] {
    FILES.map(|file| {
        let mut all = Texts::new();
        let mut from = BTreeMap::new();
        for path in folders().iter().map(|folder| folder.join(file)) {
            for (key, text) in texts(&path) {
                if let Some(other) = from.insert(key.clone(), named(&path)) {
                    panic!("{key} is in both {other} and {}", named(&path));
                }
                all.insert(key, text);
            }
        }
        all
    })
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
    // Refuses a key that two folders use.
    let [all, _] = all_texts();
    let mut missing = BTreeSet::new();
    for folder in folders() {
        let paths = FILES.map(|file| folder.join(file));
        let [english, dutch] = [texts(&paths[0]), texts(&paths[1])];
        for (path, has, other) in [(&paths[0], &english, &dutch), (&paths[1], &dutch, &english)] {
            for key in other.keys().filter(|key| !has.contains_key(*key)) {
                missing.insert(format!("{} lacks {key}", named(path)));
            }
        }
    }
    let missing: Vec<_> = missing.into_iter().collect();
    assert!(!all.is_empty(), "no text was checked");
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}

#[test]
fn a_text_has_the_same_placeholders_in_both_languages() {
    let [english, dutch] = all_texts();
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
