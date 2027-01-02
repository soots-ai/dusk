//! What the files of a pack say: their keys, the names of the catalog they use and how they refer
//! to each other. A field that is not read here is refused.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;
use toml::{Table, Value};

use super::{
    nesting,
    outline::{Choice, Outline, Phase, Question, Words, WorkPackage},
    text, Checked, Refusal,
};
use crate::catalog;

const SCHEMA: i64 = 1;
const REQUIRED: [&str; 4] = [
    "pack.toml",
    "intake.toml",
    "structure.toml",
    "decisions.toml",
];
const ANSWERS: [&str; 3] = ["yes_no", "text", "choice"];

/// What an acceptable pack says about itself and adds.
#[derive(Debug)]
pub(crate) struct Summary {
    pub name: String,
    pub version: String,
    pub author: String,
    pub default_language: String,
    /// The other languages of the pack.
    pub languages: Vec<String>,
    /// The description in each language that has it, by the code of the language.
    pub description: BTreeMap<String, String>,
    /// The ids of what the pack adds, by what it is.
    pub adds: Vec<(&'static str, Vec<String>)>,
    /// What starting a procedure takes.
    pub outline: Outline,
}

pub(super) fn check(files: BTreeMap<String, Vec<u8>>) -> Result<Checked, Refusal> {
    let catalog = Catalog::published()?;
    let files = Files::read(files, &catalog)?;
    let mut pack = Pack {
        catalog,
        keys: BTreeMap::new(),
        used: Used::default(),
        outline: Outline::default(),
        asked: BTreeMap::new(),
    };

    let mut about = files.fields("pack.toml")?;
    match about.take("schema") {
        Some(Value::Integer(SCHEMA)) => {}
        Some(other) => {
            return Err(about.refuse("schema", format!("unknown schema version {other}")))
        }
        None => return Err(about.refuse("schema", "is missing")),
    }
    let name = about.line("name")?;
    let version = about.line("version")?;
    if !is_version(&version) {
        return Err(about.refuse("version", "must be three numbers, such as 1.0.0"));
    }
    pack.outline.version.clone_from(&version);
    let author = about.line("author")?;
    let description = about.line("description")?;
    pack.name_text(&about, "description", description.clone())?;
    let default_language = about.line("default_language")?;
    match about.take("signature") {
        None => {}
        Some(Value::String(signature)) if signature.is_empty() => {}
        Some(_) => return Err(about.refuse("signature", "a pack cannot be signed yet")),
    }
    pack.outline.max_active = match about.take("max_active_procedures") {
        None => None,
        Some(Value::Integer(number)) if number > 0 => Some(number),
        Some(_) => {
            return Err(about.refuse(
                "max_active_procedures",
                "must be a whole number of 1 or more",
            ))
        }
    };
    about.finish()?;
    if !files.texts.contains_key(&default_language) {
        return Err(Refusal::new(
            format!("languages/{default_language}/texts.toml"),
            "is missing: pack.toml names it as the default language",
        ));
    }

    let questions = pack.questions(&files)?;
    let mut decisions_file = files.fields("decisions.toml")?;
    let decisions = pack.agreements(&mut decisions_file, "decision", "title")?;
    let confirmations = pack.agreements(&mut decisions_file, "confirmation", "text")?;
    let known = Known {
        questions: &questions,
        decisions: &decisions,
        confirmations: &confirmations,
    };
    let rules = pack.rules(&mut decisions_file, &known)?;
    decisions_file.finish()?;
    let (phases, areas) = pack.areas(&files, &questions, &rules)?;
    pack.intake(&files, &questions)?;

    for (what, ids, used) in [
        ("question", &questions, &pack.used.questions),
        ("decision", &decisions, &pack.used.decisions),
        ("confirmation", &confirmations, &pack.used.confirmations),
        ("rule", &rules, &pack.used.rules),
    ] {
        if let Some((id, file)) = ids.iter().find(|(id, _)| !used.contains(*id)) {
            return Err(Refusal::new(
                format!("{file}: {what}.{id}"),
                format!("the {what} is not used"),
            ));
        }
    }

    let mut warnings = Vec::new();
    let templates = &pack.used.templates;
    for ((id, language), file) in &files.templates {
        if !templates.contains(id) {
            return Err(Refusal::new(file, "no work area names this template"));
        }
        if !files.texts.contains_key(language) {
            return Err(Refusal::new(
                file,
                format!("there is no languages/{language}/texts.toml"),
            ));
        }
    }
    // The default language first, so that its gaps refuse the pack before anything is a warning.
    let others = files.texts.keys().filter(|code| **code != default_language);
    for language in std::iter::once(&default_language).chain(others.clone()) {
        let file = format!("languages/{language}/texts.toml");
        let texts = &files.texts[language];
        let mut gaps = Vec::new();
        for (key, named_in) in &pack.keys {
            if !texts.contains_key(key) {
                gaps.push(format!("{file}: {key}: missing, {named_in} names it"));
            }
        }
        for id in templates {
            if !files
                .templates
                .contains_key(&(id.clone(), language.clone()))
            {
                gaps.push(format!(
                    "templates/{id}.{language}.txt: missing template body"
                ));
            }
        }
        if *language != default_language {
            warnings.append(&mut gaps);
        } else if let Some(gap) = gaps.into_iter().next() {
            return Err(Refusal(gap));
        }
        if let Some(key) = texts.keys().find(|key| !pack.keys.contains_key(*key)) {
            return Err(Refusal::new(
                format!("{file}: {key}"),
                "the key is not used",
            ));
        }
    }

    let ids = |ids: &BTreeMap<String, String>| ids.keys().cloned().collect::<Vec<_>>();
    let set = |set: &BTreeSet<String>| set.iter().cloned().collect::<Vec<_>>();
    let mut adds = vec![
        ("work areas", areas),
        ("questions", ids(&questions)),
        ("rules", ids(&rules)),
        ("decisions", ids(&decisions)),
        ("confirmations", ids(&confirmations)),
        ("templates", set(&pack.used.templates)),
        ("record types", set(&pack.used.record_types)),
        ("capabilities", set(&pack.used.capabilities)),
    ];
    // A pack may have none.
    if !phases.is_empty() {
        adds.insert(0, ("phases", phases));
    }
    let description = files
        .texts
        .iter()
        .filter_map(|(code, texts)| Some((code.clone(), texts.get(&description)?.clone())))
        .collect();
    let summary = Summary {
        name,
        version,
        author,
        languages: others.cloned().collect(),
        default_language,
        description,
        adds,
        outline: pack.outline,
    };
    Ok(Checked { summary, warnings })
}

fn is_version(version: &str) -> bool {
    version.split('.').count() == 3
        && version
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// An id of something in the pack, a key of a text or a language code.
fn is_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

/// The catalog as it is published.
struct Catalog(Json);

impl Catalog {
    fn published() -> Result<Self, Refusal> {
        serde_json::to_value(catalog::catalog())
            .map(Self)
            .map_err(|error| Refusal::new("the catalog", error))
    }

    fn list<'a>(item: &'a Json, key: &str) -> &'a [Json] {
        item[key].as_array().map_or(&[], Vec::as_slice)
    }

