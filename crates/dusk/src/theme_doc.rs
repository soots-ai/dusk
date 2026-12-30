//! Checks that the theme has the values that docs/theme.md lists beside the mockup's.

use std::collections::BTreeMap;

const DOCUMENT: &str = include_str!("../../../docs/theme.md");
const THEME: &str = include_str!("../../client/theme.css");

type Set = BTreeMap<String, String>;

/// The custom properties of the light set and of the dark one, which adds to the light one.
fn theme_sets() -> (Set, Set) {
    let mut code = String::new();
    let mut rest = THEME;
    while let Some((before, comment)) = rest.split_once("/*") {
        code.push_str(before);
        rest = comment.split_once("*/").map_or("", |(_, after)| after);
    }
    code.push_str(rest);

    let (mut light, mut dark) = (Set::new(), Set::new());
    for block in code.split('}') {
        let Some((selector, declarations)) = block.split_once('{') else {
            continue;
        };
        let set = match selector.trim() {
            ":root" => &mut light,
            r#":root[data-theme="dark"]"# => &mut dark,
            other => panic!("unexpected block in theme.css: {other}"),
        };
        for (name, value) in declarations.split(';').filter_map(|d| d.split_once(':')) {
            let name = name.trim();
            if name.starts_with("--") {
                set.insert(name.to_string(), value.trim().to_string());
            }
        }
    }
    let mut both = light.clone();
    both.extend(dark);
    (light, both)
}

/// The rows of the table of pairs: theme value, mockup, light, dark.
fn listed() -> Vec<[&'static str; 4]> {
    DOCUMENT
        .lines()
        .filter(|line| line.starts_with("| `--"))
        .map(|line| {
            let cells: Vec<_> = line
                .trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().trim_matches('`'))
                .collect();
            cells
                .try_into()
                .unwrap_or_else(|_| panic!("a row of docs/theme.md has four cells: {line}"))
        })
        .collect()
}

#[test]
fn theme_has_the_values_listed_for_the_mockup() {
    let (light, dark) = theme_sets();
    let rows = listed();
    assert!(!rows.is_empty(), "docs/theme.md lists no value");

    let mut differences = Vec::new();
    for [name, _, listed_light, listed_dark] in rows {
        for (set, values, listed) in [
            ("light", &light, listed_light),
            ("dark", &dark, listed_dark),
        ] {
            let value = values.get(name).map(String::as_str);
            if value != Some(listed) {
                let value = value.unwrap_or("not defined");
                differences.push(format!(
                    "{name} ({set}): theme.css has {value}, docs/theme.md lists {listed}"
                ));
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
