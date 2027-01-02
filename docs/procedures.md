# Procedures

A procedure is a piece of work that is started from an installed
[procedure pack](procedure-packs.md).

## Start a procedure

It takes the capability `edit_records`: a member, an owner or an administrator can start one, a
viewer cannot. Press **Start** at the pack on **Procedures**, or **Start a preparedness baseline**
on the **Overview** or **Reports**.

1. **A few answers.** The questions of the pack. Every one needs an answer, and **Not sure** is
   one.
2. **Review.** The answers, the name of the procedure and, if wanted, its sponsor: a person who
   can change records. Nothing is created until **Create the procedure** is pressed.

What is filled in is saved on the server as you go, for each person separately. **Save and leave**
goes to the Overview, and the start then goes on where it was. Saved answers are no procedure,
record or security event.

The person who creates a procedure is its owner. The procedure keeps the answers, the version of
the pack it started from and that version's phases and work packages. It has its own address,
`/procedures/<id>`, and everyone who may view it can open that.

The questions, phases and work packages are those of the pack that ships with the server, and the
version that the procedure keeps is the version of that pack. After a server update it can be newer
than the version shown as installed.

A pack says [how many procedures](procedure-packs.md#packtoml) from it can be active at once. The
bundled pack allows one. Every procedure is active: none can be archived yet.

Creating a procedure is a [security event](security-events.md). When that cannot be written,
nothing is created.

## Addresses

| Address | Takes | Answers |
| --- | --- | --- |
| `GET /api/procedures` | `view` | 200 with the procedures and the installed packs |
| `GET /api/procedures/{id}` | `view` | 200 with the procedure, or 404 |
| `GET /api/procedures/start/{pack}` | `edit_records` | 200 with the questions and what the person saved |
| `PUT /api/procedures/start/{pack}` | `edit_records` | 204: saves `{"step", "answers", "name", "sponsor"}` |
| `POST /api/procedures` | `edit_records` | 201 with the `id`, from `{"pack", "answers", "name", "sponsor"}` |

`answers` holds the chosen answer by the id of each question, and `sponsor` is the id of a person
or null. A request is refused with:

| Answer | When |
| --- | --- |
| 403 `{"reason": "not_allowed", "who": […]}` | the person may not [do it](refusals.md) |
| 404 | the pack is not installed |
| 409 `{"reason": "already_active"}` | no other procedure from the pack can be active |
| 422 `{"reason": …}` | `unanswered`, `unknown_answer`, `unknown_step`, `sponsor_unknown`, `name_required`, `name_too_long` or `unreadable_text` |

## What a pack needs

A start asks the questions of the pack's `intake.toml`, in that order. Only questions with the
answer `choice` can be asked so far: from a pack with another one, nothing can be started.