    fn named<'a>(items: &'a [Json], name: &str) -> Option<&'a Json> {
        items.iter().find(|item| item["name"] == name)
    }

    fn record_type(&self, name: &str) -> Option<&Json> {
        Self::named(Self::list(&self.0, "record_types"), name)
    }

    fn rule(&self, name: &str) -> Option<&Json> {
        Self::named(Self::list(&self.0, "rules"), name)
    }

    fn has_work_area_kind(&self, name: &str) -> bool {
        Self::named(Self::list(&self.0, "work_area_kinds"), name).is_some()
    }

    fn has_capability(&self, name: &str) -> bool {
        Self::list(&self.0, "capabilities")
            .iter()
            .any(|capability| capability == name)
    }

    fn variables(&self) -> Vec<&str> {
        Self::list(&self.0, "variables")
            .iter()
            .filter_map(|variable| variable["name"].as_str())
            .collect()
    }
}

/// The files of a pack, read and found to hold plain text only.
struct Files {
    tables: BTreeMap<String, Table>,
    /// The texts of each language, by their key.
    texts: BTreeMap<String, BTreeMap<String, String>>,
    /// The file of each template body, by template and language.
    templates: BTreeMap<(String, String), String>,
}

impl Files {
    fn read(files: BTreeMap<String, Vec<u8>>, catalog: &Catalog) -> Result<Self, Refusal> {
        if let Some(missing) = REQUIRED.iter().find(|file| !files.contains_key(**file)) {
            return Err(Refusal::new(missing, "is missing"));
        }
        let variables = catalog.variables();
        let mut read = Self {
            tables: BTreeMap::new(),
            texts: BTreeMap::new(),
            templates: BTreeMap::new(),
        };
        for (file, content) in files {
            let parts: Vec<&str> = file.split('/').collect();
            let (language, template) = match parts.as_slice() {
                [name] if REQUIRED.contains(name) => (None, None),
                ["questions", name] if name.ends_with(".toml") => (None, None),
                ["languages", code, "texts.toml"] if is_language(code) => (Some(*code), None),
                ["templates", name] => match name
                    .strip_suffix(".txt")
                    .and_then(|name| name.rsplit_once('.'))
                {
                    Some((id, code)) if !id.is_empty() && is_language(code) => {
                        (None, Some((id.to_string(), code.to_string())))
                    }
                    _ => return Err(not_part_of_a_pack(&file)),
                },
                _ => return Err(not_part_of_a_pack(&file)),
            };
            let content =
                String::from_utf8(content).map_err(|_| Refusal::new(&file, "is not UTF-8 text"))?;
            if let Some(template) = template {
                if content.trim().is_empty() {
                    return Err(Refusal::new(&file, "is empty"));
                }
                if let Some(problem) = text::problem(&content, &variables) {
                    return Err(Refusal::new(&file, problem));
                }
                read.templates.insert(template, file);
                continue;
            }
            let table = parse(&file, &content)?;
            if let Some(code) = language {
                let mut texts = BTreeMap::new();
                flatten(&file, "", table, &mut texts)?;
                for (key, value) in &texts {
                    let problem = if !is_key(key) {
                        Some("is not a key: use lower case letters, digits, . _ -".into())
                    } else if value.trim().is_empty() {
                        Some("is empty".into())
                    } else {
                        text::problem(value, &variables)
                    };
                    if let Some(problem) = problem {
                        return Err(Refusal::new(format!("{file}: {key}"), problem));
                    }
                }
                read.texts.insert(code.to_string(), texts);
            } else {
                plain_table(&file, "", &table, &variables)?;
                read.tables.insert(file, table);
            }
        }
        Ok(read)
    }

