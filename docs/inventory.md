# The inventory

Under **Registers**, the tab **Inventory** lists what the organization needs to protect. The row of a
third party has **Add a risk**, which adds a [risk](risks.md) from it. Every record has a
kind (system, third party, data or operation), which stays, and:

| Field | Values |
| --- | --- |
| Name | Required, at most 200 characters |
| Description | Optional, at most 10 000 characters |
| Criticality | High, medium, low or not sure |
| Lifecycle | Planned, in use or retired |

Each record also shows who created it and who last changed it, and when (the day in UTC).

## Confirm that a record is still correct

The list and an open record say when a record was **Last confirmed**, or **Never**. An open record
also says by whom, by the name they were invited with, or else by email address. **Confirm** keeps
today (the day in UTC) and the person, and changes nothing else: not who last changed the record
or when. Changing a record does not confirm it, and keeps its confirmation.

Confirming takes the capability `confirm_record`, which owners and administrators have.

Every signed in person with a role sees the inventory. Adding and changing takes the capability
`edit_records`: without it the buttons are not there, and the server [refuses](refusals.md) the
request.

## Search, filter and sort

The field above the list searches by a part of the name, whatever the letter case. **Filters** has
**Type**, **Criticality** and **Last confirmed**, and the heading **Name** sorts by name, either way. Without it the
oldest record comes first. The server searches, filters, sorts and counts, over the records that
the person may view and no others.

**Last confirmed** can be set to **Not in the last 12 months**. That shows the records never
confirmed, and those last confirmed before the same day 12 months ago: a record confirmed on that
day itself is not shown.

The page gets 50 records at a time: **Show more** gets the next
ones. After a record is added or changed, the list is asked for again, from its first records.

**Save for next time** keeps the search, the filters and the sort for the person who saves, and for
no one else: the list opens like that for them, in any browser. **Clear**, and **Show everything**,
show all records again and remove what was saved.
When what was saved cannot be loaded, the page says so and offers **Try again**.

## Open a record

A click on a row, or on the name in it, opens the record in a side window over the list. The
window shows what the record is first, with its owner, and has **Open full page**. The open record
is part of the address, so a reload, the browser's Back and a shared link work:

| Address | Shows |
| --- | --- |
| `/registers?record=<id>` | The list, with the record in the window |
| `/registers/inventory/<id>` | The record on a page of its own |

A record that does not exist and one that the person may not view give the same message, which
says that it cannot be shown.

## In the database

All kinds are in the table `inventory_record`. Every record has one row in the
[resource registry](../crates/dusk/src/registry.rs), with its kind as the record type: `system`,
`third_party`, `data` or `operation`.

## The requests

| Request | Takes | Answer |
| --- | --- | --- |
| `GET /api/inventory` | `view` | 200 with a part of the list |
| `GET /api/inventory/{id}` | `view` | 200 with the record |
| `POST /api/inventory` | `edit_records` | 201 with the new record |
| `PUT /api/inventory/{id}` | `edit_records` | 200 with the changed record |
| `POST /api/inventory/{id}/confirm` | `confirm_record` | 200 with the confirmed record |
| `GET /api/inventory/saved-view` | `view` | 200 with the person's saved view, or `null` |
| `PUT /api/inventory/saved-view` | `view` | 200 with the view, which is now saved |
| `DELETE /api/inventory/saved-view` | `view` | 200 with `null`: nothing is saved |

`GET /api/inventory` reads these query parameters, each of which can be left out: `search`, `type`
(`system`, `third_party`, `data` or `operation`), `criticality`, `confirmed`
(`overdue`: not in the last 12 months), `order` (`asc` or `desc`, by name) and `from`, the
number of records to pass over. Anything else in one of them gives 400. The
answer holds at most 50 records:

```json
{"items":[…],"matched":120,"total":500}
```

`total` counts the records, and `matched` those that the search and the filters leave. `matched`
is left out when there are none.

A saved view is JSON such as:

```json
{"search":"","type":"system","criticality":null,"confirmed":null,"order":"desc"}
```

A record in an answer has `last_confirmed`, a day as `YYYY-MM-DD`, and `confirmed_by`. Both are
`null` for a record that was never confirmed. `POST /api/inventory/{id}/confirm` takes no body.

`POST /api/inventory` takes JSON such as:

```json
{"kind":"system","name":"Mail server","description":"","criticality":"unknown","lifecycle":"in_use"}
```

`PUT` takes the same without `kind`. `criticality` is `high`, `medium`, `low` or `unknown`, and
`lifecycle` is `planned`, `in_use` or `retired`. A name that is empty or too long, or a description
that is too long, gives 422 with the reason, such as `{"reason":"name_required"}`, and nothing is
stored.
