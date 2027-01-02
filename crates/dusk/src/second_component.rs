//! Checks that the web client builds each component of its library only once: in the library.
//! It lives beside the server so that its own list of tags is not client code.
//! How a component is added to it is in `docs/components.md`.

use std::{env, fs, path::Path};

/// What shows that a piece of code builds a component of the library again.
struct Component {
    /// Its file or folder in `components/`.
    module: &'static str,
    /// The HTML elements that draw it, as a tag or as a call that creates one.
    elements: &'static [&'static str],
    /// Other text that draws it or copies it: a role, a type, its class.
    text: &'static [&'static str],
}

/// One entry for every component of the library.
const COMPONENTS: &[Component] = &[
    Component {
        module: "button",
        elements: &["button"],
        text: &[
            r#"role="button""#,
            r#"type="button""#,
            r#"type="submit""#,
            r#"type="reset""#,
            r#"class="button""#,
        ],
    },
    Component {
        module: "nav_link",
        elements: &["a"],
        // `</A>` closes the router's own link.
        text: &["</A>", r#"role="link""#, r#"class="nav-link""#],
    },
    Component {
        module: "card",
        elements: &["section"],
        text: &[
            r#"class="card""#,
            r#"class="card-head""#,
            r#"class="card-description""#,
            r#"class="card-action""#,
            r#"class="card-title""#,
            r#"class="card-body""#,
        ],
    },
    Component {
        module: "badge",
        elements: &[],
        text: &[r#"role="note""#, r#"class="badge""#],
    },
    Component {
        module: "table",
        elements: &["table", "thead", "tbody", "tr", "th", "td"],
        text: &[
            r#"role="table""#,
            r#"role="columnheader""#,
            r#"class="table""#,
            r#"class="table-scroll""#,
            r#"class="thsort""#,
        ],
    },
    Component {
        module: "text_field",
        elements: &["input"],
        text: &[
            r#"role="textbox""#,
            r#"class="field""#,
            r#"class="field-input""#,
        ],
    },
    Component {
        module: "searchable_select",
        elements: &["select", "option", "optgroup", "datalist"],
        text: &[
            r#"role="combobox""#,
            r#"role="listbox""#,
            r#"role="option""#,
            r#"class="select-popup""#,
            r#"class="select-option""#,
        ],
    },
    Component {
        module: "banner",
        elements: &[],
        text: &[r#"role="alert""#, r#"role="status""#, r#"class="banner""#],
    },
    Component {
        module: "dialog",
        elements: &["dialog"],
        text: &[
            r#"role="dialog""#,
            r#"role="alertdialog""#,
            "aria-modal",
            r#"class="dialog""#,
        ],
    },
    Component {
        module: "toast",
        elements: &[],
        text: &[r#"class="toast""#, r#"class="toasts""#],
    },
    Component {
        module: "page_header",
        elements: &[],
        text: &[r#"class="page-header""#],
    },
    Component {
        module: "tabs",
        elements: &[],
        text: &[
            r#"role="tablist""#,
            r#"role="tab""#,
            r#"class="tabs""#,
            r#"class="tab""#,
        ],
    },
    Component {
        module: "empty_state",
        elements: &[],
        text: &[r#"class="empty-state""#],
    },
    Component {
        module: "loading",
        elements: &[],
        text: &[r#"class="loading""#],
    },
    Component {
        module: "checkbox",
        elements: &[],
        text: &[
            r#"type="checkbox""#,
            r#"role="checkbox""#,
            r#"class="checkbox-input""#,
        ],
    },
    Component {
        module: "select",
        elements: &["select", "option", "optgroup"],
        text: &[],
    },
    Component {
        module: "text_area",
        elements: &["textarea"],
        text: &[],
    },
    Component {
        module: "date_field",
        elements: &[],
        text: &[r#"type="date""#],
    },
    Component {
        module: "file_field",
        elements: &[],
        text: &[r#"type="file""#, r#"class="file-input""#],
    },
    Component {
        module: "side_panel",
        elements: &["dialog"],
        text: &[r#"class="side-panel""#],
    },
    Component {
        module: "progress_bar",
        elements: &["progress"],
        text: &[r#"role="progressbar""#, r#"class="progress""#],
    },
    Component {
        module: "person",
        elements: &[],
        text: &[r#"class="person""#, r#"class="person-mark""#],
    },
    Component {
        module: "menu",
        elements: &["menu"],
        text: &[
            r#"role="menu""#,
            r#"role="menubar""#,
            r#"role="menuitem""#,
            r#"role="menuitemcheckbox""#,
            r#"role="menuitemradio""#,
            r#"aria-haspopup="menu""#,
            r#"class="menu""#,
            r#"class="menu-button""#,
            r#"class="menu-list""#,
            r#"class="menu-entry""#,
        ],
    },
    Component {
        module: "page_help",
        elements: &["aside"],
        text: &[
            r#"role="complementary""#,
            r#"class="page-help""#,
            r#"class="page-help-button""#,
        ],
    },
];

/// Client files that can hold markup.
const CODE: [&str; 3] = ["rs", "html", "js"];

/// Every place in `code` that builds a component: its line, the text found and the component.
fn second_implementations(code: &str) -> Vec<(usize, String, &'static str)> {
    // Whole line comments only talk about markup. The empty lines keep the line numbers.
    let code: String = code
        .lines()
        .map(|line| {
            if line.trim_start().starts_with("//") {
                "\n".to_string()
            } else {
                format!("{}\n", line.replace('\'', "\""))
            }
        })
        .collect();
    let mut found = Vec::new();
    for component in COMPONENTS {
        let mut note = |at: usize, text: &str| {
            let line = code[..at].matches('\n').count() + 1;
            found.push((line, text.to_string(), component.module));
        };
        for element in component.elements {
            let tag = format!("<{element}");
            for (at, _) in code.match_indices(&tag) {
                let next = code[at + tag.len()..].chars().next();
                if next.is_some_and(|c| c.is_whitespace() || c == '/' || c == '>') {
                    note(at, &tag);
                }
            }
            let call = format!("html::{element}");
            for (at, _) in code.match_indices(&call) {
                let next = code[at + call.len()..].chars().next();
                if !next.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    note(at, &call);
                }
            }
            let create = format!("create_element(\"{element}\")");
            for (at, _) in code.match_indices(&create) {
                note(at, &create);
            }
        }
        for text in component.text {
            for (at, _) in code.match_indices(text) {
                note(at, text);
            }
        }
    }
    found.sort();
    found
}

fn check(client: &Path, folder: &Path, checked: &mut usize, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).expect("the client folder can be listed") {
        let path = entry.expect("the client folder can be listed").path();
        if path.is_dir() {
            if path != client.join("target") && path != client.join("src/components") {
                check(client, &path, checked, found);
            }
            continue;
        }
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !CODE.contains(&extension) {
            continue;
        }
        let code = fs::read_to_string(&path).expect("a client file can be read");
        *checked += 1;
        let name = path.strip_prefix(client).expect("a file of the client");
        for (line, text, module) in second_implementations(&code) {
            found.push(format!(
                "crates/client/{}:{line}: {text} (use components::{module})",
                name.display()
            ));
        }
    }
}

fn client() -> std::path::PathBuf {
    let server = env::var("CARGO_MANIFEST_DIR").expect("cargo names the package folder");
    Path::new(&server).join("../client")
}

#[test]
fn no_component_is_built_outside_the_library() {
    let client = client();
    let (mut checked, mut found) = (0, Vec::new());
    check(&client, &client, &mut checked, &mut found);
    assert!(checked > 0, "no client file was checked");
    assert!(
        found.is_empty(),
        "use the component of the library (see docs/components.md):\n{}",
        found.join("\n")
    );
}

#[test]
fn every_component_of_the_library_is_listed() {
    let library = client().join("src/components");
    for entry in fs::read_dir(library).expect("the library can be listed") {
        let path = entry.expect("the library can be listed").path();
        let module = path.file_stem().and_then(|name| name.to_str());
        let module = module.expect("a module has a name");
        assert!(
            module == "mod" || COMPONENTS.iter().any(|c| c.module == module),
            "add {module} to COMPONENTS in crates/dusk/src/second_component.rs"
        );
    }
}

/// The page whose table says which mockup element each component stands for.
const DOCUMENT: &str = "docs/components.md";

#[test]
fn every_component_of_the_library_has_a_mockup_row() {
    let page = client().join("../..").join(DOCUMENT);
    let page = fs::read_to_string(page).expect("the page of the components can be read");
    let (_, after) = page
        .split_once("\n## The components and the mockup\n")
        .expect("the page has the table of the mockup elements");
    let table = after.split("\n## ").next().unwrap_or(after);
    // Each row: the file, the mockup element or `none`, and a note.
    let rows: Vec<Vec<&str>> = table
        .lines()
        .filter(|line| line.starts_with("| `"))
        .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
        .collect();

    let library = client().join("src/components");
    for entry in fs::read_dir(library).expect("the library can be listed") {
        let path = entry.expect("the library can be listed").path();
        let module = path.file_stem().and_then(|name| name.to_str());
        let module = module.expect("a module has a name");
        if module == "mod" {
            continue;
        }
        let file = format!("`{module}.rs`");
        let row = rows.iter().find(|row| row[0] == file);
        assert!(
            row.is_some_and(|row| {
                row.len() == 3 && !row[1].is_empty() && (row[1] != "none" || !row[2].is_empty())
            }),
            "add {module} to the table of the mockup elements in {DOCUMENT}: its selector, \
             or `none` and the reason"
        );
    }
}

#[test]
fn markup_of_a_component_is_told_from_other_code() {
    for code in [
        r#"view! { <button>"x"</button> }"#,
        "<button\ntype=\"button\"\n>\"x\"</button>",
        r#"view! { <a href="/x">"x"</a> }"#,
        r#"view! { <A href="/x">"x"</A> }"#,
        r#"view! { <div role="button" tabindex="0"/> }"#,
        "<span role='link'>x</span>",
        r#"view! { <input type="submit"/> }"#,
        "leptos::html::button().child(1)",
        r#"document.create_element("a")"#,
    ] {
        assert!(!second_implementations(code).is_empty(), "missed in {code}");
    }
    for code in [
        r#"view! { <Button label="x" on_press=save/> }"#,
        r#"view! { <NavLink href="/x" label="x"/> }"#,
        "// The <button> of the library.",
        "fn first<'a>(x: &'a str) -> Vec<A> {}",
        "view! { <article><abbr>\"x\"</abbr></article> }",
        "let node = NodeRef::<html::Article>::new();",
    ] {
        assert_eq!(second_implementations(code), Vec::new(), "found in {code}");
    }
    let lines: Vec<usize> = second_implementations("// a\n\n<a\n>")
        .into_iter()
        .map(|(line, ..)| line)
        .collect();
    assert_eq!(lines, [3]);
}