    /// The text of `key` in each language that has it.
    fn words(&self, key: &str) -> Words {
        self.texts
            .iter()
            .filter_map(|(code, texts)| Some((code.clone(), texts.get(key)?.clone())))
            .collect()
    }

    /// The fields of a file that `read` found.
    fn fields(&self, file: &str) -> Result<Fields, Refusal> {
        let table = self
            .tables
            .get(file)
            .ok_or_else(|| Refusal::new(file, "is missing"))?;
        Ok(Fields {
            file: file.to_string(),
            at: String::new(),
            table: table.clone(),
        })
    }
}

fn not_part_of_a_pack(file: &str) -> Refusal {
    Refusal::new(file, "is not a file of a pack")
}

fn is_language(code: &str) -> bool {
    (2..=3).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_lowercase())
}

fn parse(file: &str, content: &str) -> Result<Table, Refusal> {
    // Before parsing: the parser itself would overflow the stack.
    if let Some(line) = nesting::too_deep(content) {
        return Err(Refusal::new(
            file,
            format!("line {line}: brackets and dotted keys are nested too deeply"),
        ));
    }
    toml::from_str(content).map_err(|error: toml::de::Error| {
        let at = error.span().map_or(0, |span| span.start);
        let before = content.get(..at).unwrap_or_default();
        let line = before.matches('\n').count() + 1;
        let message = error.message();
        // The error does not say which key is there twice; its line does.
        if message.contains("duplicate key") {
            let written = content.lines().nth(line - 1).unwrap_or_default();
            let key = written.split('=').next().unwrap_or_default();
            let key = key.trim().trim_matches(['"', '\'', '[', ']']);
            return Refusal::new(format!("{file}: {key}"), format!("line {line}: {message}"));
        }
        Refusal::new(file, format!("line {line}: {message}"))
    })
}

