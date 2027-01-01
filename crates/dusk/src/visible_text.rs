//! Checks that the web client writes no visible text outside its language files.
//! It lives beside the server so that its own list of words is not client code.
//! See docs/languages.md.

use std::{collections::BTreeSet, env, fs, path::Path};

use crate::language_files;

/// Strings of the client's Rust code that are never shown: names that the browser reads, and names
/// of placeholders.
const NOT_TEXT: [&str; 47] = [
    "(prefers-color-scheme: dark)",
    "alert",
    "bad",
    "banner",
    "blocker",
    "button",
    "choice",
    "count",
    "dark",
    "data-default-language",
    "data-theme",
    "date",
    "day",
    "dusk.language",
    "dusk.theme",
    "en",
    "error",
    "events.action.{key}",
    "events.capability.{key}",
    "good",
    "hour",
    "info",
    "lang",
    "label",
    "light",
    "lowercase",
    "minute",
    "month",
    "name",
    "neutral",
    "nl",
    "page",
    "search",
    "shown",
    "start",
    "status",
    "submit",
    "success",
    "system",
    "tab",
    "text",
    "title",
    "toast",
    "total",
    "value",
    "warning",
    "year",
];
/// `aria-busy` and `aria-disabled` take this one.
const ARIA_VALUE: &str = "true";
/// Macros whose strings are not shown on the page: paths, and lines of the browser console.
const MACROS: [&str; 5] = ["debug_warn", "error", "include_str", "path", "warn"];
/// Functions whose string names something in the page: a selector, a class, or a part of an
/// element's id.
const LOOKUPS: [&str; 4] = ["draw", "matches", "part", "query_selector_all"];
/// Attributes whose value is not shown. `data-` attributes are not either.
const HIDDEN_ATTRIBUTES: [&str; 22] = [
    "aria-autocomplete",
    "aria-hidden",
    "aria-live",
    "autocomplete",
    "class",
    "d",
    "fill",
    "for",
    "href",
    "id",
    "rel",
    "role",
    "scope",
    "spellcheck",
    "stroke",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-width",
    "tabindex",
    "target_arch",
    "type",
    "viewBox",
];
/// Attributes whose value a person sees or hears, so it must come from a language file.
const SHOWN_ATTRIBUTES: [&str; 7] = [
    "alt",
    "aria-description",
    "aria-label",
    "aria-roledescription",
    "aria-valuetext",
    "placeholder",
    "title",
];

#[derive(Debug, PartialEq)]
enum Token {
    /// A string literal, without its quotes.
    Text(String),
    Word(String),
    Mark(char),
}

