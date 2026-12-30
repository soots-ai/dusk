//! Checks that docs/configuration.md and the code name the same environment variables.

use std::{cell::RefCell, collections::BTreeSet, env, fs, path::Path};

use crate::config::Settings;

const DOCUMENT: &str = include_str!("../../../docs/configuration.md");

/// The first column of the table.
fn documented() -> BTreeSet<String> {
    DOCUMENT
        .lines()
        .filter_map(|line| line.trim().strip_prefix('|')?.split('|').next())
        .map(|cell| cell.trim().trim_matches('`'))
        .filter(|cell| *cell != "Variable" && !cell.starts_with(['-', ':']))
        .map(str::to_string)
        .collect()
}

/// The variables that reading the settings asks for.
fn read_as_settings() -> BTreeSet<String> {
    let names = RefCell::new(BTreeSet::new());
    let settings = Settings::read(|name| {
        names.borrow_mut().insert(name.to_string());
        let value = match name {
            "DUSK_PUBLIC_URL" => "https://dusk.example.org",
            "DUSK_PORT" => "8080",
            "DUSK_DATA_DIR" => "data",
            "DUSK_DATABASE" => "bundled",
            "DUSK_DEFAULT_LANGUAGE" => "en",
            _ => return None,
        };
        Some(value.into())
    });
    // A refused set would stop the reading early.
    assert_eq!(settings.err(), None, "give the new setting a value here");
    names.into_inner()
}

/// Adds the variables that a source file reads by itself, and notes each read without a name.
fn scan(folder: &Path, named: &mut BTreeSet<String>, unnamed: &mut Vec<String>) {
    for entry in fs::read_dir(folder).expect("the source folder can be listed") {
        let path = entry.expect("the source folder can be listed").path();
        if path.is_dir() {
            scan(&path, named, unnamed);
            continue;
        }
        let file = path.file_name().and_then(|name| name.to_str());
        let file = file.unwrap_or_default();
        if !file.ends_with(".rs") || file == "settings_docs.rs" {
            continue;
        }
        let code = fs::read_to_string(&path).expect("a source file can be read");
        for (at, found) in code.match_indices("env::var") {
            let rest = &code[at + found.len()..];
            let rest = rest.strip_prefix("_os").unwrap_or(rest);
            let name = rest
                .strip_prefix('(')
                .and_then(|argument| argument.trim_start().strip_prefix('"'))
                .and_then(|argument| argument.split_once('"'));
            match name {
                // Cargo sets these for a build or a test; they are not settings.
                Some((name, _)) if name.starts_with("CARGO_") => {}
                Some((name, _)) => {
                    named.insert(name.to_string());
                }
                None => unnamed.push(file.to_string()),
            }
        }
        // The command line parser can read variables too.
        for line in code.lines().map(str::trim) {
            if line.starts_with("#[arg(") && line.contains("env") {
                unnamed.push(file.to_string());
            }
        }
    }
}

#[test]
fn configuration_document_lists_the_variables_the_code_reads() {
    let package = env::var("CARGO_MANIFEST_DIR").expect("cargo names the package folder");
    let (mut read, mut unnamed) = (read_as_settings(), Vec::new());
    scan(&Path::new(&package).join("src"), &mut read, &mut unnamed);
    // The one read without a name is the one that hands the settings their values.
    assert_eq!(
        unnamed,
        ["config.rs"],
        "read a setting in config.rs, under its name"
    );

    let documented = documented();
    let missing: Vec<_> = read.difference(&documented).collect();
    let unread: Vec<_> = documented.difference(&read).collect();
    assert!(
        missing.is_empty() && unread.is_empty(),
        "docs/configuration.md lacks {missing:?}, and nothing reads {unread:?}"
    );
}
