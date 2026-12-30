//! Checks that the web client takes its sizes and spacing from its theme file.
//! Raw colours have a check of their own, in `src/raw_colour.rs`.

use std::{fs, path::Path};

/// Properties that take a length. Longer names, such as `padding-top`, count too.
const PROPERTIES: [&str; 9] = [
    "border-radius",
    "font-size",
    "gap",
    "height",
    "line-height",
    "margin",
    "padding",
    "max-",
    "min-",
];
const UNITS: [&str; 4] = ["px", "rem", "em", "pt"];

/// The lines that set a size with a raw length. The condition of a media query may hold one.
fn raw_sizes(code: &str) -> Vec<&str> {
    code.lines()
        .filter(|line| {
            let line = match line.split_once("@media") {
                Some((_, query)) => query.split_once('{').map_or("", |(_, rules)| rules),
                None => line,
            };
            line.match_indices([':', '='])
                .any(|(at, _)| is_sized(&line[..at]) && has_length(&line[at + 1..]))
        })
        .collect()
}

/// Whether the text ends in the name of a property that takes a length.
fn is_sized(before: &str) -> bool {
    let name = before.trim_end().trim_end_matches(['"', '\'']);
    let name = name
        .rsplit(|c: char| !c.is_ascii_alphabetic() && c != '-')
        .next()
        .unwrap_or(name);
    name.starts_with("width") || PROPERTIES.iter().any(|property| name.starts_with(property))
}

/// Whether the value that starts here holds a number with a unit of length.
fn has_length(after: &str) -> bool {
    let value = after.trim_start().trim_start_matches(['"', '\'']);
    let value = value.split([';', '}', '"', '\'']).next().unwrap_or(value);
    value.char_indices().any(|(at, c)| {
        c.is_ascii_digit() && UNITS.iter().any(|unit| value[at + 1..].starts_with(unit))
    })
}

fn check(client: &Path, folder: &Path, checked: &mut usize, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).expect("the client folder can be listed") {
        let path = entry.expect("the client folder can be listed").path();
        if path.is_dir() {
            if path != client.join("target") {
                check(client, &path, checked, found);
            }
            continue;
        }
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !["css", "html", "rs"].contains(&extension) || path == client.join("theme.css") {
            continue;
        }
        let code = fs::read_to_string(&path).expect("a client file can be read");
        *checked += 1;
        for line in raw_sizes(&code) {
            found.push(format!("{}: {}", path.display(), line.trim()));
        }
    }
}

#[test]
fn raw_size_is_only_in_the_theme() {
    let client = Path::new(env!("CARGO_MANIFEST_DIR")).join("../client");
    let (mut checked, mut found) = (0, Vec::new());
    check(&client, &client, &mut checked, &mut found);
    assert!(checked > 0, "no client file was checked");
    assert!(
        found.is_empty(),
        "sizes belong in theme.css, under a name:\n{}",
        found.join("\n")
    );
}

#[test]
fn raw_size_is_told_from_other_text() {
    for code in [
        ".a { padding: 0 12px; }",
        "  max-width: 40rem;",
        "@media (min-width: 600px) { .a { gap: 1.5em } }",
        r#"view! { <p style="font-size: 14px"/> }"#,
        r#"view! { <p style:width="10px"/> }"#,
    ] {
        assert!(!raw_sizes(code).is_empty(), "missed in {code}");
    }
    for code in [
        ".a { padding: 0 var(--space-md); min-width: 0; }",
        "@media (max-width: 600px) {",
        "min-height: 100vh;",
        r#"<meta name="viewport" content="width=device-width,initial-scale=1">"#,
    ] {
        assert!(raw_sizes(code).is_empty(), "found in {code}");
    }
}
