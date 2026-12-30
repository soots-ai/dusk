# Components

Every element of the web client's interface is built once, as a component under the one theme, and
used everywhere. A screen composes components and holds no styling of its own. The components are
in `crates/client/src/components/`.

## The contract

Every component follows these rules. A component that cannot meet them is not added.

- **Inputs:** every visible text and every accessible name comes from the caller. The component
  holds no text of its own.
- **States:** of empty, loading, error, disabled and read only, the component has those that apply
  to it. A state that does not apply is named in the component's documentation, with the reason.
- **Hidden:** the caller can hide the component. It is then neither shown nor reachable by keyboard
  or assistive software. Disabled is the exception, hiding is the rule.
- **Keyboard:** everything it does works with the keyboard alone, and focus is visible.
- **Assistive software:** it exposes a role and an accessible name.
- **Theme:** colours and sizes come only from the theme file, `crates/client/theme.css`. The theme
  checks, one for colours and one for sizes, pass: `cargo test --package dusk raw_`.
- **Tests:** the committed tests render it in each state that applies and check the observable
  result.

A new component also gets a section on this page and an example of each of its states in the
gallery.

## Button

`components::button::Button`, styled by `.button` in `crates/client/style.css`.

| Input | Meaning |
|---|---|
| `label` | The visible text, which is also the accessible name |
| `on_press` | Runs once for each click, Enter or Space |
| `loading` | Optional. Busy with what was asked |
| `disabled` | Optional. Cannot be used now |
| `hidden` | Optional. Not rendered at all |

The role is `button`, as it is a native `button` element.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Loading | Yes | A turning ring, `aria-busy="true"` and `aria-disabled="true"`. It keeps the focus and does not activate |
| Disabled | Yes | The native `disabled` attribute. It does not activate and Tab passes it |
| Empty | No | A button shows no data that could be missing, and its caller always gives it a text |
| Error | No | A button holds no value that can be wrong. The screen reports a failed action |
| Read only | No | A button has no value to read. One that cannot be used is disabled or hidden |

## The gallery

The gallery, at `/gallery`, shows every component in every state that applies, and how often each
example was activated. It is for development: it is only built with the Cargo feature `gallery`,
which is off by default. Never release a build that has it.

With what [the build](build.md) needs, run from the root of the repository:

```sh
cargo build --release --locked --offline --package dusk --features gallery
target/release/dusk --listen 127.0.0.1:8080 --identity-provider 127.0.0.1:8081
```

Then open `http://127.0.0.1:8080/gallery`. The gallery needs no identity provider, so nothing has
to listen on the second address. If `CARGO_TARGET_DIR` is set, the server is in `release/` under
that folder.

The next build without `--features gallery` leaves the gallery out again.

## Tests

```sh
cargo test --package dusk-client
```
