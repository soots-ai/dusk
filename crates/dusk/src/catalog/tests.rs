//! The catalog against the record of what was published.

use std::collections::BTreeSet;

use serde_json::Value as Json;

use super::*;

/// One line for each published key.
const PUBLISHED: &str = include_str!("published.json");

fn text<'a>(item: &'a Json, key: &str) -> &'a str {
    item[key].as_str().unwrap_or_default()
}

fn items<'a>(item: &'a Json, key: &str) -> &'a [Json] {
    item[key].as_array().map_or(&[], Vec::as_slice)
}

/// Every key of the catalog as one line, such as `setting record_count.minimum number`.
fn keys(catalog: &Json) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for record_type in items(catalog, "record_types") {
        let name = text(record_type, "name");
        keys.insert(format!("record_type {name}"));
        if record_type["prefill"] == true {
            keys.insert(format!("prefill {name}"));
        }
        for field in items(record_type, "fields") {
            let (field, kind) = (text(field, "name"), text(field, "type"));
            keys.insert(format!("field {name}.{field} {kind}"));
        }
        for relation in items(record_type, "relations") {
            let (relation, target) = (text(relation, "name"), text(relation, "record_type"));
            keys.insert(format!("relation {name}.{relation} {target}"));
        }
    }
    for rule in items(catalog, "rules") {
        let name = text(rule, "name");
        keys.insert(format!("rule {name}"));
        for setting in items(rule, "settings") {
            let (setting, kind) = (text(setting, "name"), text(setting, "type"));
            keys.insert(format!("setting {name}.{setting} {kind}"));
        }
    }
    for kind in items(catalog, "work_area_kinds") {
        keys.insert(format!("work_area_kind {}", text(kind, "name")));
    }
    for variable in items(catalog, "variables") {
        let (name, kind) = (text(variable, "name"), text(variable, "type"));
        keys.insert(format!("variable {name} {kind}"));
    }
    for capability in items(catalog, "capabilities") {
        let capability = capability.as_str().unwrap_or_default();
        keys.insert(format!("capability {capability}"));
    }
    keys
}

#[test]
fn the_catalog_holds_exactly_what_was_published() {
    let published: BTreeSet<String> = serde_json::from_str(PUBLISHED).unwrap();
    let current = keys(&serde_json::to_value(catalog()).unwrap());
    let added: Vec<&String> = current.difference(&published).collect();
    let gone: Vec<&String> = published.difference(&current).collect();
    assert!(
        added.is_empty() && gone.is_empty(),
        "see docs/catalog.md\nnot recorded in published.json: {added:#?}\n\
         published but gone from the catalog: {gone:#?}"
    );
}
