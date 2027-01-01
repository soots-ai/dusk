//! The check against the small pack in `tests/small/`, and against changed copies of it.

use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Write},
    path::Path,
};

use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

use super::*;

const STRUCTURE: &str = "supplier-check/structure.toml";
const DECISIONS: &str = "supplier-check/decisions.toml";
const ENGLISH: &str = "supplier-check/languages/en/texts.toml";
const DUTCH: &str = "supplier-check/languages/nl/texts.toml";

/// The files of the small pack, by their name in the zip.
fn small() -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, folder: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, files);
            } else {
                let name = path.strip_prefix(root).unwrap().to_str().unwrap();
                files.insert(name.to_string(), fs::read(&path).unwrap());
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/pack/tests/small");
    let mut files = BTreeMap::new();
    walk(&root, &root, &mut files);
    files
}

fn zipped(files: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    zipped_with(files, CompressionMethod::Deflated)
}

fn zipped_with(files: &BTreeMap<String, Vec<u8>>, method: CompressionMethod) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        let options = SimpleFileOptions::default().compression_method(method);
        zip.start_file(name.as_str(), options).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn replaced(file: &str, old: &str, new: &str) -> BTreeMap<String, Vec<u8>> {
    let mut files = small();
    let content = String::from_utf8(files[file].clone()).unwrap();
    assert!(content.contains(old), "{file} has no {old}");
    files.insert(file.to_string(), content.replacen(old, new, 1).into_bytes());
    files
}

fn with(name: &str, content: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut files = small();
    files.insert(name.to_string(), content.to_vec());
    files
}

#[track_caller]
fn refused(files: &BTreeMap<String, Vec<u8>>, says: &[&str]) {
    let message = match check(&zipped(files)) {
        Ok(_) => panic!("accepted"),
        Err(refusal) => refusal.to_string(),
    };
    for part in says {
        assert!(message.contains(part), "no {part:?} in: {message}");
    }
}

#[test]
fn the_small_pack_is_accepted() {
    let checked = check(&zipped(&small())).unwrap();
    let summary = checked.summary;
    assert_eq!(summary.name, "Supplier check");
    assert_eq!(summary.version, "1.0.0");
    assert_eq!(summary.author, "Dusk");
    assert_eq!(summary.languages, ["nl"]);
    assert!(summary.adds.iter().all(|(_, ids)| !ids.is_empty()));
    assert!(checked.warnings.is_empty(), "{:?}", checked.warnings);
}

#[test]
fn an_unsafe_entry_is_refused() {
    for name in [
        "../escape.txt",
        "supplier-check/../../escape.txt",
        "/tmp/escape.txt",
        "supplier-check/templates/inner.zip",
        "supplier-check/questions/Upper.toml",
        "other/",
    ] {
        refused(
            &with(name, b"x"),
            &[name
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or(name)],
        );
    }
    let mut zip = ZipWriter::new_append(Cursor::new(zipped(&small()))).unwrap();
    let link = "supplier-check/templates/link";
    zip.add_symlink(link, "/etc/passwd", SimpleFileOptions::default())
        .unwrap();
    let message = check(&zip.finish().unwrap().into_inner()).unwrap_err();
    assert!(message.to_string().contains("templates/link: is a link"));
}

#[test]
fn a_zip_over_a_limit_is_refused() {
    let template = "supplier-check/templates/more.en.txt";
    refused(&with(template, &vec![b'a'; 2_000_001]), &["size of a file"]);
    refused(&with(template, &vec![b'a'; 1_900_000]), &["ratio"]);
    let mut many = small();
    for number in many.len()..501 {
        many.insert(
            format!("supplier-check/templates/{number}.en.txt"),
            b"x".into(),
        );
    }
    refused(&many, &["number of files"]);
    let large = vec![0; 20_000_001];
    let message = check(&large).unwrap_err();
    assert!(message.to_string().contains("packed size"));
}

#[test]
fn a_wrong_stated_size_is_refused() {
    let name = "supplier-check/templates/big.en.txt";
    let mut zip = zipped(&with(name, &vec![0; 5_000_000]));
    // The stated unpacked size, in the local header and in the central directory.
    for (signature, size, header) in [(b"PK\x03\x04", 22, 30), (b"PK\x01\x02", 24, 46)] {
        for at in 0..zip.len() - 4 {
            if zip[at..].starts_with(signature) && zip[at + header..].starts_with(name.as_bytes()) {
                zip[at + size..at + size + 4].copy_from_slice(&100_u32.to_le_bytes());
            }
        }
    }
    let message = check(&zip).unwrap_err().to_string();
    assert!(message.contains("declared uncompressed size"), "{message}");
}