/// The texts of a language file: `a.b = "…"` and `"a.b" = "…"` are the same key.
fn flatten(
    file: &str,
    prefix: &str,
    table: Table,
    texts: &mut BTreeMap<String, String>,
) -> Result<(), Refusal> {
    for (name, value) in table {
        let key = format!("{prefix}{name}");
        match value {
            Value::String(value) => {
                if texts.insert(key.clone(), value).is_some() {
                    return Err(Refusal::new(format!("{file}: {key}"), "duplicate key"));
                }
            }
            Value::Table(table) => flatten(file, &format!("{key}."), table, texts)?,
            _ => return Err(Refusal::new(format!("{file}: {key}"), "must be a text")),
        }
    }
    Ok(())
}

/// Every name and text of a file is plain.
fn plain_table(file: &str, prefix: &str, table: &Table, variables: &[&str]) -> Result<(), Refusal> {
    for (name, value) in table {
        let key = format!("{prefix}{name}");
        if let Some(problem) = text::problem(name, variables) {
            return Err(Refusal::new(format!("{file}: {key}"), problem));
        }
        plain_value(file, &key, value, variables)?;
    }
    Ok(())
}

fn plain_value(file: &str, key: &str, value: &Value, variables: &[&str]) -> Result<(), Refusal> {
    match value {
        Value::String(value) => {
            if let Some(problem) = text::problem(value, variables) {
                return Err(Refusal::new(format!("{file}: {key}"), problem));
            }
        }
        Value::Array(values) => {
            for value in values {
                plain_value(file, key, value, variables)?;
            }
        }
        Value::Table(table) => plain_table(file, &format!("{key}."), table, variables)?,
        _ => {}
    }
    Ok(())
}

/// A table of a file, of which each field is taken once. What is left over is unknown.
struct Fields {
    file: String,
    /// Where in the file the table is, such as `work_area.suppliers.`.
    at: String,
    table: Table,
}

impl Fields {
    fn refuse(&self, key: &str, problem: impl std::fmt::Display) -> Refusal {
        Refusal::new(format!("{}: {}{key}", self.file, self.at), problem)
    }

    fn take(&mut self, key: &str) -> Option<Value> {
        self.table.remove(key)
    }

    fn optional_line(&mut self, key: &str) -> Result<Option<String>, Refusal> {
        match self.take(key) {
            None => Ok(None),
            Some(Value::String(line)) if !line.trim().is_empty() && !line.contains('\n') => {
                Ok(Some(line))
            }
            Some(_) => Err(self.refuse(key, "must be a line of text")),
        }
    }

    fn line(&mut self, key: &str) -> Result<String, Refusal> {
        self.optional_line(key)?
            .ok_or_else(|| self.refuse(key, "is missing"))
    }