/// The words, marks and strings of Rust code, each with its line. Comments are left out.
fn tokens(code: &str) -> Vec<(usize, Token)> {
    let chars: Vec<char> = code.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let in_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut found = Vec::new();
    let (mut i, mut line) = (0, 1);
    while i < chars.len() {
        let (start, c) = (i, chars[i]);
        // A raw string starts with `r`, then `#` as often as it ends with it, then `"`.
        let hashes = chars[i + 1..].iter().take_while(|c| **c == '#').count();
        if c == '/' && at(i + 1) == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && at(i + 1) == '*' {
            let mut depth = 0;
            while i < chars.len() {
                if chars[i] == '/' && at(i + 1) == '*' {
                    (depth, i) = (depth + 1, i + 2);
                } else if chars[i] == '*' && at(i + 1) == '/' {
                    (depth, i) = (depth - 1, i + 2);
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if c == 'r' && at(i + 1 + hashes) == '"' {
            i += 2 + hashes;
            let body = i;
            while i < chars.len() && !(chars[i] == '"' && (1..=hashes).all(|n| at(i + n) == '#')) {
                i += 1;
            }
            found.push((line, Token::Text(chars[body..i].iter().collect())));
            i += 1 + hashes;
        } else if c == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += if chars[i] == '\\' { 2 } else { 1 };
            }
            let text = chars[start + 1..i.min(chars.len())].iter().collect();
            found.push((line, Token::Text(text)));
            i += 1;
        } else if c == '\'' && (at(i + 1) == '\\' || at(i + 2) == '\'') {
            // A character, not the start of a lifetime.
            i += 3;
            while i <= chars.len() && at(i - 1) != '\'' {
                i += 1;
            }
        } else if in_word(c) {
            while i < chars.len() && in_word(chars[i]) {
                i += 1;
            }
            found.push((line, Token::Word(chars[start..i].iter().collect())));
        } else {
            if !c.is_whitespace() {
                found.push((line, Token::Mark(c)));
            }
            i += 1;
        }
        let end = i.min(chars.len());
        line += chars[start..end].iter().filter(|c| **c == '\n').count();
    }
    found
}

/// Where the bracket that opens at `from` closes.
fn closing(tokens: &[(usize, Token)], from: usize) -> usize {
    let mut depth = 0;
    for (at, (_, token)) in tokens.iter().enumerate().skip(from) {
        match token {
            Token::Mark('(' | '[' | '{') => depth += 1,
            Token::Mark(')' | ']' | '}') => {
                depth -= 1;
                if depth == 0 {
                    return at;
                }
            }
            _ => {}
        }
    }
    tokens.len()
}

/// The code that reaches the page: without `cfg` attributes, and without what is only for tests.
fn shipped(tokens: Vec<(usize, Token)>) -> Vec<(usize, Token)> {
    let mark = |at: usize, c: char| matches!(tokens.get(at), Some((_, Token::Mark(m))) if *m == c);
    let word = |at: usize, w: &str| matches!(tokens.get(at), Some((_, Token::Word(n))) if n == w);
    let mut kept = BTreeSet::new();
    let mut at = 0;
    while at < tokens.len() {
        if mark(at, '#') && mark(at + 1, '[') && word(at + 2, "cfg") {
            let end = closing(&tokens, at + 1);
            let only_tests = word(at + 4, "test") && mark(at + 5, ')');
            at = end + 1;
            if only_tests {
                // The item ends with `;`, or with the block that it opens.
                while at < tokens.len() && !mark(at, ';') && !mark(at, '{') {
                    at = match tokens[at].1 {
                        Token::Mark('(' | '[') => closing(&tokens, at) + 1,
                        _ => at + 1,
                    };
                }
                at = if mark(at, '{') {
                    closing(&tokens, at) + 1
                } else {
                    at + 1
                };
            }
        } else {
            kept.insert(at);
            at += 1;
        }
    }
    tokens
        .into_iter()
        .enumerate()
        .filter_map(|(at, token)| kept.contains(&at).then_some(token))
        .collect()
}

/// The name before the `=` that precedes the string at `at`, such as `aria-label`.
fn attribute(tokens: &[(usize, Token)], at: usize) -> Option<String> {
    let mut i = at.checked_sub(1)?;
    if tokens[i].1 != Token::Mark('=') {
        return None;
    }
    let mut name = Vec::new();
    while let Some((_, Token::Word(word))) = i.checked_sub(1).map(|i| &tokens[i]) {
        name.insert(0, word.clone());
        i -= 1;
        if i == 0 || tokens[i - 1].1 != Token::Mark('-') {
            break;
        }
        i -= 1;
    }
    (!name.is_empty()).then(|| name.join("-"))
}

/// Whether a string holds a letter, apart from escapes and `{…}` places.
fn has_letters(text: &str) -> bool {
    let mut chars = text.chars();
    let mut places = 0;
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '{' => places += 1,
            '}' => places -= 1,
            c if places <= 0 && c.is_alphabetic() => return true,
            _ => {}
        }
    }
    false
}

/// An address on this server, such as `/tasks`.
fn is_address(text: &str) -> bool {
    text.starts_with('/') && !text.contains(char::is_whitespace)
}

