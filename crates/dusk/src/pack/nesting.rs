//! How deep a TOML file nests, found before it is parsed. The parser limits nesting and the parts
//! of a key each on their own; multiplied, they use up the stack while it parses.

/// Open brackets and dots outside texts, together, in one statement. No file of a pack needs more
/// than a few.
const DEEPEST: usize = 32;

/// What ends a bare word.
const SEPARATORS: &[u8] = b".=,[]{} \t#\r\n";

/// The line on which the file nests deeper than a pack may, if it does.
///
/// Texts and comments are skipped as the parser reads them. A quote inside a bare word starts no
/// text, and only the matching bracket closes one, so that a broken file counts as no less deep.
pub(super) fn too_deep(content: &str) -> Option<usize> {
    let bytes = content
        .strip_prefix('\u{feff}')
        .unwrap_or(content)
        .as_bytes();
    let (mut at, mut line, mut dots) = (0, 1, 0);
    let mut open = Vec::new();
    while let Some(&byte) = bytes.get(at) {
        let end = match byte {
            b'"' | b'\'' => text_end(bytes, at),
            b'#' => word_end(bytes, at, b"\r\n"),
            _ if SEPARATORS.contains(&byte) => at + 1,
            _ => word_end(bytes, at, SEPARATORS),
        };
        match byte {
            b'[' => open.push(b']'),
            b'{' => open.push(b'}'),
            b']' | b'}' if open.last() == Some(&byte) => {
                open.pop();
            }
            b'.' => dots += 1,
            b'\n' if open.is_empty() => dots = 0,
            _ => {}
        }
        if open.len() + dots > DEEPEST {
            return Some(line);
        }
        line += bytes[at..end].iter().filter(|b| **b == b'\n').count();
        at = end;
    }
    None
}

/// Where the first of these bytes is, from `at` on.
fn word_end(bytes: &[u8], at: usize, ends: &[u8]) -> usize {
    bytes[at..]
        .iter()
        .position(|byte| ends.contains(byte))
        .map_or(bytes.len(), |length| at + length)
}

/// Where the text that starts with the quote at `at` ends.
fn text_end(bytes: &[u8], at: usize) -> usize {
    let quote = bytes[at];
    let three = [quote; 3];
    let long = bytes[at..].starts_with(&three);
    let mut next = at + if long { 3 } else { 1 };
    while next < bytes.len() {
        if quote == b'"' && bytes[next] == b'\\' {
            // An escaped quote or backslash ends nothing.
            let escaped = matches!(bytes.get(next + 1), Some(b'"' | b'\\'));
            next += if escaped { 2 } else { 1 };
        } else if long && bytes[next..].starts_with(&three) {
            // Up to two more quotes belong to the text.
            let more = bytes[next + 3..].iter().take(2);
            return next + 3 + more.take_while(|byte| **byte == quote).count();
        } else if !long && bytes[next] == quote {
            return next + 1;
        } else if !long && bytes[next] == b'\n' {
            return next;
        } else {
            next += 1;
        }
    }
    bytes.len()
}
