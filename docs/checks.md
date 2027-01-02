# Checks

Under **Registers**, the tab **Checks** says whether [safeguards](safeguards.md) are in place and
work. A check is one safeguard applied to one place, and what a person found when they looked.

## Apply a safeguard

**Apply a safeguard** asks for the safeguard and for **Where does it apply?**: the whole
organisation, or one record of the [inventory](inventory.md). The new check shows as **Not checked
yet** and **In progress**. Applying a safeguard does not say that it works.

## Check it

**Check this safeguard** on an open check asks two questions, which both start at **Unknown**, and
why:

| Question | Answers |
| --- | --- |
| Is it in place? | Unknown, not in place, partly in place, in place, not applicable |
| Does it work? | Unknown, untested, ineffective, partly effective, effective |
| Why this answer? | At most 10 000 characters. Required for not applicable, otherwise optional |

The person and the day, in UTC, are kept. The check is then **Complete** and cannot be changed. To
check again, apply the safeguard again.

## The result

The first line of this table that fits gives the result:

| Is it in place? | Does it work? | Result |
| --- | --- | --- |
| not applicable | any | Not applicable |
| unknown | unknown | Unknown |
| not in place | any | Not in place |
| partly in place | any | Weak |
| any | ineffective or partly effective | Weak |
| in place | effective | In place and works |
| in place | unknown or untested | In place, not proven |
| unknown | untested or effective | Unknown |

## Findings

A result that is **Not in place** or **Weak** makes a [finding](findings.md), which the check then
links to.

## On a risk

A [risk](risks.md) shows beside each linked safeguard **Not checked yet**, until a check of that
safeguard has its answers. Then it shows the result of the latest check of each place, with the
place. A check that still waits for its answers changes nothing there.

## The list

The list shows the oldest check first, 50 at a time: **Show more** gets the next ones. The field
above it searches by a part of the safeguard's name, whatever the letter case. **Filters** narrows
the list by result and by state. The server searches, filters and counts, over the checks that the
person may view and no others.

## Who may do what

Every signed in person with a role sees the checks. Applying and checking take the capability
`edit_records`: without it the buttons are not there, and the server [refuses](refusals.md) the
request.

A check is listed and counted only for a person who may view both the check and its safeguard. A
place that the person may not view is not named.

## Addresses

| Address | Shows |
| --- | --- |
| `/registers?tab=checks` | The list |
| `/registers?tab=checks&record=<id>` | The list, with the check in the window |
| `/registers/checks/<id>` | The check on a page of its own |

## In the database

The checks are in the table `safeguard_check`. Every check has one row in the
[resource registry](../crates/dusk/src/registry.rs), with the record type `check`. Applying and
checking write a [security event](security-events.md) in the same transaction, which holds ids and
none of the texts.

## The requests

| Request | Takes | Answer |
| --- | --- | --- |
| `GET /api/checks` | `view` | 200 with a part of the list |
| `GET /api/checks/{id}` | `view` | 200 with the check |
| `GET /api/checks/choices` | `edit_records` | 200 with the safeguards and places to choose from |
| `POST /api/checks` | `edit_records` | 201 with the new check |
| `PUT /api/checks/{id}/result` | `edit_records` | 200 with the checked check, 409 when it has its answers already |

`GET /api/checks` reads these query parameters, each of which can be left out: `search`, `result`
(`effective`, `unproven`, `weak`, `missing`, `unknown`, `inapplicable` or `unchecked`),
`state` (`complete` or `open`) and `from`, the number of checks to pass over.

`POST` takes JSON such as the following. Without `place` the safeguard applies to the whole
organisation:

```json
{"safeguard":"<id>","place":"<id>"}
```

A safeguard or a place that does not exist, or that the person may not view, gives 422.

`PUT` takes JSON such as the following. `in_place` is `unknown`, `missing` (not in place),
`partial`, `present` (in place) or `inapplicable`, and `works` is `unknown`, `untested`,
`ineffective`, `partial` or `effective`:

```json
{"in_place":"present","works":"untested","why":"…"}
```