    /// A list of names, each once. Empty when the field is not there.
    fn names(&mut self, key: &str) -> Result<Vec<String>, Refusal> {
        let values = match self.take(key) {
            None => return Ok(Vec::new()),
            Some(Value::Array(values)) => values,
            Some(_) => return Err(self.refuse(key, "must be a list")),
        };
        let mut seen = BTreeSet::new();
        let mut names = Vec::new();
        for value in values {
            let Value::String(name) = value else {
                return Err(self.refuse(key, "must be a list of texts"));
            };
            if !seen.insert(name.clone()) {
                return Err(self.refuse(key, format!("\"{name}\" is there twice")));
            }
            names.push(name);
        }
        Ok(names)
    }

    /// The `[[key]]` tables, each with an id that no other one of this kind has. `ids` collects
    /// them with their file.
    fn entries(
        &mut self,
        key: &str,
        ids: &mut BTreeMap<String, String>,
    ) -> Result<Vec<(String, Fields)>, Refusal> {
        let values = match self.take(key) {
            None => return Ok(Vec::new()),
            Some(Value::Array(values)) => values,
            Some(_) => return Err(self.refuse(key, format!("must be [[{key}]] tables"))),
        };
        let mut entries = Vec::new();
        for (index, value) in values.into_iter().enumerate() {
            let Value::Table(table) = value else {
                return Err(self.refuse(key, format!("must be [[{key}]] tables")));
            };
            let mut entry = Fields {
                file: self.file.clone(),
                at: format!("{}{key}.{}.", self.at, index + 1),
                table,
            };
            let id = entry.line("id")?;
            if !is_key(&id) {
                return Err(entry.refuse("id", "use lower case letters, digits, . _ -"));
            }
            if let Some(file) = ids.insert(id.clone(), self.file.clone()) {
                return Err(entry.refuse(
                    "id",
                    format!("\"{id}\" is already the id of a {key} in {file}"),
                ));
            }
            entry.at = format!("{}{key}.{id}.", self.at);
            entries.push((id, entry));
        }
        Ok(entries)
    }

    fn finish(self) -> Result<(), Refusal> {
        match self.table.keys().next() {
            Some(key) => Err(self.refuse(key, "unknown field")),
            None => Ok(()),
        }
    }
}

/// What the pack names, to find what it does not use.
#[derive(Default)]
struct Used {
    questions: BTreeSet<String>,
    decisions: BTreeSet<String>,
    confirmations: BTreeSet<String>,
    rules: BTreeSet<String>,
    templates: BTreeSet<String>,
    record_types: BTreeSet<String>,
    capabilities: BTreeSet<String>,
}

/// The ids that a rule can name, besides those of rules.
struct Known<'a> {
    questions: &'a BTreeMap<String, String>,
    decisions: &'a BTreeMap<String, String>,
    confirmations: &'a BTreeMap<String, String>,
}

struct Pack {
    catalog: Catalog,
    /// The keys of texts that the pack names, each with a file that names it.
    keys: BTreeMap<String, String>,
    used: Used,
    outline: Outline,
    /// Every question, by its id.
    asked: BTreeMap<String, Question>,
}

impl Pack {
    fn name_text(&mut self, fields: &Fields, field: &str, key: String) -> Result<(), Refusal> {
        if !is_key(&key) {
            return Err(fields.refuse(field, format!("\"{key}\" is not the key of a text")));
        }
        self.keys.entry(key).or_insert_with(|| fields.file.clone());
        Ok(())
    }

    fn text_key(&mut self, fields: &mut Fields, field: &str) -> Result<String, Refusal> {
        let key = fields.line(field)?;
        self.name_text(fields, field, key.clone())?;
        Ok(key)
    }

    /// The key of the field, or an empty one when the field is not there.
    fn optional_text_key(&mut self, fields: &mut Fields, field: &str) -> Result<String, Refusal> {
        let key = fields.optional_line(field)?;
        if let Some(key) = &key {
            self.name_text(fields, field, key.clone())?;
        }
        Ok(key.unwrap_or_default())
    }

