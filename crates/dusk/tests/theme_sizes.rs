//! Checks that the web client writes sizes only in its theme file.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

/// How the name of a property that sets a size starts, after `min-` or `max-`.
const PROPERTIES: [&str; 8] = [
    "font-size",
    "line-height",
    "margin",
    "padding",
    "gap",
    "width",
    "height",
    "border-radius",
];
const UNITS: [&str; 4] = ["px", "rem", "em", "pt"];

fn client() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../client")
}

fn in_name(c: char) -> bool {
    c.is_ascii_lowercase() || c == '-'
}

fn has_raw_length(value: &str) -> bool {
    value.char_indices().any(|(at, c)| {
        c.is_ascii_digit() && UNITS.iter().any(|unit| value[at + 1..].starts_with(unit))
    })
}

/// Whether a line gives a size property a value such as `4px`. The condition of a media query
/// may hold one, because it cannot use a name of the theme.
fn sets_raw_size(line: &str) -> bool {
    let line = match line.split_once("@media") {
        Some((_, query)) => query.split_once('{').map_or("", |(_, rules)| rules),
        None => line,
    };
    line.match_indices([':', '=']).any(|(at, _)| {
        let name = line[..at].trim_end_matches(|c: char| c.is_whitespace() || c == '"');
        let name = name.rsplit(|c| !in_name(c)).next().unwrap_or("");
        let name = name
            .strip_prefix("min-")
            .or_else(|| name.strip_prefix("max-"))
            .unwrap_or(name);
        let value = line[at + 1..].trim_start_matches(|c: char| c.is_whitespace() || c == '"');
        let value = value.split([';', '}', '"', '\'']).next().unwrap_or("");
        PROPERTIES.iter().any(|property| name.starts_with(property)) && has_raw_length(value)
    })
}

fn check(folder: &Path, checked: &mut usize, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path != client().join("target") {
                check(&path, checked, found);
            }
            continue;
        }
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !["css", "html", "rs"].contains(&extension) || path == client().join("theme.css") {
            continue;
        }
        *checked += 1;
        for (number, line) in fs::read_to_string(&path).unwrap().lines().enumerate() {
            if sets_raw_size(line) {
                let line = line.trim();
                found.push(format!("{}:{}: {line}", path.display(), number + 1));
            }
        }
    }
}

#[test]
fn raw_size_is_only_in_the_theme() {
    let (mut checked, mut found) = (0, Vec::new());
    check(&client(), &mut checked, &mut found);
    assert!(checked > 0, "no client file was checked");
    assert!(
        found.is_empty(),
        "sizes belong in theme.css, under a name:\n{}",
        found.join("\n")
    );
}

#[test]
fn raw_size_is_told_from_other_text() {
    for line in [
        "  padding: 4px;",
        "  min-width: calc(100% - 2rem);",
        r#"<p style="margin-top: 1.5em">"#,
        r#"<p style:width="20px">"#,
        "@media (min-width: 600px) { a { gap: 4px } }",
    ] {
        assert!(sets_raw_size(line), "missed in {line}");
    }
    for line in [
        "  padding: 0 var(--space-md);",
        "  min-height: 100vh;",
        "@media (min-width: 600px) {",
        "let width = columns;",
    ] {
        assert!(!sets_raw_size(line), "found in {line}");
    }
}

#[test]
fn theme_has_six_text_sizes() {
    let theme = fs::read_to_string(client().join("theme.css")).unwrap();
    let sizes: BTreeSet<_> = theme
        .lines()
        .filter_map(|line| line.trim().split_once(':'))
        .map(|(name, _)| name.trim())
        .filter(|name| name.starts_with("--font-size-"))
        .collect();
    assert_eq!(sizes.len(), 6, "{sizes:?}");
}
