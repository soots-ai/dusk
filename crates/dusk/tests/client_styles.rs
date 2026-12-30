//! Checks that the web client takes its text sizes, spacing and other lengths from its theme file.

use std::{collections::BTreeSet, fs, path::Path};

const CLIENT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../client");

/// Properties whose lengths belong in the theme, also with a prefix or a suffix (`min-width`).
const SIZED: [&str; 8] = [
    "font-size",
    "line-height",
    "margin",
    "padding",
    "gap",
    "width",
    "height",
    "border-radius",
];

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The style files of a folder and the folders in it, without the theme.
fn styles(folder: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).expect("the client folder can be listed") {
        let path = entry.expect("the client folder can be listed").path();
        if path.is_dir() && !path.ends_with("target") {
            styles(&path, found);
        } else if path.extension().is_some_and(|e| e == "css") && !path.ends_with("theme.css") {
            found.push(read(&path));
        }
    }
}

fn has_raw_length(value: &str) -> bool {
    ["px", "rem", "em", "pt"].iter().any(|unit| {
        value
            .match_indices(unit)
            .any(|(at, _)| value[..at].ends_with(|c: char| c.is_ascii_digit()))
    })
}

#[test]
fn theme_defines_six_text_sizes() {
    let theme = read(&Path::new(CLIENT).join("theme.css"));
    let sizes: BTreeSet<_> = theme
        .split([';', '{', '}'])
        .filter_map(|part| part.split_once(':'))
        .map(|(name, _)| name.trim())
        .filter(|name| name.starts_with("--font-size-"))
        .collect();
    assert_eq!(sizes.len(), 6, "the text sizes are {sizes:?}");
}

#[test]
fn lengths_come_from_the_theme() {
    let mut files = Vec::new();
    styles(Path::new(CLIENT), &mut files);
    assert!(!files.is_empty(), "no style file was checked");
    let raw: Vec<_> = files
        .iter()
        .flat_map(|css| css.split([';', '{', '}']))
        .filter_map(|part| part.split_once(':'))
        .filter(|(name, value)| {
            let name = name.trim();
            !name.starts_with('@')
                && SIZED.iter().any(|p| name.contains(p))
                && has_raw_length(value)
        })
        .collect();
    assert!(raw.is_empty(), "lengths belong in theme.css: {raw:?}");
}