#[test]
fn what_the_catalog_does_not_publish_is_refused() {
    for (file, old, key) in [
        (STRUCTURE, "\"supplier\"", "record_type"),
        (STRUCTURE, "\"service\"", "fields"),
        (STRUCTURE, "\"contracts\"", "relations"),
        (STRUCTURE, "\"supplier_sheet\"", "kind"),
        (STRUCTURE, "\"edit_records\"", "capability"),
        (DECISIONS, "\"record_count\"", "rule"),
    ] {
        let file_name = file.trim_start_matches("supplier-check/");
        refused(
            &replaced(file, old, "\"not_in_catalog\""),
            &[file_name, key, "not_in_catalog"],
        );
    }
    refused(
        &replaced(STRUCTURE, "\"edit_records\"", "\"owner\""),
        &["capability", "owner"],
    );
    refused(
        &replaced(
            "supplier-check/templates/supplier_email.en.txt",
            "{{today}}",
            "{{not_in_catalog}}",
        ),
        &["supplier_email.en.txt", "not_in_catalog"],
    );
}

#[test]
fn an_unknown_field_or_schema_is_refused() {
    for file in [
        "pack.toml",
        "intake.toml",
        "decisions.toml",
        "questions/suppliers.toml",
    ] {
        let mut files = small();
        let content = files.get_mut(&format!("supplier-check/{file}")).unwrap();
        content.splice(0..0, *b"surprise = \"x\"\n");
        refused(&files, &[file, "surprise: unknown field"]);
    }
    let about = "supplier-check/pack.toml";
    refused(
        &replaced(about, "schema = 1", "schema = 999"),
        &["pack.toml: schema"],
    );
    refused(
        &replaced(about, "signature = \"\"", "signature = \"abc\""),
        &["pack.toml: signature"],
    );
}

#[test]
fn a_gap_is_refused_in_the_default_language_and_a_warning_in_another() {
    let (english, dutch) = (
        "\"area.suppliers.title\" = \"Suppliers\"\n",
        "\"area.suppliers.title\" = \"Leveranciers\"\n",
    );
    refused(
        &replaced(ENGLISH, english, ""),
        &["languages/en/texts.toml: area.suppliers.title: missing"],
    );
    let gap = check(&zipped(&replaced(DUTCH, dutch, ""))).unwrap();
    assert!(gap.warnings[0].starts_with("languages/nl/texts.toml: area.suppliers.title"));

    let body = |language| format!("supplier-check/templates/supplier_email.{language}.txt");
    let mut files = small();
    files.remove(&body("en"));
    refused(&files, &["templates/supplier_email.en.txt: missing"]);
    let mut files = small();
    files.remove(&body("nl"));
    let gap = check(&zipped(&files)).unwrap();
    assert!(gap.warnings[0].starts_with("templates/supplier_email.nl.txt: missing"));
}

#[test]
fn a_duplicate_or_unused_key_is_refused() {
    let line = "\"area.suppliers.title\" = \"Suppliers\"\n";
    refused(
        &replaced(ENGLISH, line, &format!("{line}{line}")),
        &["languages/en/texts.toml: area.suppliers.title", "duplicate"],
    );
    refused(
        &replaced(ENGLISH, line, &format!("{line}nobody.uses.this = \"x\"\n")),
        &["languages/en/texts.toml: nobody.uses.this: the key is not used"],
    );
    refused(
        &replaced(
            "supplier-check/questions/suppliers.toml",
            "id = \"second_step\"",
            "id = \"uses_suppliers\"",
        ),
        &["questions/suppliers.toml", "uses_suppliers"],
    );
}

#[test]
fn rules_are_at_most_two_levels_deep() {
    let last = "rules = [\"questions_done\", \"risk_agreed\"]";
    refused(
        &replaced(
            DECISIONS,
            last,
            "rules = [\"other\"]\n[[rule]]\nid = \"other\"\nrule = \"any_of\"\n\
             rules = [\"signed_off\"]",
        ),
        &["decisions.toml: rule.", "loop"],
    );
    refused(
        &replaced(DECISIONS, last, "rules = [\"suppliers_ready\"]"),
        &["decisions.toml: rule.signed_off", "two levels"],
    );
}

