# The catalog

A procedure pack is a zip of plain text files that says what a procedure asks and checks. It is
data, never code, and may name only the keys that the server publishes in its catalog. The catalog
holds keys only, no texts. It is generated from the server's code.

## Print it

With a server [built](build.md) from this repository:

```sh
target/release/dusk catalog > catalog.json
```

With the [running container](image.md):

```sh
docker exec dusk dusk catalog > catalog.json
```

The command needs no settings, database or running server. It prints one JSON object and exits 0
only when the whole object is written. The same build always prints the same bytes.

## What each part means

The object has six keys.

| Key | What it holds |
| --- | --- |
| `version` | The version of the catalog, such as `1.0.0` |
| `record_types` | The types of record that a pack may ask for |
| `rules` | The ways a pack may check that something is done |
| `work_area_kinds` | The kinds of work area that a procedure may be made of |
| `variables` | The values that a text template of a pack may use |
| `capabilities` | What a person may do, such as `view`. A pack names a capability, never a role |

### Record types

| Key | What it says |
| --- | --- |
| `name` | The key of the record type |
| `prefill` | `true` when a procedure can be prefilled with the records of this type that are already in the register |
| `table` | `false` marks a type that has no table in the database yet. Its fields are those known so far |
| `fields` | The fields of a record, each with a `name` and a `type` |
| `relations` | The relations that a pack may follow, each with a `name` and the `record_type` it leads to |

### Rules

A rule has a `name` and a list of `settings`, each with a `name` and a `type`. A pack gives a value
for each setting.

| Rule | Met when | Settings |
| --- | --- | --- |
| `manual` | a person ticks it | none |
| `record_count` | there are at least `minimum` records of `record_type` | `record_type`, `minimum` |
| `records_complete` | every record of `record_type` has all of `fields` filled in | `record_type`, `fields` |
| `records_confirmed` | every record of `record_type` was confirmed in the last `within_months` months | `record_type`, `within_months` |
| `field_date_within` | the date in `field` of every record of `record_type` is at most `months` months old | `record_type`, `field`, `months` |
| `questions_answered` | each of `questions` has an answer | `questions` |
| `confirmation_given` | `confirmation` is given | `confirmation` |
| `decision_agreed` | management agreed `decision` | `decision` |
| `all_of` | every one of `rules` is met | `rules` |
| `any_of` | at least one of `rules` is met | `rules` |

### Work area kinds and variables

A work area kind has a `name`. A variable has a `name` and a `type`.

### Types

The `type` of a field, setting or variable is one of these.

| Type | Value |
| --- | --- |
| `text`, `long_text` | A line of text, or text of several lines |
| `number` | A whole number |
| `date` | A date |
| `boolean` | Yes or no |
| `choice` | One of a fixed set of answers |
| `person` | A person |
| `record_type` | The `name` of a record type |
| `field` | The `name` of a field of the rule's record type |
| `field_list` | A list of such names |
| `key`, `key_list` | One key, or a list of keys, that the pack gives to its own questions, confirmations or decisions |
| `rule_list` | A list of rules, each with its settings |

## Versions

Within one major release of the catalog, the first number of `version`, the catalog only grows:
what is published stays, with the same meaning. The second number grows when keys are added. Taking
a key out, or changing its type or meaning, takes a new first number.

`crates/dusk/src/catalog/published.json` records the published keys, one line each. The test below
compares it with the catalog and names every key that is in one and not in the other.

```sh
cargo test --package dusk --bin dusk catalog
```

## Add to it

1. Add it in the code:
   - a capability: in the table of roles, `TABLE` in `crates/dusk/src/authorization/roles.rs`,
     with its line in `EXPECTED` in `roles/tests.rs`;
   - a rule: in `RULES` in `crates/dusk/src/catalog.rs`;
   - a record type, work area kind or variable: in `RECORD_TYPES`, `WORK_AREA_KINDS` or `VARIABLES`
     in the same file.
2. Record it as published: add its line to `published.json`, such as `"capability export_report"`,
   `"rule manual"` or `"setting record_count.minimum number"`. The failing test names the lines.
3. Raise the second number of `VERSION` in `catalog.rs`, and describe the new key on this page.

A change that adds a table for a record type sets its `table` to `true`.