    fn capability(&mut self, fields: &mut Fields) -> Result<(), Refusal> {
        let name = fields.line("capability")?;
        if !self.catalog.has_capability(&name) {
            return Err(fields.refuse(
                "capability",
                format!("\"{name}\" is not a capability of the catalog"),
            ));
        }
        self.used.capabilities.insert(name);
        Ok(())
    }

    fn record_type(&mut self, fields: &Fields, field: &str, name: &str) -> Result<Json, Refusal> {
        let found = self.catalog.record_type(name).cloned().ok_or_else(|| {
            fields.refuse(
                field,
                format!("\"{name}\" is not a record type of the catalog"),
            )
        })?;
        self.used.record_types.insert(name.to_string());
        Ok(found)
    }

    fn questions(&mut self, files: &Files) -> Result<BTreeMap<String, String>, Refusal> {
        let mut ids = BTreeMap::new();
        for file in files.tables.keys().filter(|f| f.starts_with("questions/")) {
            let mut fields = files.fields(file)?;
            for (id, mut question) in fields.entries("question", &mut ids)? {
                let text = self.text_key(&mut question, "text")?;
                let help = self.optional_text_key(&mut question, "help")?;
                let label = self.optional_text_key(&mut question, "label")?;
                let answer = question.line("answer")?;
                if !ANSWERS.contains(&answer.as_str()) {
                    return Err(question.refuse("answer", "must be yes_no, text or choice"));
                }
                let options = question.names("options")?;
                if (answer == "choice") == options.is_empty() {
                    return Err(question.refuse("options", "belongs to an answer of choice"));
                }
                let mut choices = Vec::new();
                for option in options {
                    self.name_text(&question, "options", option.clone())?;
                    choices.push(Choice {
                        text: files.words(&option),
                        id: option,
                    });
                }
                question.finish()?;
                let asked = Question {
                    id: id.clone(),
                    answer,
                    text: files.words(&text),
                    help: files.words(&help),
                    label: files.words(&label),
                    options: choices,
                };
                self.asked.insert(id, asked);
            }
            fields.finish()?;
        }
        Ok(ids)
    }

    /// Decisions and confirmations: something with a text that a capability gives.
    fn agreements(
        &mut self,
        file: &mut Fields,
        kind: &str,
        text: &str,
    ) -> Result<BTreeMap<String, String>, Refusal> {
        let mut ids = BTreeMap::new();
        for (_, mut entry) in file.entries(kind, &mut ids)? {
            self.text_key(&mut entry, text)?;
            self.capability(&mut entry)?;
            entry.finish()?;
        }
        Ok(ids)
    }

