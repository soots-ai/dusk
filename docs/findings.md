# Findings

Under **Registers**, the tab **Findings** lists what fell short. A finding comes from a
[check](checks.md): saving a result that is **Not in place** or **Weak** makes one. No other result
does, and no finding is added by hand. Checks that fell short before Dusk had findings have theirs
too.

| Result of the check | Name of the finding | Severity |
| --- | --- | --- |
| Not in place | Not in place: *safeguard* | High |
| Weak | Weak: *safeguard* | Medium |

A finding shows what it affects (the safeguard, and where it is applied) and the check it was found
in. The check links to its finding.

## Follow up

1. **Create a task** asks what a new [task](tasks.md) asks, and links the task to the finding. A
   finding has one task at most. The task names the finding under **About**.
2. Once the task is **Done**, **Close the finding** closes it. Without a task, or with a task that
   is open, blocked or cancelled, it cannot be closed.

A closed finding stays closed, also when its task is opened again.

## The list

The list shows the oldest finding first, 50 at a time: **Show more** gets the next ones. The field
above it searches by a part of the safeguard's name, whatever the letter case. **Filters** narrows
the list by state and by severity. The server searches, filters and counts, over the findings that
the person may view and no others.

## Who may do what

Every signed in person with a role sees the findings. Creating the task and closing a finding take
the capability `edit_records`: without it the buttons are not there, and the server
[refuses](refusals.md) the request.

A finding is listed, counted and opened only for a person who may view the finding, its check and
its safeguard. A place or a task that the person may not view is not named.

## Addresses

| Address | Shows |
| --- | --- |
| `/registers?tab=findings` | The list |
| `/registers?tab=findings&record=<id>` | The list, with the finding in the window |
| `/registers/findings/<id>` | The finding on a page of its own |

## In the database

The findings are in the table `finding`. Every finding has one row in the
[resource registry](../crates/dusk/src/registry.rs), with the record type `finding`. It is written
in the same transaction as the result of its check.

## The requests

| Request | Takes | Answer |
| --- | --- | --- |
| `GET /api/findings` | `view` | 200 with a part of the list |
| `GET /api/findings/{id}` | `view` | 200 with the finding |
| `POST /api/findings/{id}/task` | `edit_records` | 201 with the finding, or 409 when it has a task already |
| `POST /api/findings/{id}/close` | `edit_records` | 200 with the finding, or 409 while its task is not done |

`GET /api/findings` reads these query parameters, each of which can be left out: `search`, `state`
(`open` or `closed`), `severity` (`high`, `medium` or `low`) and `from`, the number of findings to
pass over.

The request for the task takes the same JSON as a [new task](tasks.md#the-requests), and the
request to close takes `{}`. A 409 says why, such as `{"reason":"task_not_done"}` or
`{"reason":"task_exists"}`.
