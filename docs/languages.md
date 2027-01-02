# Languages

Every visible text of the web client is in language files, in pairs with the same keys:

- `en.json`: English
- `nl.json`: Dutch

A pair in `crates/client/locales/` holds the shared texts. Each [area](areas.md) has a pair of its
own in a folder there, such as `crates/client/locales/sign_in/`. A key is in one folder only. A
text of `crates/client/index.html` is a shared one.

A text is a whole sentence, never glued together from parts, with a `{name}` placeholder where a
name or a number goes. A placeholder is the same in both languages. Text that people type is shown
as written and is never translated. A server message that the client shows is a key and values,
not a sentence.

In the client, `t("nav.tasks")` gives the text of a key, and
`t_with("page.title", &[("page", &page)])` fills its placeholders. A text of
`crates/client/index.html` is written there as `{{key}}`, which the server fills in.

## Which language a page is in

1. The signed in person's [own choice](#a-persons-own-language).
2. Else the administrator's choice in Settings, the
   [organization's default](#the-organizations-default-language).
3. Else the configured default: the variable `DUSK_DEFAULT_LANGUAGE`, `en` or `nl`, read when the
   server starts. The image [requires it](configuration.md). A server
   [started with arguments](image.md#the-server-without-a-container) may go without.
4. Else English.

Until the client has started, and when it cannot start, the page shows its loading message in the
default, else English. Before anybody is known, as on `/signin`, the page is in the default.

To run the server with Dutch as its default:

```sh
DUSK_DEFAULT_LANGUAGE=nl target/release/dusk --listen 127.0.0.1:8080 --identity-provider 127.0.0.1:8081
```

## A person's own language

In **Settings**, **Language**, at `/settings/language`, a person chooses English, Nederlands or the
organization's default. The choice is stored with the person, so it holds in every browser, and
the page changes at once.

The device keeps a copy in the `localStorage` key `dusk.language`, `en` or `nl`, so that the next
page starts in it. The server's answer counts over the copy, and the pages on which nobody is
known remove it.

The page asks `POST /api/account/language` with `{"language": "nl"}`, `"en"` or `null` for the
organization's default. It takes no id: it changes the language of the person who asks. The server
takes it only from a page of Dusk:

| Status | Meaning |
|---|---|
| 204 | saved |
| 400 | the body does not name `en`, `nl` or `null` |
| 401, 403, 503 | as for [the protected endpoint](sign-in.md#the-protected-endpoint) |
| 403 | another website asks |
| 403 `{"reason": "not_allowed", …}` | the person lacks `view`. The refusal is recorded |

## The organization's default language

In **Settings**, **Organization**, at `/settings/organization`, a person with `manage_security`
chooses
English or Nederlands. Who else may open the section reads which one it is. The choice is kept in
the database, so it holds after a restart, and each change is a
[security event](security-events.md#what-is-recorded).

A server that just started serves its pages in the configured default until the database has said
what was chosen, and for as long as the database does not answer after a start. It is
[ready](image.md#ready) only once the database has said.

The page asks `POST /api/default-language` with `{"language": "nl"}` or `"en"`. The server takes
it only from a page of Dusk:

| Status | Meaning |
|---|---|
| 204 | saved |
| 400 | the language is not `en` or `nl` |
| 401, 403, 503 | as for [the protected endpoint](sign-in.md#the-protected-endpoint) |
| 403 | another website asks |
| 403 `{"reason": "not_allowed", …}` | the person lacks `manage_security`. The refusal is recorded |

## A missing text

A key that one file of a pair lacks fails the tests, and so does a key that two folders use. It does not fail the build: a key that the Dutch file
lacks shows the English text, and an error line names the key, in the browser console or, for a
text of `index.html`, in the server's log.

## Checks

The two files of each pair hold the same keys, no key is in two folders, and each key has the same
placeholders in both languages:

```sh
cargo test --package dusk language_files
```

The client writes no visible text outside the language files:

```sh
cargo test --package dusk visible_text
```

It reads the client's `.rs`, `.html`, `.css` and `.svg` files and names the file of each text it
finds. In Rust code, outside tests, it accepts a string that cannot reach the page as words: a key,
an address, a template for an element's id, the path of an SVG shape, what is compared or matched,
and the value of an attribute or the argument of a function that is not shown, such as `class` or
`matches`. Any other name that the browser reads, and that is never shown, goes into the list
`NOT_TEXT` in `crates/dusk/src/visible_text.rs`. Between the tags of `view!` it accepts no words and no string, and in a shown
attribute, such as `title`, no string: write `{t("…")}` or `t("…")` there.

## Build as the image does

The [`Dockerfile`](../Dockerfile) builds the server, with the client and the language files in it, with
this command. It runs without Docker, with what [the build](build.md) needs:

```sh
cargo build --release --offline --locked --package dusk
```
