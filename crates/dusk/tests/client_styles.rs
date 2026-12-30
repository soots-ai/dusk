//! Checks that the web client's theme keeps its small set of text sizes.

use std::{collections::BTreeSet, fs};

const THEME: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../client/theme.css");

#[test]
fn theme_defines_six_text_sizes() {
    let theme = fs::read_to_string(THEME).expect("the theme file can be read");
    let sizes: BTreeSet<_> = theme
        .split([';', '{', '}'])
        .filter_map(|part| part.split_once(':'))
        .map(|(name, _)| name.trim())
        .filter(|name| name.starts_with("--font-size-"))
        .collect();
    assert_eq!(sizes.len(), 6, "the text sizes are {sizes:?}");
}