    /// The rules, with the settings that the catalog gives to each. A rule that names other
    /// rules may only name rules that name none.
    fn rules(
        &mut self,
        file: &mut Fields,
        known: &Known,
    ) -> Result<BTreeMap<String, String>, Refusal> {
        let mut ids = BTreeMap::new();
        let entries = file.entries("rule", &mut ids)?;
        let mut names = BTreeMap::new();
        for (id, mut rule) in entries {
            let name = rule.line("rule")?;
            let published = self.catalog.rule(&name).cloned().ok_or_else(|| {
                rule.refuse("rule", format!("\"{name}\" is not a rule of the catalog"))
            })?;
            let mut record_type = None;
            let mut named = Vec::new();
            for setting in Catalog::list(&published, "settings") {
                let key = setting["name"].as_str().unwrap_or_default();
                match setting["type"].as_str().unwrap_or_default() {
                    "record_type" => {
                        let value = rule.line(key)?;
                        let found = self.record_type(&rule, key, &value)?;
                        record_type = Some((value, found));
                    }
                    "field" => {
                        let value = rule.line(key)?;
                        let field = field(&rule, key, &value, record_type.as_ref())?;
                        // The one rule with a single field asks how old its date is.
                        if field != "date" {
                            return Err(rule.refuse(key, format!("\"{value}\" is not a date")));
                        }
                    }
                    "field_list" => {
                        let values = some(&mut rule, key)?;
                        for value in values {
                            field(&rule, key, &value, record_type.as_ref())?;
                        }
                    }
                    "number" => match rule.take(key) {
                        Some(Value::Integer(number)) if number > 0 => {}
                        _ => return Err(rule.refuse(key, "must be a whole number of 1 or more")),
                    },
                    "key" => {
                        let value = rule.line(key)?;
                        let (ids, used) = match key {
                            "decision" => (known.decisions, &mut self.used.decisions),
                            _ => (known.confirmations, &mut self.used.confirmations),
                        };
                        if !ids.contains_key(&value) {
                            return Err(rule.refuse(key, format!("there is no {key} \"{value}\"")));
                        }
                        used.insert(value);
                    }
                    "key_list" => {
                        for value in some(&mut rule, key)? {
                            if !known.questions.contains_key(&value) {
                                return Err(
                                    rule.refuse(key, format!("there is no question \"{value}\""))
                                );
                            }
                        }
                    }
                    "rule_list" => {
                        for value in some(&mut rule, key)? {
                            if !ids.contains_key(&value) {
                                return Err(
                                    rule.refuse(key, format!("there is no rule \"{value}\""))
                                );
                            }
                            self.used.rules.insert(value.clone());
                            named.push(value);
                        }
                    }
                    kind => {
                        return Err(rule.refuse(key, format!("a {kind} cannot be given yet")));
                    }
                }
            }
            rule.finish()?;
            names.insert(id, named);
        }
        levels(&names)?;
        Ok(ids)
    }

    /// The phases and the work areas of structure.toml, each in the order of the file.
    fn areas(
        &mut self,
        files: &Files,
        questions: &BTreeMap<String, String>,
        rules: &BTreeMap<String, String>,
    ) -> Result<(Vec<String>, Vec<String>), Refusal> {
        let mut file = files.fields("structure.toml")?;
        let mut phases = Vec::new();
        for (id, mut phase) in file.entries("phase", &mut BTreeMap::new())? {
            let title = self.text_key(&mut phase, "title")?;
            phase.finish()?;
            self.outline.plan.phases.push(Phase {
                id: id.clone(),
                title: files.words(&title),
            });
            phases.push(id);
        }
        let mut empty: BTreeSet<&String> = phases.iter().collect();
        let entries = file.entries("work_area", &mut BTreeMap::new())?;
        if entries.is_empty() {
            return Err(file.refuse("work_area", "a pack has at least one work area"));
        }
        let mut added = Vec::new();
        for (id, mut area) in entries {
            let title = self.text_key(&mut area, "title")?;
            self.optional_text_key(&mut area, "text")?;
            let kind = area.line("kind")?;
            if !self.catalog.has_work_area_kind(&kind) {
                return Err(area.refuse(
                    "kind",
                    format!("\"{kind}\" is not a work area kind of the catalog"),
                ));
            }
            self.capability(&mut area)?;
            let phase = area.optional_line("phase")?;
            if let Some(phase) = &phase {
                if !phases.contains(phase) {
                    return Err(area.refuse("phase", format!("there is no phase \"{phase}\"")));
                }
                empty.remove(phase);
            }
            self.outline.plan.work_packages.push(WorkPackage {
                id: id.clone(),
                phase,
                title: files.words(&title),
            });
            let done_when = area.line("done_when")?;
            if !rules.contains_key(&done_when) {
                return Err(area.refuse("done_when", format!("there is no rule \"{done_when}\"")));
            }
            self.used.rules.insert(done_when);
            let record_type = match area.optional_line("record_type")? {
                Some(name) => {
                    let found = self.record_type(&area, "record_type", &name)?;
                    Some((name, found))
                }
                None => None,
            };
            for value in area.names("fields")? {
                field(&area, "fields", &value, record_type.as_ref())?;
            }
            for value in area.names("relations")? {
                let Some((name, found)) = &record_type else {
                    return Err(area.refuse("relations", "needs a record_type"));
                };
                if Catalog::named(Catalog::list(found, "relations"), &value).is_none() {
                    return Err(area.refuse(
                        "relations",
                        format!("\"{value}\" is not a relation of {name} in the catalog"),
                    ));
                }
            }
            for value in area.names("questions")? {
                if !questions.contains_key(&value) {
                    return Err(
                        area.refuse("questions", format!("there is no question \"{value}\""))
                    );
                }
                self.used.questions.insert(value);
            }
            for value in area.names("templates")? {
                if !is_key(&value) {
                    return Err(area.refuse("templates", "use lower case letters, digits, . _ -"));
                }
                self.used.templates.insert(value);
            }
            area.finish()?;
            added.push(format!("{id} ({kind})"));
        }
        file.finish()?;
        if let Some(id) = empty.into_iter().next() {
            return Err(Refusal::new(
                format!("structure.toml: phase.{id}"),
                "the phase is not used",
            ));
        }
        Ok((phases, added))
    }

