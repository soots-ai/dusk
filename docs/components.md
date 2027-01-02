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
- **Capability:** a control for an action is given the capability that action needs, as its
  `capability` input. A person without it does not get the control: it is not rendered, rather than
  disabled, and it is not rendered before the server has said what the person may do. The server
  checks the same capability itself: hiding a control guards nothing. A component that does not
  take the input yet gets it with its first use for an action.
- **Keyboard:** everything it does works with the keyboard alone, and focus is visible.
- **Assistive software:** it exposes a role and an accessible name.
- **Theme:** colours and sizes come only from the theme file, `crates/client/theme.css`. The theme
  checks, one for colours and one for sizes, pass: `cargo test --package dusk raw_`.
- **Tests:** the committed tests render it in each state that applies and check the observable
  result.

A new component also gets a section on this page, an entry in [the test that finds a second
implementation](#one-implementation-of-each-component) and an example of each of its states in the
gallery.

## The components and the mockup

The element of the approved mockup that each component stands for, as a selector, or `none` and
the reason. A test fails for a file in `components/` without a row:
`cargo test --package dusk second_component`.

| File in `components/` | Mockup element | Note |
|---|---|---|
| `badge.rs` | `.badge` | The kinds are `.badge.sec`, `.ok`, `.wa`, `.ba`, `.in`, `.vi` and `.out` |
| `banner.rs` | `.alert` | The kinds are `.alert.ok`, `.wa` and `.in`. The mockup has no banner of kind error and no close button in a message |
| `button.rs` | `.btn.p`, `.btn`, `.btn.g`, `.btn.sm` | The kinds filled, outlined and quiet, and the small size |
| `card.rs` | `.card` | With its head `.ch`, title `h3`, description `.ch p` and body `.cb`. The action is a `.btn` in the head |
| `checkbox.rs` | `.ck2` | |
| `date_field.rs` | `input.in` | The one of `type="date"` |
| `dialog.rs` | `.modal` | With its head `.dh`, body `.db` and footer `.df`, on the dimmed layer `.scrim` |
| `empty_state.rs` | `.empty` | |
| `file_field.rs` | none | The mockup has no file input |
| `loading.rs` | none | The mockup has no loading state |
| `menu.rs` | `.swbtn`, `.swmenu` | The button, and the list it opens with its buttons |
| `nav_link.rs` | `.side .ni` | The current one is `.ni.on` |
| `page_header.rs` | `.ph` | |
| `page_help.rs` | `.helpfab`, `.helpside` | The button, and the panel it opens with its head `.dh` and body `.db` |
| `person.rs` | `.who` | The mark is `.av` |
| `progress_bar.rs` | `.prog` | The filled part is its `i` |
| `searchable_select.rs` | `input.in` | Its field only. The mockup has no field that opens a list of options, narrows it by typing and picks one |
| `select.rs` | `select.in` | |
| `side_panel.rs` | `.drawer` | With `.dh`, `.db`, `.df` and `.scrim` as the dialog. The back trail is `.dback` |
| `table.rs` | `.tw`, `.thsort`, `input.in` | With its `table`, `th` and `td`. `.thsort` is the button of a sortable heading, `input.in` the search field |
| `tabs.rs` | `.utabs` | A tab is its `button`, the selected one `.on`, and a count `.n` |
| `text_area.rs` | `textarea.in` | |
| `text_field.rs` | `.field`, `input.in` | The label with its field, and the field |
| `toast.rs` | `.toast` | The mockup has no red toast and no close button in a message |

## Button

`components::button::Button`, styled by `.button` in `crates/client/style.css`.

| Input | Meaning |
|---|---|
| `label` | The visible text, which is also the accessible name. With `icon_only` it is only the name |
| `on_press` | Runs once for each click, Enter or Space |
| `loading` | Optional. Busy with what was asked |
| `disabled` | Optional. Cannot be used now |
| `submit` | Optional. Submits the form it stands in, which then does what was asked |
| `icon` | Optional. An `Icon` from `crates/client/src/icons.rs`, drawn before the text and hidden from assistive software. It can be a signal: the picture then changes while the button and the focus stay |
| `icon_only` | Optional. Only the icon is shown. The label is then the accessible name |
| `kind` | Optional. `ButtonKind::Filled` (the default), `Outlined` or `Quiet`: how it looks. It can be a signal: the look then changes while the button and the focus stay |
| `small` | Optional. The lower size, for tight places. Without it the button has the regular size |
| `hidden` | Optional. Not rendered at all |
| `capability` | Optional. What the action takes, from `crates/client/src/capability.rs`. Not rendered at all without it, see [the contract](#the-contract) |

The role is `button`, as it is a native `button` element. A caller that gives it the role `switch`
and `aria-checked`, with `icon_only` and no icon, gets the switch of the mockup, `.sw`.

| Kind | Mockup | For |
|---|---|---|
| Filled | `.btn.p` | The main action of what it stands in. Used without a choice |
| Outlined | `.btn` | An action beside the main one or on its own, and the close button of a message |
| Quiet | `.btn.g` | What stands beside the content, such as cancel, close or back. No background, also under the pointer |

Each kind has the regular size and the small one, `.btn.sm`. Under the pointer the filled and the
outlined button change their background. A disabled one is faded. A label that is wider than
its place wraps.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Loading | Yes | A turning ring, `aria-busy="true"` and `aria-disabled="true"`. It keeps the focus and does not activate |
| Disabled | Yes | The native `disabled` attribute. It does not activate and Tab passes it |
| Empty | No | A button shows no data that could be missing, and its caller always gives it a text |
| Error | No | A button holds no value that can be wrong. The screen reports a failed action |
| Read only | No | A button has no value to read. One that cannot be used is disabled or hidden |

The mockup has no loading button: the ring has no counterpart there and is not compared, nor is a
disabled button under the pointer. The component does not have the mockup's kinds `.btn.ai` and
`.btn.d`, or its size `.btn.lg`.

## Navigation link

`components::nav_link::NavLink`, styled by `.nav-link` in `crates/client/style.css`. It is made
for the surface of the navigation.

| Input | Meaning |
|---|---|
| `href` | The address of the page it leads to |
| `label` | The visible text, which is also the accessible name |
| `icon` | Optional. An `Icon` from `crates/client/src/icons.rs`, drawn before the text and hidden from assistive software |
| `current` | Optional. Its page is the one on screen: it is marked, with `aria-current="page"` |
| `hidden` | Optional. Not rendered at all |
| `test_id` | Optional. The `data-test` attribute, by which a check of the rendered page finds the link |
| `capability` | Optional. What opening the page takes, from `crates/client/src/capability.rs`. Not rendered at all without it, see [the contract](#the-contract) |

The role is `link`, as it is a native `a` element. Enter follows it.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | No | A link shows no data that could be missing, and its caller always gives it a text |
| Loading | No | Following it only changes the page. The page reports its own loading |
| Error | No | A link holds no value that can be wrong. A page that does not exist says so itself |
| Disabled | No | A link that cannot be followed is hidden |
| Read only | No | A link has no value to read |

The mockup's entry can also show a count, `.ni .cnt`, which the component does not have.

## Narrow windows

In a window of 760 px and less, the navigation is hidden and a menu button stands at the left of
the top bar. It is a [button](#button) named **Menu**, with `aria-expanded`. It opens the
navigation over the page, dims the rest and gives the focus to the first link. While the menu is
open the page and the page help cannot be reached. Choosing a page, a tap outside the menu, Escape
and the menu button (for assistive software) close it. A wider window shows the navigation beside
the page, without the button. Paper is not a narrow window.

The button and the menu are in `crates/client/src/side_menu.rs`. A page is as wide as the window:
what is wider, such as a [table](#table) or a row of [tabs](#tabs), scrolls within itself, and the
actions of a [page header](#page-header) move below its title.

## Card

`components::card::Card`, a container with a title, styled by `.card` in `crates/client/style.css`.

| Input | Meaning |
|---|---|
| `title` | The visible title, which is also the accessible name |
| `description` | Optional. More about the card, below the title |
| `action` | Optional. What can be done with the card, at the right of its head: usually a [button](#button) |
| content | What stands between the tags |
| `loading` | Optional. A text while the content is on its way |
| `error` | Optional. A text when the content could not be had |
| `empty` | Optional. A text when there is nothing to show |
| `hidden` | Optional. Not rendered at all |

The role is `region`, as it is a `section` element with a name. The name is the title alone.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Loading | Yes | The head and the loading text, with `aria-busy="true"` |
| Error | Yes | The head and the error text |
| Empty | Yes | The head and the empty text |
| Disabled | No | A card does nothing that could be unavailable. A control inside it has its own state |
| Read only | No | A card holds no value that could be changed |

When more than one of `loading`, `error` and `empty` has a text, the first in this order is shown.
The head is the title, the description and the action, and it stays in every state. The card
itself takes no keyboard focus; its action does. A [table](#table) that is the only content
reaches the card's edges.

The mockup has no loading, error or empty text in a card: these are not compared.

## Badge

`components::badge::Badge`, a short status, styled by `.badge` in `crates/client/style.css`.

| Input | Meaning |
|---|---|
| `text` | The visible text, which is also the accessible name. It says the status |
| `kind` | Optional. `BadgeKind::Neutral` (the default), `Good`, `Warning`, `Bad`, `Info` or `Accent`: the colours. `Accent` marks the current one of a few. `Outlined` has a border and no background |
| `hidden` | Optional. Not rendered at all |

The role is `note`. It is not a live region: a screen announces a change of status where needed.
In a table cell a long text wraps. It takes no keyboard focus, as it does nothing.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | No | A badge is its text, which the caller always gives it. With no status, hide it |
| Loading | No | What holds the badge says that it is loading |
| Error | No | A badge holds no value that can be wrong. A bad status is the kind `Bad` |
| Disabled | No | A badge does nothing that could be unavailable |
| Read only | No | A badge has no value that could be changed |

## Table

`components::table::Table`, column headings and rows, styled by `.table`, `.table-scroll`,
`.thsort` and `.table-search` in `crates/client/style.css`.

| Input | Meaning |
|---|---|
| `name` | The accessible name |
| `columns` | The column headings |
| `rows` | The cells of each row, one for each column. A cell can hold another component |
| `empty_text` | Shown when there are no rows |
| `loading` | Optional. A text while the rows are on their way |
| `error` | Optional. A text when the rows could not be had |
| `hidden` | Optional. Not rendered at all |
| `sortable` | Optional. The places of the columns, from 0, whose heading sorts |
| `search` | Optional. A search field: `Search::new` takes its accessible name, its placeholder and the text for when no row matches |
| `values` | Optional. What each cell says, row by row in the order of `rows`: `Value::Text` or `Value::Number`. Give it with `sortable` or `search` |
| `sorted` | Optional. How the rows are sorted, a `Sort`, for a caller that wants to set or read it |
| `query` | Optional. The text in the search field, for a caller that wants to set or read it |
| `on_row_press` | Optional. Runs with the place in `rows` of a row that is clicked beside its controls. Give the row a control that does the same, for the keyboard |

The role is `table`, and each heading is a `columnheader`. A table wider than its space scrolls
within itself. The element that scrolls has the table's name and takes the focus with Tab; the
arrow keys then scroll it.

A table with neither `sortable` nor `search` is a plain table: no button and no field.

**Sorting.** The heading of a column in `sortable` is a button with a mark that assistive software
does not read: `↕`, `↑` when the rows ascend by that column and `↓` when they descend. The
column heading then has `aria-sort`. Activating it sorts ascending, activating it again turns the
order round, and another heading starts ascending. Numbers sort as numbers and text regardless of
letter case. Rows with equal values keep the caller's order, both ways.

**Sorting elsewhere.** A caller that sorts its rows itself, such as by asking the server, gives
`sortable` and `sorted` but no `values`: the rows stay as given.

**A search field on its own.** `components::table::SearchField` is the field of the table, for a
caller that does the search itself and places the field where it wants. It takes `label`, the
accessible name, `placeholder`, `value` and `on_input`, which gets the whole text after each
change. It is a native `search` field. It has no states of its own: its caller hides, and reports
loading and errors, around it.

**Searching.** The field leaves the rows in which some cell contains the text, regardless of
letter case. Each cell is looked at on its own, and a number in its plain form, such as `10` or
`2.5`. The sorting stays while searching. The field stands above the table and takes its width.

| Key | What it does |
|---|---|
| Tab, Shift+Tab | Go to the search field, the element that scrolls, each sortable heading and what the cells hold |
| Enter, Space on a sortable heading | Sorts. The focus stays on the heading |

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | Yes | No rows: the headings and the empty text. Rows of which none matches the search: the headings and the search's own text |
| Loading | Yes | The headings and the loading text, with `aria-busy="true"` |
| Error | Yes | The headings and the error text |
| Disabled | No | Sorting and searching only change what is on screen, so they are always possible. A control in a cell has its own state |
| Read only | No | A table only shows values: none can be changed in it |

Loading goes before the error, the error before the empty text, and that before the text of the
search.

The mockup has no loading, error or empty text in a table, and no text in a table for a search that
matches nothing: these are not compared with it.

## Text field

`components::text_field::TextField`, a label, a one line input and a validation message, styled by
`.field` in `crates/client/style.css`.

| Input | Meaning |
|---|---|
| `label` | The visible label, which is also the accessible name. A click on it moves to the field |
| `value` | The text in the field |
| `on_input` | Runs with the whole text after each change the person makes. The caller keeps it |
| `placeholder` | Optional. Shown while the field is empty |
| `message` | Optional. What is wrong with the value |
| `loading` | Optional. The value is on its way |
| `readonly` | Optional. The text can be read and selected, not changed |
| `disabled` | Optional. Cannot be used now |
| `hidden` | Optional. Not rendered at all |

The role is `textbox`, as it is a native `input` element of type `text`. The field takes the width
of the space it stands in.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | Yes | No text: the placeholder, when the caller gives one |
| Loading | Yes | A turning ring and `aria-busy="true"`. It keeps the focus and takes no typing, as the value that arrives would replace it. It is read only meanwhile |
| Error | Yes | With a `message`: `aria-invalid="true"`, and the message below the field is its description |
| Disabled | Yes | The native `disabled` attribute. Tab passes it |
| Read only | Yes | The native `readonly` attribute. It takes the focus and its text can be selected |

The mockup has no loading, read only, disabled or error state of a field: these are not compared.
The component does not have the hint that the mockup can show below a field.

## Searchable select

`components::searchable_select::SearchableSelect`, a field in which a person types to narrow a
list of options and picks one. Its field looks like a [text field](#text-field); the list is
styled by `.select-popup` and `.select-option` in `crates/client/style.css`.

| Input | Meaning |
|---|---|
| `label` | The visible label, which is also the accessible name of the field and of the list |
| `options` | The options, each a text of its own |
| `value` | The chosen option, or none. The caller keeps it |
| `on_pick` | Runs once for each pick, with the picked option |
| `empty_text` | Shown when no option matches, or there are none |
| `loading` | Optional. A text while the options are on their way |
| `error` | Optional. A text when the options could not be had |
| `readonly` | Optional. The choice can be read, not changed |
| `disabled` | Optional. Cannot be used now |
| `hidden` | Optional. Not rendered at all |

The field has the role `combobox`, the list `listbox` and each entry `option`.

Typing shows the options whose text contains what was typed, whatever the letter case. A click on
the field, or Arrow Down or Arrow Up in it, opens the list with every option. The arrow keys move
the mark, which the field exposes with `aria-activedescendant`; the focus stays on the field.
Enter or a click picks an option and closes the list. Escape, or leaving the field, closes the
list and keeps the earlier choice. Inside a [dialog](#dialog), Escape with the list open closes
only the list.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | Yes | No match, or no options: the list shows the empty text |
| Loading | Yes | The list shows the loading text in place of the options. A turning ring and `aria-busy="true"` beside the field |
| Error | Yes | The list shows the error text in place of the options |
| Disabled | Yes | The native `disabled` attribute. Tab passes it |
| Read only | Yes | The native `readonly` attribute. It takes the focus, and the list does not open |

Loading goes before the error, and the error before the empty text.

The mockup has no searchable select: only its field is compared, with `input.in`. The list and
the states of the component have no counterpart there.

## Checkbox

`components::checkbox::Checkbox`, a box that is on or off, its label and a validation message,
styled by `.checkbox-row` and `.checkbox-input` in `crates/client/style.css`.

| Input | Meaning |
|---|---|
| `label` | The visible label, which is also the accessible name. A click on it changes the box |
| `value` | Whether the box is ticked. The caller keeps it |
| `on_change` | Runs once for each change the person makes, with the new value |
| `message` | Optional. What is wrong with the value |
| `readonly` | Optional. The value can be read, not changed |
| `readonly_text` | Optional. Words such as "Cannot be changed", which describe the box to assistive software while it is read only |
| `disabled` | Optional. Cannot be used now |
| `hidden` | Optional. Not rendered at all |

The role is `checkbox`, as it is a native `input` element of type `checkbox`. Space changes it.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | No | A box is on or off: it cannot lack a value |
| Loading | No | The screen shows a box once it has its value, and reports its own loading until then |
| Error | Yes | With a `message`: `aria-invalid="true"`, and the message below the box is its description |
| Disabled | Yes | The native `disabled` attribute. Tab passes it |
| Read only | Yes | `aria-readonly="true"`. It takes the focus, and a click or Space does nothing. Chrome does not report this state for a checkbox, so give `readonly_text`: it is then part of the description |

The mockup has no error or read only checkbox: these are not compared. It disables a checkbox
without a style of its own, so a disabled one is compared with `.ck2` in colours and size. The
fading of a disabled checkbox, and the grey of a disabled box that is off, are not compared.

## Select

`components::select::Select`, a field that picks one of a few options from a list. It looks like a
[text field](#text-field). For a long list, or one that is loaded, use the
[searchable select](#searchable-select).

| Input | Meaning |
|---|---|
| `label` | The visible label, which is also the accessible name. A click on it moves to the field |
| `options` | The options, each a text of its own |
| `value` | The chosen option, or none. The caller keeps it |
| `on_change` | Runs once for each change the person makes, with the chosen option |
| `message` | Optional. What is wrong with the choice |
| `readonly` | Optional. The choice can be read, not changed |
| `readonly_text` | Optional. Words such as "Cannot be changed", which describe the field to assistive software while it is read only |
| `disabled` | Optional. Cannot be used now |
| `hidden` | Optional. Not rendered at all |

The role is `combobox`, as it is a native `select` element. The browser draws its list and handles
its keys.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | Yes | No options, or no chosen one among them: the field is empty |
| Loading | No | The screen shows the field once it has its options. A list that is on its way is the searchable select's |
| Error | Yes | With a `message`: `aria-invalid="true"`, and the message below the field is its description |
| Disabled | Yes | The native `disabled` attribute. Tab passes it |
| Read only | Yes | `aria-readonly="true"`. It takes the focus, its list does not open and keys do not change it. Chrome does not report this state for a select, so give `readonly_text`: it is then part of the description |

The mockup has no read only, disabled or error state of a select: these are not compared.

## Text area

`components::text_area::TextArea`, a label, an input of more than one line and a validation
message. It looks like a [text field](#text-field) and can be made higher.

| Input | Meaning |
|---|---|
| `label` | The visible label, which is also the accessible name. A click on it moves to the field |
| `value` | The text in the field |
| `on_input` | Runs with the whole text after each change the person makes. The caller keeps it |
| `placeholder` | Optional. Shown while the field is empty |
| `message` | Optional. What is wrong with the value |
| `readonly` | Optional. The text can be read and selected, not changed |
| `disabled` | Optional. Cannot be used now |
| `hidden` | Optional. Not rendered at all |

The role is `textbox`, with more than one line, as it is a native `textarea` element. Enter adds a
line.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | Yes | No text: the placeholder, when the caller gives one |
| Loading | No | The screen shows the field once it has its text, and reports its own loading until then |
| Error | Yes | With a `message`: `aria-invalid="true"`, and the message below the field is its description |
| Disabled | Yes | The native `disabled` attribute. Tab passes it |
| Read only | Yes | The native `readonly` attribute. It takes the focus and its text can be selected |

The mockup has no read only, disabled or error state of a text area: these are not compared.

## Date field

`components::date_field::DateField`, a label, one date and a validation message. It looks like a
[text field](#text-field).

| Input | Meaning |
|---|---|
| `label` | The visible label, which is also the accessible name. A click on it moves to the field |
| `value` | The date as `2026-03-14`, or an empty text without one |
| `on_input` | Runs after each change the person makes, with the date in that form, or an empty text while it is not whole. While a year is typed it also runs for each shorter year |
| `message` | Optional. What is wrong with the value |
| `readonly` | Optional. The date can be read, not changed |
| `readonly_text` | Optional. Words such as "Cannot be changed", which describe the field to assistive software while it is read only |
| `disabled` | Optional. Cannot be used now |
| `hidden` | Optional. Not rendered at all |

It is a native `input` element of type `date`: the browser shows the date as the person's device
writes it, takes the keys for its day, month and year, and has a calendar.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | Yes | No date: the browser shows the parts to fill in |
| Loading | No | The screen shows the field once it has its date, and reports its own loading until then |
| Error | Yes | With a `message`: `aria-invalid="true"`, and the message below the field is its description |
| Disabled | Yes | The native `disabled` attribute. Tab passes it |
| Read only | Yes | The native `readonly` attribute. It takes the focus, and neither keys nor the calendar change it. Chrome does not report this state for a date input, so give `readonly_text`: it is then part of the description |

The mockup has no read only, disabled or error state of a date field: these are not compared.

## File field

`components::file_field::FileField`, a label, a box with a button and the name of the file, and a
validation message, styled by `.file-box` in `crates/client/style.css`.

| Input | Meaning |
|---|---|
| `label` | The visible label, which the accessible name starts with. A click on it opens the file chooser |
| `button_text` | The text on the button |
| `empty_text` | Shown while there is no file |
| `value` | The name of the file the caller holds, or none |
| `on_pick` | Runs once for each file the person chooses or drops on the box, with the file itself. The caller keeps it |
| `message` | Optional. What is wrong with the file |
| `readonly` | Optional. The file name can be read, no file can be chosen |
| `readonly_text` | Optional. Words such as "Cannot be changed", which describe the field to assistive software while it is read only |
| `disabled` | Optional. Cannot be used now |
| `hidden` | Optional. Not rendered at all |

It is a native `input` element of type `file`, which lies unseen over the box, so that the
browser's own words are not shown. Browsers report it as a button. Its accessible name is the
label and then what the box shows: the file name or the empty text. Enter or Space opens the
file chooser.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | Yes | No file: the empty text |
| Loading | No | It only hands the file to its caller, which reports what it then does with it |
| Error | Yes | With a `message`: `aria-invalid="true"`, and the message below the box is its description |
| Disabled | Yes | The native `disabled` attribute. Tab passes it |
| Read only | Yes | It takes the focus, and no file can be chosen or dropped. No role for it can say read only, so give `readonly_text`: it is then part of the description |

## Drop down menu

`components::menu::Menu`, a button and the list of actions it opens, styled by `.menu-button`,
`.menu-list` and `.menu-entry` in `crates/client/style.css`.

| Input | Meaning |
|---|---|
| `label` | The visible text of the button, which starts its accessible name. It also names the list |
| `entries` | The actions, in their order, each an `Entry` |
| `on_choose` | Runs once each time the person runs an entry, with its place from 0 |
| `second` | Optional. A second line on the button |
| `initials` | Optional. Initials in the mark of a [person](#person) on the button, hidden from assistive software |
| `hidden` | Optional. Not rendered at all |

An `Entry` is made with `Entry::new(label)`: the label is the visible text. `.second(text)` and
`.initials(text)` are optional, as those of the button.

The button has the role `button`. It says that it opens a menu (`aria-haspopup="true"`), and with
`aria-expanded` whether the list is open. The list has the role `menu` and each entry `menuitem`.

| Key | What it does |
|---|---|
| Enter, Space, Arrow Down on the button | Open the list, with the focus on the first entry |
| Arrow Down, Arrow Up | Go to the next or previous entry, and round from the last to the first |
| Home, End | Go to the first or last entry |
| Enter, Space on an entry | Run it, close the list and give the focus back to the button |
| Escape | Closes the list, runs nothing and gives the focus back to the button |
| Tab, Shift+Tab | Close the list and go on from the button |

A held Enter or Space counts once. A click on the button opens or closes the list, a click on an
entry runs it, and a click elsewhere closes the list without running anything. The list opens
below the button, or above it where there is no room below. Inside a [dialog](#dialog) or a
[side panel](#side-panel), Escape with the list open closes only the list.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | No | A menu is its actions. With none to offer, hide it: a button without entries opens nothing |
| Loading | No | The screen shows the menu once it knows its actions |
| Error | No | It holds no value that can be wrong. The screen reports a failed action |
| Disabled | No | An action that cannot be used is left out, and a menu without any is hidden |
| Read only | No | It holds no value that could be changed |

The mockup opens its list above the button. It has no list that opens below or scrolls, and no
focus mark of its own: these are not compared. All its buttons and entries have initials and a
second line. Its menu also has a heading, a mark on the current person and an arrow on the
button. They are no actions, and the component has none of them.

## Banner

`components::banner::Banner`, a message that stays in the page, styled by `.banner` in
`crates/client/style.css`.

| Input | Meaning |
|---|---|
| `text` | The visible message |
| `kind` | Optional. `MessageKind::Info` (the default), `Success`, `Warning` or `Error`: the colours and the role |
| `close_label` | The text of its button, which is also its accessible name. The button closes the banner, or does what this text says, such as try again |
| `on_close` | Runs when the person presses the button. To close the banner, the caller hides or removes it |
| `loading` | Optional. What the button asked for is running: it is busy, as a [button](#button) is, and does not activate |
| `icon` | Optional. An `Icon` from `crates/client/src/icons.rs`, drawn before the text in the colour of the kind and hidden from assistive software |
| `hidden` | Optional. Not rendered at all |

The role is `alert` for an error and `status` for the other kinds. The colours only repeat the
kind, so the text has to say what happened. The button is a small outlined [button](#button). Where there
is no room for it beside the text, it moves below. The icon, the text and the button stand at
the top.

The mockup has no banner of kind error and no close button in a banner: of these, only the sizes
of `.alert` and `.btn.sm` are taken.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | No | A banner is its text, which the caller always gives it. With nothing to say, hide it |
| Loading | Yes | The button is busy while `loading`: what it asked for is running. What loads in place of a message is said by what holds the banner |
| Error | Yes | The kind `Error`: an alert |
| Disabled | No | A message cannot be unavailable, and its button is never disabled |
| Read only | No | A banner holds no value that could be changed |

### Notice

`components::banner::Notice` is a short message about what just happened, such as on the sign in
page after a sign out. It takes `text`, has the role `status`, has no button and stays for as
long as the page does. It is styled by `.notice`, from `#auth .warn` of the mockup. With `info` it
is marked as information, with a picture before the text, as `.alert.in` of the mockup: the dialog
that [removes a person](sign-in.md#remove-a-person) says so what they own.

## Toast

`components::toast::Toast`, a short message above the page, styled by `.toast` in
`crates/client/style.css`. It stands in a `components::toast::ToastStack`, which keeps toasts at
the lower edge of the window, one over the other. A screen has one stack.

The inputs, the roles and the close button are those of the [banner](#banner), without the icon
and `loading`.

The mockup has no red toast and no close button in a toast: of these, only the sizes of `.toast`
and `.btn.sm` are taken. With its button, a toast is higher than the mockup's.

A toast does not take the focus when it appears. It has no timer: it stays until the person closes
it or the caller removes it. It is reached with Tab where the stack stands in the page.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | No | A toast is its text, which the caller always gives it. With nothing to say, show none |
| Loading | No | A toast reports what has happened. What is still running says so itself |
| Error | Yes | The kind `Error`: an alert |
| Disabled | No | A message cannot be unavailable, and it can always be closed |
| Read only | No | A toast holds no value that could be changed |

## Dialog

`components::dialog::Dialog`, a modal dialog with a confirmation form, styled by `.dialog` in
`crates/client/style.css`. It is built from the [button](#button); form content is usually a
[text field](#text-field).

| Input | Meaning |
|---|---|
| `open` | Whether it is on screen |
| `title` | The visible title, which is also the accessible name |
| `text` | What the person is asked to confirm. It is also the accessible description |
| `confirm_label` | The text of the confirm button, which is also its accessible name |
| `cancel_label` | The text of the cancel button, which is also its accessible name |
| `on_confirm` | Runs once for each confirmation. The caller does the work and closes the dialog |
| `on_cancel` | Runs on Escape and on the cancel button. The caller closes the dialog |
| content | Optional. Form content between the text and the buttons |
| `loading` | Optional. The caller is working on a confirmation |
| `error` | Optional. What went wrong with the confirmation |
| `confirm_icon`, `cancel_icon` | Optional. A picture before the text of that button |
| `confirm_only` | Optional. No cancel button, for a dialog that only shows something |

The caller hides the dialog by setting `open` to `false`: it is then not rendered at all.

The role is `dialog`, as it is a native `dialog` element, shown as modal. The page behind is
dimmed and cannot be reached or scrolled. A click on it does not close the dialog.

| Key | What it does |
|---|---|
| Tab, Shift+Tab | Go to the next or previous control, and round from the last to the first. A body that scrolls and has no control is a stop of its own |
| Arrow keys, Page Up, Page Down, Home, End | With the focus in a body that scrolls, scroll it |
| Escape | Cancels, also while loading |
| Enter in a field | Confirms |
| Enter or Space on a button | Cancels or confirms |

An Enter that is held down counts once: its repeats neither confirm nor cancel. In a textarea
they still add lines.

Opening moves the focus to the first control. Closing gives it back to what had it before, which
is normally the control that opened the dialog.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | Yes | No form content: the title, the text and the two buttons |
| Loading | Yes | The confirm button is busy, as a [button](#button) is, and confirming does nothing. Cancel and Escape still close the dialog; closing does not stop the caller's work. The caller sets `loading` in `on_confirm` |
| Error | Yes | The error text above the buttons, as an alert. The dialog can be confirmed again |
| Disabled | No | A dialog that cannot be used is not opened |
| Read only | No | A dialog holds no value of its own. A field in it has its own state |

The cancel button is the quiet [button](#button) and the confirm button the filled one.

The mockup's dialog is always given a body, and has no error and no busy confirm button: the
error, the loading state and the body left out when there is no content are not compared. The
component does not have the cross in the head of the mockup's dialog, or its wider sizes.

## Side panel

`components::side_panel::SidePanel`, a modal dialog at the right edge of the window for the detail
of one thing, styled by `.side-panel` in `crates/client/style.css`. It has a head with a title and
a close button, an optional back trail, a body that scrolls, and an optional footer. It is built
from the [button](#button).

| Input | Meaning |
|---|---|
| `open` | Whether it is on screen |
| `title` | The visible title, which is also the accessible name |
| `close_label` | The accessible name of the close button, which shows a cross |
| `on_close` | Runs on Escape, on the close button and on a click on the dimmed page. The caller closes the panel |
| content | The body, between the tags |
| `description` | Optional. What the panel shows, below the title. It is also the accessible description |
| `back` | Optional. The back trail: `Back::new(label)` is the text of its button, and `.steps(text)` a text beside it |
| `on_back` | Optional. Runs on the back button. The caller shows what was there before. Give it with `back` |
| `footer` | Optional. The actions below the body, usually [buttons](#button) |

The caller hides the panel by setting `open` to `false`: it is then not rendered at all.

The role is `dialog`, as it is a native `dialog` element, shown as modal. The page behind is
dimmed and cannot be reached or scrolled. The head, the back trail and the footer stay in place
while the body scrolls. The caller can change the title and the rest while the panel is open: the
body then starts at its top again.

| Key | What it does |
|---|---|
| Tab, Shift+Tab | Go to the next or previous control, and round from the last to the first. A body that scrolls and has no control is a stop of its own |
| Arrow keys, Page Up, Page Down, Home, End | With the focus in a body that scrolls, scroll it |
| Escape | Closes. With an open list, menu or dialog inside the panel, only that closes |
| Enter or Space on the close or back button | Closes, or goes one step back |

An Enter that is held down counts once, as in a [dialog](#dialog).

A double click that opens the panel leaves it open: its second click, which lands in the panel or
on the dimmed page, does nothing.

Opening moves the focus to the first control, the close button. When new content removes the
control that has the focus, the focus goes there too. Closing gives it back to what had it before,
which is normally the control that opened the panel.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | No | The body is the caller's. With nothing to show, the caller puts an [empty state](#empty-state) in it |
| Loading | No | The body is the caller's, which reports its own loading there |
| Error | No | A panel holds no value that can be wrong. A [banner](#banner) in the body says what failed |
| Disabled | No | A panel that cannot be used is not opened |
| Read only | No | A panel holds no value of its own. A field in it has its own state |

In the mockup the back trail is the top of the body, where it stays while the body scrolls. Here
it stands between the head and the body.

## Page help

`components::page_help::PageHelp`, the explanation of a page: a round question mark button at the
lower right, and the panel it opens at the right side, at most 360 px wide, in place of the button.
Unlike the [side panel](#side-panel) it is not modal: it does not dim the page, and the page beside
it stays usable. Toasts, open lists and menus lie above the panel and the button. A
[dialog](#dialog) or a side panel that opens closes it. It is styled by
`.page-help-button` and `.page-help` in `crates/client/style.css`, takes its head from the side
panel and closes with the [button](#button). The workspace has one for all its pages: an area gives
the text of its pages, see [areas](areas.md#the-help-of-a-page).

| Input | Meaning |
|---|---|
| `name` | The accessible name of the button and of the panel |
| `title` | The visible title of the panel |
| `intro` | The introduction below the title |
| `close_label` | The accessible name of the close button, which shows a cross |
| `parts` | Optional. The parts of the body: `Part::new(heading, text)`, with `.hidden(signal)` for one that is not always there |
| `hidden` | Optional. Not rendered at all |

The component opens and closes the panel itself. The caller puts it in a positioned element, such
as one with `position: relative`: the button stands 16 px from the right and lower edge of the
nearest one, and the panel fills its right side. It is made for a page, not for a dialog or a side
panel. A page has one.

The button has the role `button`, as it is a native `button` element. The panel has the role
`complementary`, as it is an `aside` element with a name, and its title and the headings of its
parts are headings.

| Key | What it does |
|---|---|
| Tab, Shift+Tab | Reach the button. From the open panel, go on to its controls and out to the page. A body that scrolls is a stop of its own |
| Enter or Space on the button | Opens, and moves the focus to the close button |
| Arrow keys, Page Up, Page Down, Home, End | With the focus in a body that scrolls, scroll it |
| Escape | Closes, wherever the focus is. With an open list or an open menu, only that closes |
| Enter or Space on the close button | Closes |

Closing with Escape or with the close button gives the focus to the help button. A dialog or a side
panel that opens keeps the focus. An Enter that is held down counts once.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | Yes | Without parts the panel shows its title and introduction only |
| Loading | No | The texts are the caller’s, who has them before showing the help |
| Error | No | A help holds no value that can be wrong |
| Disabled | No | A help that cannot be used is hidden |
| Read only | No | A help holds no value of its own |

The mockup does not have a Tab stop or focus mark for a body that scrolls, or a title long enough to
wrap, so these are not compared. It differs in one way: its pictures are its own, with thinner lines
than the icons of the library.

## Page header

`components::page_header::PageHeader`, the title of a page with its description and actions,
styled by `.page-header` in `crates/client/style.css`. A page with actions has it at its top.

| Input | Meaning |
|---|---|
| `title` | The visible title, a heading |
| `description` | Optional. What the page is about, below the title |
| content | Optional. The actions, at the right: usually [buttons](#button) |
| `hidden` | Optional. Not rendered at all |
| `heading` | Optional. A reference to the title, which makes it the heading of the page: it can be given the focus and has `data-test="title"` |

The title has the role `heading`, as it is a native `h1` element. The header takes no keyboard
focus by Tab; its actions do.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | No | A header is its title, which the caller always gives it |
| Loading | No | The page below the header reports its own loading |
| Error | No | A header holds no value that can be wrong. The page reports a failed action |
| Disabled | No | A header does nothing that could be unavailable. An action has its own state |
| Read only | No | A header holds no value that could be changed |

## Tabs

`components::tabs::Tabs`, a row of names with one of them selected, styled by `.tabs` in
`crates/client/style.css`.

| Input | Meaning |
|---|---|
| `name` | The accessible name of the row |
| `tabs` | The tabs, in their order, each a `Tab` |
| `selected` | The place of the selected tab, from 0. The caller keeps it |
| `on_select` | Runs when the person chooses a tab, with its place. The caller then shows what belongs to it |
| `hidden` | Optional. Not rendered at all |

A `Tab` is made with `Tab::new(label)`: the label is the visible text and the accessible name.
`.count(number)` is optional and shows a number after the label. The accessible name is then the
label and the number.

A row that is wider than its place in a [narrow window](#narrow-windows) scrolls sideways, and each
tab keeps its text on one line.

The role of the row is `tablist` and that of each tab `tab`. The selected one has
`aria-selected="true"`. The content below the row is the caller's.

| Key | What it does |
|---|---|
| Tab, Shift+Tab | Go to the selected tab, and from it out of the row |
| Arrow Right, Arrow Left | Select the next or previous tab and move the focus to it, round from the last to the first |
| Home, End | Select the first or last tab and move the focus to it |
| Enter, Space | Choose the tab that has the focus |

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | No | The caller always gives it tabs. With none to offer, hide it. A count of 0 is shown |
| Loading | No | What the tab leads to reports its own loading. A count not yet known is left out |
| Error | No | Tabs hold no value that can be wrong |
| Disabled | No | A tab that cannot be opened is left out |
| Read only | No | Choosing a tab only changes what is on screen |

## Empty state

`components::empty_state::EmptyState`, what a place says when there is nothing in it yet, styled
by `.empty-state` in `crates/client/style.css`.

| Input | Meaning |
|---|---|
| `icon` | An `Icon` from `crates/client/src/icons.rs`, drawn above the title and hidden from assistive software |
| `title` | What there is none of |
| `text` | What that means or what to do |
| content | Optional. The action, below the text: usually a [button](#button) |
| `hidden` | Optional. Not rendered at all |

The title and the text are plain paragraphs. It takes no keyboard focus; its action does.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | Yes | It is the empty state itself: the icon, the title and the text |
| Loading | No | While content is on its way, what holds it says so instead |
| Error | No | Content that could not be had is not empty: a [banner](#banner) says what failed |
| Disabled | No | It does nothing that could be unavailable. Its action has its own state |
| Read only | No | It holds no value that could be changed. Where nothing can be added, leave the action out |

## Loading state

`components::loading::Loading`, what a place says while its content is on its way, styled by
`.loading` in `crates/client/style.css`.

| Input | Meaning |
|---|---|
| `text` | What is on its way. It starts with the word for loading |
| `hidden` | Optional. Not rendered at all |

A turning ring stands before the text. With reduced motion it does not turn. The role is `status`,
with `aria-busy="true"`. It takes no keyboard focus, as it does nothing. A page does not use it
itself: [`PageStates`](#the-three-states-of-a-page) does.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Loading | Yes | It is the loading state itself: the ring and the text |
| Empty | No | Content that is there and holds nothing is an [empty state](#empty-state) |
| Error | No | Content that could not be had is not on its way: a [banner](#banner) says what failed |
| Disabled | No | It does nothing that could be unavailable |
| Read only | No | It holds no value that could be changed |

The mockup has no loading state: this one is not compared.

## The three states of a page

A page that asks the server for something has three states besides its content: loading, an error
with a retry, and empty. `PageStates`, in `crates/client/src/page_states.rs`, shows them, and
`PageData` asks for what the page shows. A page builds none of them itself.

An area `sample` with a page at `/sample` that lists the names that `GET /api/sample` gives as a
JSON list, such as `["Alpha","Beta"]`. Its server route is added as [areas](areas.md#server)
describes; a real one checks the [capability](refusals.md) of every request. The page is
`crates/client/src/areas/sample.rs`, and `sample,` is one more line in the list of
`crates/client/src/areas.rs`:

```rust
//! The sample area.

use leptos::prelude::*;
use leptos_router::path;

use super::{route, Area};
use crate::{
    components::empty_state::EmptyState,
    i18n::t,
    icons::Icon,
    page_states::{PageData, PageStates},
    Page,
};

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/sample/en.json"),
        include_str!("../../locales/sample/nl.json"),
    ],
    pages: || vec![route(path!("/sample"), page)],
    ..Area::EMPTY
};

fn page() -> impl IntoView {
    let names = PageData::<Vec<String>>::get("/api/sample");
    view! {
        <Page title=t("sample.title")/>
        <PageStates
            state=names.state(Vec::is_empty)
            loading=t("sample.loading")
            failed=t("sample.failed")
            on_retry=names.retry().run
            retrying=names.retry().busy
            empty=nothing
        >
            <ul>
                {move || {
                    names
                        .with(|names| {
                            names
                                .iter()
                                .map(|name| view! { <li>{name.clone()}</li> })
                                .collect_view()
                        })
                }}
            </ul>
        </PageStates>
    }
}

fn nothing() -> impl IntoView {
    view! {
        <EmptyState
            icon=Icon::Package
            title=t("sample.empty.title")
            text=t("sample.empty.text")
        />
    }
}
```

Its texts, in `crates/client/locales/sample/en.json`:

```json
{
  "sample.title": "Sample area",
  "sample.loading": "Loading the names.",
  "sample.failed": "The names could not be loaded.",
  "sample.empty.title": "No names yet",
  "sample.empty.text": "Add a name and it shows here."
}
```

And in `nl.json`:

```json
{
  "sample.title": "Voorbeeldgebied",
  "sample.loading": "Laden van de namen.",
  "sample.failed": "De namen konden niet worden geladen.",
  "sample.empty.title": "Nog geen namen",
  "sample.empty.text": "Voeg een naam toe, dan staat die hier."
}
```

What the page then does, without more code:

- Until the server has confirmed the session and answered, it says that it is loading, and shows
  none of its content.
- When the answer is an empty list, it shows the empty state.
- When the request fails, or gets no answer within 15 seconds, it says so with a button **Try
  again**, which asks again. Each visit of the page asks anew: older data never shows.
- A person whose session has ended leaves for the sign in page. While the session cannot be
  checked, only the message of the page's heading shows.

The inputs of `PageStates`, all optional:

| Input | Meaning |
|---|---|
| `state` | `State::Loading`, `Failed`, `Empty` or `Ready` (the default). `PageData::state` gives it |
| `loading` | The loading text. Without it: **Loading** |
| `failed` | The error text. Without it: **This could not be loaded.** |
| `on_retry` | Asks again. Needed with `State::Failed` |
| `retrying` | The retry is running: the button is busy and keeps the focus |
| `empty` | What shows with `State::Empty`, usually an [empty state](#empty-state) |
| content | What stands between the tags, shown with `State::Ready` |

A page that asks nothing gives a state that stays, such as `state=State::Empty`. A page that keeps
its answer itself, because it also changes it, asks with `page_states::load` and gets the state
with `State::of`, as the [tasks](tasks.md) page does.

A window over a page, such as a side panel, is not part of the page's states. One that shows what
the server gave opens with `page_states::confirmed_once` and puts its content in a `PageStates` of
its own, with `crate::sign_in::Unreachable` above it, as the drawer of a task does. The four pages that are empty without a
procedure pack show `NothingStarted`, in `crates/client/src/no_pack.rs`: no pack is installed, or no
baseline is started yet.

## Progress bar

`components::progress_bar::ProgressBar`, how far something is, styled by `.progress` in
`crates/client/style.css`. It only shows a value.

| Input | Meaning |
|---|---|
| `name` | The accessible name: what the bar is about. It is not shown |
| `value` | A whole number from 0 to 100. A value below 0 shows as 0, and one above 100 as 100 |
| `hidden` | Optional. Not rendered at all |

The filled part is that share of the width, and the bar takes the width of the space it stands in.
The role is `progressbar`, with the value, the minimum 0 and the maximum 100. It takes no keyboard
focus, as it does nothing.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | No | A bar at 0 has a value. With nothing to measure, hide it |
| Loading | No | What holds the bar says that it is loading, and shows it once it has the value |
| Error | No | A bar holds no value that can be wrong: one out of range is limited |
| Disabled | No | A bar does nothing that could be unavailable |
| Read only | No | A bar only shows its value, which the person cannot change |

The mockup has every part and state of the progress bar.

## Person

`components::person::Person`, a round mark with initials and the name beside it, styled by
`.person` in `crates/client/style.css`.

| Input | Meaning |
|---|---|
| `name` | The visible name, which assistive software reads |
| `initials` | The text in the mark. It is hidden from assistive software, so that the name is read once |
| `hidden` | Optional. Not rendered at all |

The name is plain text. A long one wraps beside the mark, which keeps its size; in a table in a
[narrow window](#narrow-windows) it breaks between words only, and the table scrolls. It takes no
keyboard focus, as it does nothing.

| State | Applies | Behaviour, or why not |
|---|---|---|
| Empty | No | The caller always gives it a name and initials. With no person, hide it |
| Loading | No | What holds the person says that it is loading |
| Error | No | It holds no value that can be wrong |
| Disabled | No | It does nothing that could be unavailable |
| Read only | No | It holds no value that could be changed |

The mockup has no name that is longer than its space: how such a name wraps is not compared.

## One implementation of each component

The test `no_component_is_built_outside_the_library`, in `crates/dusk/src/second_component.rs`,
reads the client's `.rs`, `.html` and `.js` files outside `src/components/`. It fails when one of
them builds a component of the library again, and names the file and the line. Run it with:

```sh
cargo test --package dusk second_component
```

It looks for the HTML element of a component, as a tag or as a call that creates one, and for text
such as its role or its class. It reads text, not Rust: a string with such a tag is found too.
Lines that are only a comment are skipped.

To add a later component:

1. Add its file to `crates/client/src/components/` and name it in `mod.rs`.
2. Add one entry to `COMPONENTS` in `crates/dusk/src/second_component.rs`: the name of the file,
   the HTML elements that draw it, and any other text that does. For a component `divider.rs`
   that draws an `hr` element:

   ```rust
   Component {
       module: "divider",
       elements: &["hr"],
       text: &[],
   },
   ```

3. Run the command above. It also fails for a file in `components/` that has no entry.
4. Add its row to [the table of the mockup elements](#the-components-and-the-mockup).

## The gallery

The gallery, at `/gallery`, shows every component in every state that applies, how often each
example button was activated and each example dialog confirmed, what each example searchable
select was used to choose, which entry each example menu last ran and how often, which example tab
is selected, and for each example checkbox, select, text area, date field and file field the value
its caller holds and how often it was told of one. It is for development: it is only
built with the Cargo feature `gallery`, which is off by default. Never release a build that has it.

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
