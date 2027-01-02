# Tasks

Under **Tasks**, the organization keeps who does what by when. **Mine**, **Team** (every task) and
**Unassigned** split the list. Done and cancelled tasks are shown with **Show completed**.

| Field | Values |
| --- | --- |
| What needs doing | Required, at most 200 characters |
| Who does it | Unassigned, or an active person whose role can change records |
| Due | A day, or none |
| Kind | Investigate, fix, review, exercise, evidence request, procedure or improvement |

A task is open, blocked, done or cancelled. A blocked task says what is in the way (at most 500
characters), and the **Overview** shows it under **Needs attention**. A note is at most 10 000
characters and shows who wrote it and when.

A task can be created from a [finding](findings.md). Its **About** then names that finding and opens
it. A task that follows up nothing says **Nothing linked** there.

## Who can do what

| | Takes |
| --- | --- |
| See tasks and their notes | the capability `view` |
| Add a task, take an unassigned one, add a note | the capability `edit_records` |
| Change the status of a task | being its owner with `edit_records`, or an administrator |

An unassigned task has no owner, so only an administrator changes its status until someone takes
it. Whose status it is to change is a policy beside [the table of roles](sign-in.md), under the
action `change_task_status`. The server [refuses](refusals.md) what a person may not do.

## In the database

Tasks are in the table `task`, their notes in `task_note`. Every task has one row in the
[resource registry](../crates/dusk/src/registry.rs), with the record type `task` and its owner.
While it has none, the owner there is the nil UUID, which is no person's.

## The requests

| Request | Answer |
| --- | --- |
| `GET /api/tasks` | 200 with the tasks, oldest first |
| `GET /api/tasks/owners` | 200 with who a task can be for |
| `POST /api/tasks` | 201 with the new task |
| `GET /api/tasks/{id}` | 200 with the task and its notes |
| `POST /api/tasks/{id}/take` | 200 with the task, or 409 when it has an owner |
| `PUT /api/tasks/{id}/status` | 200 with the task |
| `POST /api/tasks/{id}/notes` | 201 with the task |

The bodies are JSON:

```json
{"title":"Review the exclusions","kind":"review","owner":null,"due":"2027-01-31"}
```

for a new task, `{}` to take one, `{"status":"blocked","blocker":"Waiting for the supplier"}` for
the status and `{"text":"Called them today"}` for a note. A text that is missing or too long gives
422 with the reason, such as `{"reason":"blocker_required"}`, and nothing is stored.
