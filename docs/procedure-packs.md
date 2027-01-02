# Procedure packs

A procedure pack is a zip of plain text files that says what a procedure asks and checks. It is
data, never code. It may name only the keys that the server publishes in its
[catalog](catalog.md). A pack is not trusted: the server checks all of it before it accepts it.

## Check a pack

With a server [built](build.md) from this repository:

```sh
cd crates/dusk/src/pack/tests/small
zip -r /tmp/pack.zip supplier-check
dusk vet /tmp/pack.zip
```

The command installs nothing and needs no settings, database or running server.

An acceptable pack gives exit code 0 and, on standard output, its name, version, author, languages
and what it adds, followed by a line that starts with `warning:` for each gap in a language other
than the default one. A refused pack gives another exit code and, on standard error, the file, the
key and the first problem found.

The pack in [`crates/dusk/src/pack/tests/small`](../crates/dusk/src/pack/tests/small) uses each part
below except phases, `label` and `max_active_procedures`, and is a good start for a new one.

## The bundled pack

The server ships one pack, **Preparedness baseline**, as a small skeleton: its 3 phases and 10 work
packages, without their content, and five intake questions. It allows one active procedure. Its
files are in
[`crates/dusk/src/pack/bundled/preparedness-baseline`](../crates/dusk/src/pack/bundled/preparedness-baseline)
and are built into the `dusk` program. Only a bundled pack can be installed.

To check the pack of the [running container](image.md):

```sh
docker exec dusk dusk vet --bundled
```

With a server built from this repository, that is `dusk vet --bundled`. It says what `vet` says of
a zip, and takes no zip.

## Install a bundled pack

An administrator installs it in **Settings**, **Procedure packs**, at `/settings/procedures`.
**Procedures** then shows it as available to start.