#[test]
fn a_text_is_plain_and_not_too_long() {
    let title = "\"Suppliers\"";
    for text in [
        "\\u0007",
        "<b>x</b>",
        "<script>x</script>",
        "[x](https://example.org)",
        "![x](a.png)",
        "see www.example.org",
    ] {
        refused(
            &replaced(ENGLISH, title, &format!("\"{text}\"")),
            &["languages/en/texts.toml: area.suppliers.title"],
        );
    }
    refused(
        &with("supplier-check/templates/supplier_email.en.txt", b"\xff"),
        &["supplier_email.en.txt: is not UTF-8"],
    );
    let long = |length| format!("\"{}\"", "é".repeat(length));
    assert!(check(&zipped(&replaced(ENGLISH, title, &long(10_000)))).is_ok());
    refused(
        &replaced(ENGLISH, title, &long(10_001)),
        &["area.suppliers.title: is longer"],
    );
}

#[test]
fn a_broken_zip_is_refused_without_a_crash() {
    let zip = zipped(&small());
    for length in 0..zip.len() {
        assert!(check(&zip[..length]).is_err(), "{length}");
    }
    // Changed bytes may leave the pack acceptable: only a crash fails here.
    for at in 0..zip.len() {
        for flipped in [0x01, 0x80, 0xff] {
            let mut changed = zip.clone();
            changed[at] ^= flipped;
            let _ = check(&changed);
        }
    }
    // The first entry's own header says that it is encrypted.
    let mut encrypted = zip.clone();
    encrypted[6] |= 1;
    let message = check(&encrypted).unwrap_err();
    assert!(message.to_string().contains("is encrypted"), "{message}");
    // Stored, so that the ratio does not refuse it before it is parsed.
    let nested = format!("a = {}", "[".repeat(100_000));
    let files = with("supplier-check/pack.toml", nested.as_bytes());
    let message = check(&zipped_with(&files, CompressionMethod::Stored)).unwrap_err();
    assert!(message.to_string().starts_with("pack.toml:"), "{message}");
    assert_eq!(printable("a\x1b[31m\u{202e}b"), "a\\u{1b}[31m\\u{202e}b");
}

#[test]
fn deep_nesting_is_refused_without_using_up_a_small_stack() {
    // Each level and each part of a key is within the parser's own limits.
    let key = ["a"; 79].join(".");
    let nested = |before: &str, levels: usize| {
        let open = format!("{key} = {{{before}").repeat(levels);
        format!("{open}b = \"x\"{}", "}".repeat(levels))
    };
    let contents = [
        nested("", 40),
        nested("", 78),
        // Brackets that close nothing, and quotes that start no text.
        nested("y = ],", 40),
        nested("y = x\",", 40),
        format!("[{key}]\n{}", nested("", 40)),
    ];
    // The stack of a thread of the server.
    let checked = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            for file in ["intake.toml", "languages/en/texts.toml"] {
                for content in &contents {
                    let files = with(&format!("supplier-check/{file}"), content.as_bytes());
                    let message = check(&zipped_with(&files, CompressionMethod::Stored))
                        .unwrap_err()
                        .to_string();
                    assert!(
                        message.starts_with(&format!("{file}: line "))
                            && message.ends_with("nested too deeply"),
                        "{message}"
                    );
                }
            }
        })
        .unwrap();
    checked.join().unwrap();
}

#[test]
fn brackets_and_dots_in_texts_and_comments_do_not_nest() {
    let many = "[{.".repeat(100);
    let intake = format!(
        "# {many}\nquestions = [\n  \"uses_suppliers\", # {many}\n]\nprefill = [\"supplier\"]\n"
    );
    let files = with("supplier-check/intake.toml", intake.as_bytes());
    assert!(check(&zipped_with(&files, CompressionMethod::Stored)).is_ok());
    let line = "\"area.suppliers.title\" = \"Suppliers\"";
    for text in ["\"\"\"\n\\\"\"\" {{today}} [{.\"\"\"\"", "'{{today}} [{.'"] {
        let text = format!("\"area.suppliers.title\" = {text}");
        let files = replaced(ENGLISH, line, &text);
        assert!(check(&zipped(&files)).is_ok(), "{text}");
    }
}
