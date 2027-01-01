//! A text of a pack is plain: no control characters, markup or links, not too long, and only
//! variables of the catalog in `{{…}}`.

const LONGEST: usize = 10_000;

/// What is wrong with a text, if anything. `variables` are the names the catalog publishes.
pub(super) fn problem(text: &str, variables: &[&str]) -> Option<String> {
    if text.chars().count() > LONGEST {
        return Some("is longer than 10,000 characters".into());
    }
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let line_end = c == '\r' && chars.peek() == Some(&'\n');
        if c.is_control() && !matches!(c, '\n' | '\t') && !line_end {
            return Some(format!("has the control character U+{:04X}", u32::from(c)));
        }
    }
    let tag = text.match_indices('<').any(|(at, _)| {
        text[at + 1..]
            .starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'))
    });
    if tag {
        return Some("has an HTML or script tag".into());
    }
    if text.contains("](") || text.contains("][") {
        return Some("has a link or an image".into());
    }
    if text.contains("://") || text.split_whitespace().any(is_address) {
        return Some("has a link".into());
    }
    let mut rest = text;
    while let Some((_, after)) = rest.split_once("{{") {
        let Some((name, after)) = after.split_once("}}") else {
            return Some("has {{ without }}".into());
        };
        let name = name.trim();
        if !variables.contains(&name) {
            return Some(format!("{{{{{name}}}}}: not a variable of the catalog"));
        }
        rest = after;
    }
    None
}

/// Whether a word is an address without `://`.
fn is_address(word: &str) -> bool {
    let word = word
        .trim_start_matches(|c: char| !c.is_alphanumeric() && c != '/')
        .to_ascii_lowercase();
    [
        "www.",
        "mailto:",
        "tel:",
        "javascript:",
        "data:",
        "file:",
        "//",
    ]
    .iter()
    .any(|start| {
        word.strip_prefix(start).is_some_and(|rest| {
            rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '+' || c == '/')
        })
    })
}