- It takes the capability `manage_packs`, and a [recent sign in](sign-in.md#recent-sign-in).
- The whole pack is checked before anything is stored.
- A pack is installed once.
- The installation is a [security event](security-events.md). When that cannot be written, nothing
  is installed.

The page uses these addresses:

| Address | Takes | Answers |
| --- | --- | --- |
| `GET /api/packs` | `view` | 200 with the installed packs |
| `GET /api/packs/bundled` | `manage_packs` | 200 with `installed` and `available` packs |
| `POST /api/packs/<pack>/install` | `manage_packs`, a recent sign in | 201 with the installed pack |

`<pack>` is the folder of the bundled pack, such as `preparedness-baseline`. An installation is
refused with:

| Answer | When |
| --- | --- |
| 403 `{"reason": "not_allowed", "who": […]}` | the person may not [do it](refusals.md) |
| 403 | another website asks |
| 403 `{"reason": "sign_in_not_recent"}` | the sign in is not recent |
| 404 | no such pack is bundled |
| 409 `{"reason": "already_installed"}` | the pack is installed |

## Layout

The zip holds one top folder, with any name, and below it only these files.

| File | What it holds | Needed |
| --- | --- | --- |
| `pack.toml` | What the pack is | yes |
| `intake.toml` | What is asked when a procedure starts | yes, may be empty |
| `structure.toml` | The work areas of the procedure | yes |
| `decisions.toml` | Decisions, confirmations and rules | yes |
| `questions/<name>.toml` | Questions | no |
| `templates/<id>.<code>.txt` | The body of a template in one language | no |
| `languages/<code>/texts.toml` | The texts of one language | for the default language |

`<code>` is the code of a language, of two or three letters, such as `en` or `nl`. A template body
needs a `texts.toml` of its language.

## Limits

| What | At most |
| --- | --- |
| Files in the zip | 500 (and 500 folder entries) |
| Packed size, the zip | 20 MB (20,000,000 bytes) |
| Unpacked size, all files | 60 MB |
| One file, unpacked | 2 MB |
| Unpacked size of all files over the size of the zip | 20 to 1 |
| One text or template body | 10,000 characters |
| Nesting in one TOML statement: open brackets and dots outside texts, together | 32 |

Refused too: nested archives, links, absolute paths, paths to a parent folder, two entries with
one name, encrypted entries, compression other than deflate, and a folder or file name with
anything but lower case letters `a` to `z`, digits, `.`, `_` and `-`.

## Texts

Every file is UTF-8. No name or text in it may have:

- control characters, except new lines and tabs;
- HTML or script tags: `<` directly followed by a letter, `/`, `!` or `?`;
- links or images: `](`, `][`, an address with `://`, or one that starts with `www.`, `//`,
  `mailto:`, `tel:`, `data:`, `file:` or `javascript:`;
- more than 10,000 characters.

A text or a template body may use the variables of the catalog, such as `{{organization_name}}`.
`{{` means nothing else.

## Keys and ids

An id names one thing in the pack, such as a question or a rule. A text key names one text. Both
use lower case letters, digits, `.`, `_` and `-`.

- An id is used by one thing of its kind only.
- Every question, decision, confirmation and rule is used, as said below.
- Every text key in a language file is named by the pack, and every name in a list is there once.
- A field that is not described on this page is refused.

## `pack.toml`

```toml
schema = 1
name = "Supplier check"
version = "1.0.0"
author = "Dusk"
description = "pack.description"
default_language = "en"
```

| Field | What it is |
| --- | --- |
| `schema` | The version of this format: `1` |
| `name` | The name of the pack, one line |
| `version` | Three numbers, such as `1.0.0` |
| `author` | Who wrote it, one line |
| `description` | The key of a text |
| `default_language` | The code of the language that must be complete |
| `signature` | May be left out or empty: a pack cannot be signed yet |
| `max_active_procedures` | Optional: how many [procedures](procedures.md) from the pack can be active at once, 1 or more. Without it there is no limit |

## `intake.toml`

```toml
questions = ["uses_suppliers"]
prefill = ["supplier"]
```

Both are optional. `questions` are ids of questions asked at the start. `prefill` names record
types of the catalog that have `prefill`.

## `questions/<name>.toml`

```toml
[[question]]
id = "second_step"
text = "question.second_step"
answer = "choice"
options = ["question.second_step.everywhere", "question.second_step.somewhere"]
```

| Field | What it is |
| --- | --- |
| `id` | The id of the question, once in all question files |
| `text` | The key of the question |
| `help` | Optional: the key of a text that explains it |
| `label` | Optional: the key of a short name, shown with the answer when it is reviewed |
| `answer` | `yes_no`, `text` or `choice` |
| `options` | For `choice` only, and then needed: the keys of the answers |

Each question is asked in `intake.toml` or in a work area.

## `structure.toml`

At least one work area. Phases are optional: they group work areas, in the order of the file.

```toml
[[phase]]
id = "insight"
title = "phase.insight.title"

[[work_area]]
id = "suppliers"
phase = "insight"
title = "area.suppliers.title"
kind = "supplier_sheet"
capability = "edit_records"
done_when = "suppliers_ready"
record_type = "supplier"
fields = ["name", "incident_contact"]
relations = ["contracts"]
templates = ["supplier_email"]
```

A `phase` has an `id` and a `title`, the key of its title, and at least one work area is in it.

| Field | What it is |
| --- | --- |
| `id` | The id of the work area |
| `phase` | Optional: the id of its phase |
| `title` | The key of its title |
| `text` | Optional: the key of a text that explains it |
| `kind` | A work area kind of the catalog |
| `capability` | The capability of the catalog that working on it takes. A role is not a capability |
| `done_when` | The id of the rule that says when it is done |
| `record_type` | Optional: a record type of the catalog |
| `fields` | Optional: fields of that record type |
| `relations` | Optional: relations of that record type |
| `questions` | Optional: ids of questions asked here |
| `templates` | Optional: ids of templates offered here |

## `decisions.toml`

```toml
[[decision]]
id = "accept_supplier_risk"
title = "decision.accept_supplier_risk"
capability = "agree_decision"

[[confirmation]]
id = "contacts_checked"
text = "confirmation.contacts_checked"
capability = "confirm_record"

[[rule]]
id = "suppliers_listed"
rule = "record_count"
record_type = "supplier"
minimum = 1

[[rule]]
id = "contacts_confirmed"
rule = "confirmation_given"
confirmation = "contacts_checked"

[[rule]]
id = "suppliers_ready"
rule = "all_of"
rules = ["suppliers_listed", "contacts_confirmed"]
```

A `decision` is what management agrees to, and has a `title`. A `confirmation` is what a person
states to be so, and has a `text`. Each names the capability it takes, and is used by a rule.

A `rule` has an `id`, the name of a rule of the catalog as `rule`, and each setting that the
[catalog](catalog.md#rules) gives to that rule:

| Setting | Value |
| --- | --- |
| `record_type` | A record type of the catalog |
| `field` | A field of that record type that holds a date |
| `fields` | Fields of that record type |
| `minimum`, `months`, `within_months` | A whole number of 1 or more |
| `confirmation` | The id of a confirmation |
| `decision` | The id of a decision |
| `questions` | Ids of questions |
| `rules` | Ids of rules |

Each rule is named by a work area's `done_when` or by the `rules` of another rule.

Rules are at most two levels deep: a rule with `rules`, such as `all_of`, may name only rules that
have no `rules` themselves. So rules cannot loop either.

## `templates/`

A work area names a template by its id. Its body in a language is the plain text file
`templates/<id>.<code>.txt`, such as `templates/supplier_email.en.txt`. Every body belongs to a
template that a work area names.

## `languages/<code>/texts.toml`

One text for each key that the pack names.

```toml
"pack.description" = "Lists the suppliers you depend on."
"area.suppliers.title" = "Suppliers"
```

The default language has every key and every template body. In another language a missing key or
body is a warning. A key that the pack does not name is refused in every language, and so is an
empty text.
