//! Checks that the server asks for the name of a role only where roles are defined. Everywhere
//! else it asks the policy interface for a capability.

use std::{fs, path::Path};

const ROLES: [&str; 4] = ["administrator", "owner", "member", "viewer"];
/// The policy system and the table of roles: a file or folder with one of these in its name.
const EXEMPT: [&str; 4] = ["authorization", "policy", "role", "capabilit"];

/// The lines that compare something with the name of a role, in Rust or in SQL. Writing a name
/// down, as when a role is given to a person, is no comparison.
fn comparisons(code: &str) -> Vec<&str> {
    // A module of tests at the end of the file is not the server's.
    let code = code
        .split("#[cfg(test)]\nmod tests {")
        .next()
        .unwrap_or(code);
    let lower = code.to_ascii_lowercase();
    let mut found = Vec::new();
    for role in ROLES {
        for name in [
            format!("\"{role}\""),
            format!("'{role}'"),
            format!("role::{role}"),
        ] {
            for (at, _) in lower.match_indices(&name) {
                let (before, after) = (&lower[..at], &lower[at + name.len()..]);
                if compared_before(before, name.starts_with('\'')) || compared_after(after) {
                    let start = code[..at].rfind('\n').map_or(0, |end| end + 1);
                    found.push(code[start..].lines().next().unwrap_or_default().trim());
                }
            }
        }
    }
    found
}

fn compared_before(before: &str, sql: bool) -> bool {
    let statement = before.rsplit([';', '{', '}']).next().unwrap_or(before);
    let close = statement.trim_end().trim_end_matches("some(").trim_end();
    if sql {
        // `SET role = '…'` gives a role; after WHERE, AND or WHEN it asks for one.
        let asks = ["where ", "and ", "or ", "on ", "when ", "filter "];
        let asked = asks.iter().filter_map(|word| close.rfind(word)).max();
        let gives = close.rfind("set ").is_some_and(|set| asked < Some(set));
        let listed = close.rsplit_once("in (").is_some_and(|(_, list)| {
            list.chars()
                .all(|c| c.is_ascii_alphanumeric() || "', _".contains(c))
        });
        return listed || close.ends_with("<>") || (close.ends_with('=') && !gives);
    }
    ["==", "!=", ".eq(", ".ne(", " let"]
        .iter()
        .any(|end| close.ends_with(end))
        || statement.contains("matches!(")
}

fn compared_after(after: &str) -> bool {
    let after = after.trim_start_matches(')').trim_start();
    ["==", "!=", "=>", "|"]
        .iter()
        .any(|start| after.starts_with(start))
}

fn check(folder: &Path, checked: &mut usize, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).expect("the server's sources can be listed") {
        let path = entry.expect("the server's sources can be listed").path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name == "tests.rs" || EXEMPT.iter().any(|exempt| name.contains(exempt)) {
            continue;
        }
        if path.is_dir() {
            check(&path, checked, found);
        } else if name.ends_with(".rs") {
            *checked += 1;
            let code = fs::read_to_string(&path).expect("a source file can be read");
            for line in comparisons(&code) {
                found.push(format!("{}: {line}", path.display()));
            }
        }
    }
}

#[test]
fn only_the_policy_system_asks_for_the_name_of_a_role() {
    let (mut checked, mut found) = (0, Vec::new());
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    check(&source, &mut checked, &mut found);
    assert!(checked > 10, "only {checked} source files were checked");
    assert!(
        found.is_empty(),
        "ask the policy interface for a capability instead:\n{}",
        found.join("\n")
    );
}

#[test]
fn a_comparison_is_told_from_writing_a_name_down() {
    for code in [
        r#"if person.role == "administrator" {"#,
        r#"if "owner" != role {"#,
        r#"match role { "member" => 1, _ => 0 }"#,
        r#"match role { Some("owner") | None => 1 }"#,
        r#"if role.eq("viewer") {"#,
        "if role == Role::Administrator {",
        "if matches!(role, Role::Member) {",
        "if let Some(Role::Owner) = role {",
        r#""SELECT 1 FROM person WHERE role = 'administrator'""#,
        r#""UPDATE person SET status = 'x' WHERE role = 'owner'""#,
        r#""SELECT 1 FROM person WHERE role IN ('viewer', 'owner')""#,
    ] {
        assert!(!comparisons(code).is_empty(), "missed: {code}");
    }
    for code in [
        r#"set("owner", Value::Entity(owner));"#,
        r#"const RESERVED: [&str; 2] = ["workspace", "owner"];"#,
        r#"assign(person, "administrator").await?;"#,
        "assign(person, Role::Administrator).await?;",
        r#""INSERT INTO assignment (person, role) SELECT id, 'administrator' FROM new""#,
        r#""UPDATE assignment SET role = 'administrator' WHERE person = $1""#,
    ] {
        assert!(comparisons(code).is_empty(), "wrongly found: {code}");
    }
}