    fn intake(
        &mut self,
        files: &Files,
        questions: &BTreeMap<String, String>,
    ) -> Result<(), Refusal> {
        let mut intake = files.fields("intake.toml")?;
        for value in intake.names("questions")? {
            if !questions.contains_key(&value) {
                return Err(intake.refuse("questions", format!("there is no question \"{value}\"")));
            }
            self.outline
                .questions
                .extend(self.asked.get(&value).cloned());
            self.used.questions.insert(value);
        }
        for value in intake.names("prefill")? {
            let found = self.record_type(&intake, "prefill", &value)?;
            if found["prefill"] != true {
                return Err(intake.refuse(
                    "prefill",
                    format!("the catalog has no prefill for \"{value}\""),
                ));
            }
        }
        intake.finish()
    }
}

/// A list of names that is not empty.
fn some(fields: &mut Fields, key: &str) -> Result<Vec<String>, Refusal> {
    let names = fields.names(key)?;
    if names.is_empty() {
        return Err(fields.refuse(key, "names nothing"));
    }
    Ok(names)
}

/// The type of a field of the record type, by the catalog.
fn field(
    fields: &Fields,
    key: &str,
    name: &str,
    record_type: Option<&(String, Json)>,
) -> Result<String, Refusal> {
    let Some((record_type, published)) = record_type else {
        return Err(fields.refuse(key, "needs a record_type"));
    };
    Catalog::named(Catalog::list(published, "fields"), name)
        .and_then(|field| field["type"].as_str())
        .map(String::from)
        .ok_or_else(|| {
            fields.refuse(
                key,
                format!("\"{name}\" is not a field of {record_type} in the catalog"),
            )
        })
}

/// Rules are at most two levels deep: one that names rules, and those, which name none.
/// `names` holds what each rule names.
fn levels(names: &BTreeMap<String, Vec<String>>) -> Result<(), Refusal> {
    let of = |id: &str| names.get(id).map_or(&[][..], Vec::as_slice);
    let deeper = names
        .iter()
        .flat_map(|(id, named)| named.iter().map(move |child| (id, child)))
        .find(|(_, child)| !of(child).is_empty());
    let Some((id, child)) = deeper else {
        return Ok(());
    };
    // Without recursion: a file can hold a very long chain of rules.
    let mut seen = BTreeSet::new();
    let mut next = vec![child];
    while let Some(rule) = next.pop() {
        if rule == id {
            return Err(Refusal::new(
                format!("decisions.toml: rule.{id}"),
                format!("the rules loop: it leads back to itself through \"{child}\""),
            ));
        }
        if seen.insert(rule) {
            next.extend(of(rule));
        }
    }
    Err(Refusal::new(
        format!("decisions.toml: rule.{id}"),
        format!("more than two levels of rules: \"{child}\" names rules itself"),
    ))
}