/// Where the tag that starts at `from` ends. A `>` inside brackets or in `->` does not end it.
fn tag_end(tokens: &[(usize, Token)], from: usize) -> usize {
    let (mut at, mut depth) = (from, 0);
    while at < tokens.len() {
        match tokens[at].1 {
            Token::Mark('(' | '[' | '{') => at = closing(tokens, at),
            Token::Mark('<') => depth += 1,
            Token::Mark('>') if tokens[at - 1].1 != Token::Mark('-') => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        at += 1;
    }
    at
}

/// Reads what the `view!` block between `from` and `to` puts into elements. Notes where its strings
/// stand, and finds the words written there without quotes.
fn content(
    tokens: &[(usize, Token)],
    from: usize,
    to: usize,
    strings: &mut BTreeSet<usize>,
    found: &mut Vec<(usize, String)>,
) {
    let mut words: Vec<(usize, &str)> = Vec::new();
    let mut at = from;
    while at <= to {
        let next = match tokens.get(at) {
            Some((line, Token::Word(word))) if at < to => {
                words.push((*line, word));
                at += 1;
                continue;
            }
            // A sign between words, such as a comma, does not end them.
            Some((_, Token::Mark(c))) if at < to && !"<{".contains(*c) => {
                at += 1;
                continue;
            }
            Some((_, Token::Mark('<'))) if at < to => tag_end(tokens, at) + 1,
            Some((_, Token::Mark('{'))) if at < to => {
                let end = closing(tokens, at);
                // A block that is one string shows it as it is.
                if end == at + 2 {
                    strings.insert(at + 1);
                }
                end + 1
            }
            Some((_, Token::Text(_))) if at < to => {
                strings.insert(at);
                at + 1
            }
            _ => to + 1,
        };
        if words.iter().any(|(_, word)| has_letters(word)) {
            let text: Vec<&str> = words.iter().map(|(_, word)| *word).collect();
            found.push((words[0].0, text.join(" ")));
        }
        words.clear();
        at = next;
    }
}

/// Whether the string is a template for an element's id, such as `{id}-title`.
fn is_id(text: &str) -> bool {
    text.contains('{')
        && text.contains('-')
        && !text.contains(|c: char| c.is_whitespace() || c.is_uppercase())
}

/// Whether the string is the path of a shape in an SVG picture, such as `M13 6h8`.
fn is_path_data(text: &str) -> bool {
    text.strip_prefix(['M', 'm']).is_some_and(|rest| {
        rest.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.')
            && rest
                .chars()
                .all(|c| c.is_ascii_digit() || "MmZzLlHhVvCcSsQqTtAa .,-".contains(c))
    })
}

/// The visible texts written in Rust code, each with its line.
fn in_rust(code: &str, keys: &BTreeSet<String>) -> Vec<(usize, String)> {
    let tokens = shipped(tokens(code));
    let mark = |at: usize, c: char| matches!(tokens.get(at), Some((_, Token::Mark(m))) if *m == c);
    let mut found = Vec::new();
    // Where the strings stand that an element shows.
    let mut strings = BTreeSet::new();
    for (at, (_, token)) in tokens.iter().enumerate() {
        if matches!(token, Token::Word(word) if word == "view") && mark(at + 1, '!') {
            let end = closing(&tokens, at + 2);
            content(&tokens, at + 3, end, &mut strings, &mut found);
        }
    }
    for (at, (line, token)) in tokens.iter().enumerate() {
        let Token::Text(text) = token else {
            continue;
        };
        if !has_letters(text) {
            continue;
        }
        let name = attribute(&tokens, at);
        let name = name.as_deref();
        let shown = strings.contains(&at) || name.is_some_and(|n| SHOWN_ATTRIBUTES.contains(&n));
        let word = |at: usize, names: &[&str]| matches!(tokens.get(at), Some((_, Token::Word(w))) if names.contains(&w.as_str()));
        // The argument of a macro or of a function that does not show it.
        let argument = at >= 3
            && mark(at - 1, '(')
            && (word(at - 2, &LOOKUPS) || mark(at - 2, '!') && word(at - 3, &MACROS));
        // What is compared, or a pattern of a `match`, is not what reaches the page.
        let compared = at >= 2 && mark(at - 1, '=') && (mark(at - 2, '=') || mark(at - 2, '!'));
        let pattern =
            (mark(at + 1, '=') && mark(at + 2, '>')) || mark(at + 1, '|') || word(at + 1, &["if"]);
        let hidden = name.is_some_and(|n| HIDDEN_ATTRIBUTES.contains(&n) || n.starts_with("data-"))
            || argument
            || compared
            || pattern
            || keys.contains(text)
            || is_address(text)
            || is_id(text)
            || is_path_data(text)
            || NOT_TEXT.contains(&text.as_str())
            || text == ARIA_VALUE;
        if shown || !hidden {
            found.push((*line, text.clone()));
        }
    }
    found.sort();
    found
}

/// Whether the text is nothing but `{{key}}` places and signs, with keys of the language files.
fn only_keys(text: &str, keys: &BTreeSet<String>) -> bool {
    let mut parts = text.split("{{");
    let before = parts.next().unwrap_or_default();
    !has_letters(before)
        && parts.all(|part| {
            part.split_once("}}")
                .is_some_and(|(key, after)| keys.contains(key) && !has_letters(after))
        })
}

/// The visible texts written in an HTML page or an SVG picture.
fn in_markup(code: &str, keys: &BTreeSet<String>) -> Vec<String> {
    let mut code = code.to_string();
    while let Some(start) = code.find("<!--") {
        let end = code[start..]
            .find("-->")
            .map_or(code.len(), |end| start + end + 3);
        code.replace_range(start..end, "");
    }
    let mut found = Vec::new();
    let mut rest = code.as_str();
    while !rest.is_empty() {
        let (text, tag) = rest.split_at(rest.find('<').unwrap_or(rest.len()));
        if !only_keys(text.trim(), keys) {
            found.push(text.trim().to_string());
        }
        let mut quote = None;
        let end = tag.find(|c| {
            match quote {
                Some(open) if c == open => quote = None,
                None if c == '"' || c == '\'' => quote = Some(c),
                _ => {}
            }
            quote.is_none() && c == '>'
        });
        let (tag, after) = tag.split_at(end.map_or(tag.len(), |end| end + 1));
        for name in SHOWN_ATTRIBUTES.iter().chain(&["label", "value"]) {
            for (at, _) in tag.match_indices(&format!("{name}=")) {
                if !tag[..at].ends_with(char::is_whitespace) {
                    continue;
                }
                let value = &tag[at + name.len() + 1..];
                let value = match value.chars().next() {
                    Some(q @ ('"' | '\'')) => value[1..].split(q).next(),
                    _ => value.split([' ', '>']).next(),
                };
                let value = value.unwrap_or_default();
                if !only_keys(value, keys) {
                    found.push(value.to_string());
                }
            }
        }
        rest = after;
    }
    found
}

/// The texts that a style sheet puts on the page with `content`.
fn in_style(code: &str) -> Vec<String> {
    code.split([';', '{', '}'])
        .filter_map(|declaration| declaration.rsplit("*/").next()?.split_once(':'))
        .filter(|(property, value)| {
            property.trim() == "content"
                && value.split(['"', '\'']).skip(1).step_by(2).any(has_letters)
        })
        .map(|(_, value)| value.trim().to_string())
        .collect()
}

/// `keys` are those of all language files. `shell` are those of the shared files, the only ones
/// that the server fills into a page.
fn check(
    client: &Path,
    folder: &Path,
    keys: &BTreeSet<String>,
    shell: &BTreeSet<String>,
    checked: &mut usize,
    found: &mut Vec<String>,
) {
    for entry in fs::read_dir(folder).expect("the client folder can be listed") {
        let path = entry.expect("the client folder can be listed").path();
        if path.is_dir() {
            if path != client.join("target") {
                check(client, &path, keys, shell, checked, found);
            }
            continue;
        }
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !["css", "html", "js", "rs", "svg"].contains(&extension) {
            continue;
        }
        let code = fs::read_to_string(&path).expect("a client file can be read");
        *checked += 1;
        let name = path.strip_prefix(client).expect("a file of the client");
        let name = format!("crates/client/{}", name.display());
        match extension {
            "rs" => {
                for (line, text) in in_rust(&code, keys) {
                    found.push(format!("{name}:{line}: {text:?}"));
                }
            }
            "css" => found.extend(in_style(&code).iter().map(|t| format!("{name}: {t:?}"))),
            "js" => found.push(format!("{name}: this check cannot read JavaScript")),
            _ => found.extend(
                in_markup(&code, shell)
                    .iter()
                    .map(|t| format!("{name}: {t:?}")),
            ),
        }
    }
}

#[test]
fn no_visible_text_is_written_outside_the_language_files() {
    let server = env::var("CARGO_MANIFEST_DIR").expect("cargo names the package folder");
    let client = Path::new(&server).join("../client");
    let english = fs::read_to_string(client.join("locales/en.json")).expect("the English file");
    let english: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&english).expect("the English file is read");
    let shell = english.keys().cloned().collect();
    let [all, _] = language_files::all_texts();
    let keys = all.into_keys().collect();
    let (mut checked, mut found) = (0, Vec::new());
    check(&client, &client, &keys, &shell, &mut checked, &mut found);
    assert!(checked > 0, "no client file was checked");
    assert!(
        found.is_empty(),
        "visible text belongs in the language files (see docs/languages.md):\n{}",
        found.join("\n")
    );
}

