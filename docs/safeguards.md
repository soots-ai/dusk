# Safeguards

Under **Registers**, the tab **Safeguards** lists what the organization does, or wants to do, to
manage a risk. **Add your own safeguard** adds one. A safeguard has:

| Field | Values |
| --- | --- |
| What do you do (or want to do)? | Required, at most 200 characters |
| Area | Preventive, operational or organisational. It stays as it was added |
| What would show it is in place and works? | Optional, at most 10 000 characters |

The list shows the oldest safeguard first, with its area and how many risks it helps with, 50 at a
time: **Show more** gets the next ones.

Every signed in person with a role sees the safeguards. Adding, changing, linking and unlinking
takes the capability `edit_records`: without it the controls are not there, and the server
[refuses](refusals.md) the request.

## Safeguards and risks

An open [risk](risks.md) has **How it is managed (safeguards)**. There **Link safeguard** links one
of the safeguards, and **Remove link** beside a safeguard takes the link away. Both records stay.
One safeguard can be linked to several risks, and one risk to several safeguards. A linked
safeguard shows as **Not checked yet**: linking it does not say that it is in place or works. That
changes once a [check](checks.md) of the safeguard has its answers.

An open safeguard has **Risks it helps with**. A click on a risk or a safeguard there opens it. Its
window has **Back to** above the record, which returns to the record before, as the browser's Back
does, and says how many steps there are when there is more than one. **Close** closes the window and
shows the list.

A person is told only of the risks and safeguards that they may view: the others are in no list,
no count and no choice.

## Addresses

| Address | Shows |
| --- | --- |
| `/registers?tab=safeguards` | The list |
| `/registers?tab=safeguards&record=<id>` | The list, with the safeguard in the window |
| `/registers/safeguards/<id>` | The safeguard on a page of its own |

A safeguard that does not exist and one that the person may not view give the same message, which
says that it cannot be shown.

## In the database

The safeguards are in the table `safeguard`, and the links in `risk_safeguard`. Every safeguard
has one row in the [resource registry](../crates/dusk/src/registry.rs), with the record type
`safeguard`. Adding, changing, linking and unlinking write a [security event](security-events.md)
in the same transaction, which holds ids and none of the texts.

## The requests

| Request | Takes | Answer |
| --- | --- | --- |
| `GET /api/safeguards` | `view` | 200 with a part of the list |
| `GET /api/safeguards/{id}` | `view` | 200 with the safeguard |
| `POST /api/safeguards` | `edit_records` | 201 with the new safeguard |
| `PUT /api/safeguards/{id}` | `edit_records` | 200 with the changed safeguard |
| `GET /api/safeguards/{id}/risks` | `view` | 200 with the risks it helps with |
| `GET /api/risks/{id}/safeguards` | `view` | 200 with the linked safeguards and the others |
| `PUT /api/risks/{id}/safeguards/{safeguard}` | `edit_records` | 200 with the same: the two are linked |
| `DELETE /api/risks/{id}/safeguards/{safeguard}` | `edit_records` | 200 with the same: they are not |

`GET /api/safeguards` reads the query parameter `from`, the number of safeguards to pass over:

```json
{"items":[{"id":"…","title":"…","area":"preventive","risks":1}],"total":1}
```

`POST` takes JSON such as the following. `area` is `preventive`, `operational` or
`organisational`:

```json
{"title":"…","area":"preventive","criteria":"…"}
```

`PUT` takes the same without `area`. A title that is empty or too long, or a text that is too
long, gives 422 with the reason, such as `{"reason":"title_required"}`, and nothing is stored.

Linking what is linked already, and unlinking what is not, changes nothing and writes no event.
Both answer 404 for a risk or a safeguard that does not exist or that the person may not view.
