# The inventory

Under **Registers**, the inventory lists what the organization needs to protect. Every record has a
kind (system, third party, data or operation), which stays, and:

| Field | Values |
| --- | --- |
| Name | Required, at most 200 characters |
| Description | Optional, at most 10 000 characters |
| Criticality | High, medium, low or not sure |
| Lifecycle | Planned, in use or retired |

Each record also shows who created it and who last changed it, and when (the day in UTC).

Every signed in person with a role sees the inventory. Adding and changing takes the capability
`edit_records`: without it the buttons are not there, and the server [refuses](refusals.md) the
request.

## In the database

All kinds are in the table `inventory_record`. Every record has one row in the
[resource registry](../crates/dusk/src/registry.rs), with its kind as the record type: `system`,
`third_party`, `data` or `operation`.

## The requests

| Request | Takes | Answer |
| --- | --- | --- |
| `GET /api/inventory` | `view` | 200 with the records, oldest first |
| `GET /api/inventory/{id}` | `view` | 200 with the record |
| `POST /api/inventory` | `edit_records` | 201 with the new record |
| `PUT /api/inventory/{id}` | `edit_records` | 200 with the changed record |

`POST` takes JSON such as:

```json
{"kind":"system","name":"Mail server","description":"","criticality":"unknown","lifecycle":"in_use"}
```

`PUT` takes the same without `kind`. `criticality` is `high`, `medium`, `low` or `unknown`, and
`lifecycle` is `planned`, `in_use` or `retired`. A name that is empty or too long, or a description
that is too long, gives 422 with the reason, such as `{"reason":"name_required"}`, and nothing is
stored.
