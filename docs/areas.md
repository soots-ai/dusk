# Areas

An area is a part of Dusk, such as sign in or invitations. What it adds is in files of its own,
and the shared code only lists the areas, so that work on one area leaves the files of the others
alone.

## The lists of areas

| List | What an area adds there |
| --- | --- |
| `crates/dusk/src/areas.rs` | server routes and commands |
| `crates/client/src/areas.rs` | client pages, screens, navigation link and texts |

Each holds one `areas! { … }` block with one line for each area. A new area adds its name, in
`snake_case`, as one line to each list in which it has something, such as `sample,`. That line
also makes the module, so no `mod` line is written anywhere. `--help` lists the commands, and the
navigation its links, in the order of the list.

## Server

The file is `crates/dusk/src/areas/<name>.rs`. An area `sample` with one route and the command
`dusk sample`:

```rust
//! The sample area.

use std::io::Write;

use axum::{routing::get, Router};
use clap::Subcommand;

use super::{Area, Commands, Deployment, Run, Server};

pub const AREA: Area = Area {
    routes,
    commands: Some(Commands::of::<Command>()),
};

fn routes(_server: &Server) -> Router {
    Router::new().route("/api/sample", get(|| async { "sample-route-ok" }))
}

#[derive(Subcommand)]
enum Command {
    /// Print a sample line.
    Sample,
}

impl Run for Command {
    async fn run(self, _deployment: Deployment) -> i32 {
        // The exit code still tells when nothing reads the line.
        let _ = writeln!(std::io::stdout(), "sample-command-ok");
        0
    }
}
```

An area without routes or without commands leaves that field out and ends with `..Area::EMPTY`.
A route gets the database, the address of the identity provider and who is signed in from
`Server`, and a command from `Deployment`. An endpoint for a sensitive action asks for a
[recent sign in](sign-in.md#recent-sign-in).

## Client

The file is `crates/client/src/areas/<name>.rs`. The area `sample` with a page at `/sample`:

```rust
//! The sample area.

use leptos::prelude::*;
use leptos_router::path;

use super::{route, Area};
use crate::{i18n::t, Page};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/sample/en.json"),
        include_str!("../../locales/sample/nl.json"),
    ],
    pages: || vec![route(path!("/sample"), page)],
    ..Area::EMPTY
};

fn page() -> impl IntoView {
    view! { <Page title=t("sample.title")/> }
}
```

Its texts are in `crates/client/locales/<name>/en.json` and `nl.json`, here
`{ "sample.title": "Sample area" }` and `{ "sample.title": "Voorbeeldgebied" }`. A key belongs to
one area: see [languages](languages.md).

`route` shows what `page` returns: a `crate::Page` with the heading, and what comes below it. A
page that asks the server for something shows
[its three states](components.md#the-three-states-of-a-page). `link` puts a `Link` into the navigation, and `screen` shows a screen without the
navigation to a person who need not be signed in, as `areas/sign_in.rs` does.

## The help of a page

Every page of an area has a help button at the lower right, which opens a
[page help](components.md#page-help) with what is on the page. An area gives the text with `help`,
one `Help` for each page that has one. A page without one has no button.

The area `sample` with a help for its page at `/sample`, again in
`crates/client/src/areas/sample.rs`:

```rust
//! The sample area.

use leptos::prelude::*;
use leptos_router::path;

use super::{route, Area, Help, HelpPart};
use crate::{i18n::t, Page};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/sample/en.json"),
        include_str!("../../locales/sample/nl.json"),
    ],
    help: &[Help {
        page: "/sample",
        title: "sample.help.title",
        intro: "sample.help.intro",
        parts: &[HelpPart::new("sample.help.part.title", "sample.help.part.text")],
    }],
    pages: || vec![route(path!("/sample"), page)],
    ..Area::EMPTY
};

fn page() -> impl IntoView {
    view! { <Page title=t("sample.title")/> }
}
```

Every text is a key, in both language files of the area:

```json
{
  "sample.title": "Sample area",
  "sample.help.title": "Sample help",
  "sample.help.intro": "What a sample is.",
  "sample.help.part.title": "Samples",
  "sample.help.part.text": "What each sample is for."
}
```

```json
{
  "sample.title": "Voorbeeldgebied",
  "sample.help.title": "Uitleg voorbeeld",
  "sample.help.intro": "Wat een voorbeeld is.",
  "sample.help.part.title": "Voorbeelden",
  "sample.help.part.text": "Waar elk voorbeeld voor is."
}
```

- `page` also stands for the addresses below it, such as `/sample/1` or a tab. Nothing is below
  `/`.
- `parts` can be empty: `parts: &[]`.
- The help names only what the person may see. `.needs(capability)` leaves a part out for a
  person without the capability. `.fuller(capability, key)` gives a person who has it the text of
  `key` instead: a whole text of its own, not an addition. The capabilities are those of
  `crates/client/src/capability.rs`.
- A dialog or a side panel that opens closes the help, without anything to do for it.

A page can open the
[dialog](components.md#dialog) and the [side panel](components.md#side-panel) of
`crate::components`.

## A section on an open record

A record opens in a side window over its list and on a page of its own, both with its summary
first. An area adds a section below the summary, to both, with `record_section`. It is given the
record that is open: `register` is the address under which the register's records have their
pages, such as `/registers/inventory`, `id` is the record's id and `name` its name. It returns
`None` for a record it has nothing for, so that no empty section shows.

The area `sample` with a section on inventory records. Its file is
`crates/client/src/areas/sample.rs`:

```rust
//! The sample area.

use leptos::prelude::*;

use super::{records, Area, OpenRecord};
use crate::i18n::t;

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/sample/en.json"),
        include_str!("../../locales/sample/nl.json"),
    ],
    record_section: section,
    ..Area::EMPTY
};

fn section(record: &OpenRecord) -> Option<AnyView> {
    (record.register == "/registers/inventory").then(|| {
        let body = view! { <p>{record.id.clone()}</p> };
        records::section(t("sample.section"), body)
    })
}
```

Its texts are `{ "sample.section": "Sample section" }` in `crates/client/locales/sample/en.json`
and `{ "sample.section": "Voorbeeldsectie" }` in `nl.json`, and `sample,` is one more line in the
list of `crates/client/src/areas.rs`. Nothing else changes.

A section about relations that the server has to give asks for them itself: the view that
`record_section` returns then holds the calls to `records::section`. While the answer is not there
it shows its heading with the loading state. With no relation it keeps the heading and says in words
that there is none. When the relations could not be had it shows the heading with a banner that
says so and has **Try again**.

## More files and checks

A larger area keeps further modules in a folder beside its file, `areas/<name>/`.

`cargo fmt` does not find a module that a list makes. Format and check the area files by name:

```sh
rustfmt --edition 2021 --check crates/*/src/areas/*.rs
```

The build and the tests are the same as for the rest: see [the build](build.md).