#[test]
fn visible_text_is_told_from_other_code() {
    let keys = BTreeSet::from(["nav.tasks".to_string()]);
    for code in [
        r#"view! { <p>"Planted words here"</p> }"#,
        r#"view! { <p>Planted words here</p> }"#,
        r#"view! { <p>Zebra words {t("nav.tasks")}</p> }"#,
        r#"view! { <p>Hello there <b>{t("nav.tasks")}</b></p> }"#,
        r#"view! { <p><b/>after it</p> }"#,
        r#"view! { <p>{t("nav.tasks")} left<br/></p> }"#,
        r#"view! { <p>"page" {t("nav.tasks")}</p> }"#,
        r#"view! { <nav aria-label="Planted words here"/> }"#,
        r#"view! { <input placeholder="Planted"/> }"#,
        r#"view! { <p title="page"></p> }"#,
        r#"view! { <NavLink href="/x" label="Planted"/> }"#,
        r#"let text = format!("{title} - Dusk");"#,
        r##"const TEXT: &str = r#"Planted"#;"##,
        "#[cfg(test)]\nmod tests {}\nconst TEXT: &str = \"Planted\";",
        r#"match kind { Kind::Good => "Planted" }"#,
        r#"view! { <p>{move || "Planted"}</p> }"#,
        r#"let id = format!("Part-{n} of it");"#,
        r#"let shape = "Move 3 up";"#,
    ] {
        assert!(!in_rust(code, &keys).is_empty(), "missed in {code}");
    }
    for code in [
        r#"view! { <p class="side" data-test="x" tabindex="-1">{t("nav.tasks")}</p> }"#,
        r#"view! { <A<T> href="/x" on:click=move |_| -> () { f() }>{move || 1}</A> }"#,
        "view! { <p>({count}), {total}.</p> }",
        "// \"A comment\"\n/* \"and another\" */",
        "#[cfg(test)]\nmod tests { const TEXT: &str = \"Save\"; }",
        r#"fn f<'a>(x: &'a str) -> char { '"' }"#,
        r#"match key { "ArrowUp" | "Tab" if open => {} "Enter" => {} }"#,
        r#"key == "ArrowDown" && field.matches(":disabled")"#,
        r#"let id = format!("{id}-title"); Path("M13 6h8")"#,
        r#"view! { <div>{icon.draw("nav-icon")}</div> }"#,
    ] {
        assert_eq!(in_rust(code, &keys), Vec::new(), "found in {code}");
    }
    for code in [
        "<p>Planted</p>",
        r#"<img alt="Planted">"#,
        "<title>{{nav.none}}</title>",
    ] {
        assert!(!in_markup(code, &keys).is_empty(), "missed in {code}");
    }
    let page = r#"<!doctype html><meta content="width=1"><p>{{nav.tasks}}</p><!-- A -->"#;
    assert_eq!(in_markup(page, &keys), Vec::<String>::new());
    assert!(!in_style(r#"a::after { content: "New"; }"#).is_empty());
    assert!(in_style(r#"a { content: ""; justify-content: center; }"#).is_empty());
}
