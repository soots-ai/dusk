# Risks

Under **Registers**, the tab **Risks** lists what could happen to the organization. A risk has:

| Field | Values |
| --- | --- |
| What could happen? | Required, at most 200 characters |
| How likely? | Not rated, unlikely, possible or likely |
| How bad would it be? | Not rated, minor, serious or severe |
| Why do you think so? | Optional, at most 10 000 characters |

Either rating can stay unknown, and a known one can be made unknown again. No overall rating is
typed or stored.

An open risk shows the [safeguards](safeguards.md) that are linked to it, what their [checks](checks.md)
say, and links more.

Every signed in person with a role sees the risks. Adding and changing takes the capability
`edit_records`: without it the buttons are not there, and the server [refuses](refusals.md) the
request.

## The source of a risk

A supplier (a third party in the [inventory](inventory.md)) has **Add a risk** on its row. A risk
added there keeps that supplier as its source, which the open risk names by what the supplier is
called now. The source cannot be changed. A person who may not see the supplier is not told of it.

## Search and sort

The field above the list searches by a part of what could happen, whatever the letter case. The
headings **Risk**, **Likelihood** and **Impact** sort, either way. Ratings sort by their scale,
with Not rated lowest. Without a sort the oldest risk comes first. The server searches, sorts and
counts, over the risks that the person may view and no others. The page gets 50 risks at a time:
**Show more** gets the next ones.

## Addresses

| Address | Shows |
| --- | --- |
| `/registers?tab=risks` | The list |
| `/registers?tab=risks&record=<id>` | The list, with the risk in the window |
| `/registers/risks/<id>` | The risk on a page of its own |

A risk that does not exist and one that the person may not view give the same message, which says
that it cannot be shown.

## In the database

The risks are in the table `risk`. Every risk has one row in the
[resource registry](../crates/dusk/src/registry.rs), with the record type `risk`. Adding and
changing one writes a [security event](security-events.md) in the same transaction, which holds
the risk's id and none of its texts.

## Management decisions

The team can recommend, and management decides what to do about a risk. An open risk says where
this stands under **Treatment**.

While nobody has decided, **Ask management to decide** sends a question about the risk to one
person. The question is filled in already and can be changed. Only active people who can decide
can be asked. The risk then shows **Waiting for management** and the question, which opens the
request: what was asked, who asked whom and when.

In the request, a person with `accept_risk` records the decision: **Reduce the risk**, **Accept it
for now**, **Share or transfer it** or **Avoid it**, with the reason. That need not be the person
who was asked, so a request does not get stuck. The risk then shows the treatment, the reason, who
decided and when.

A risk is asked about once: it has one open request at most, and a decision stands. Accepting a
risk writes the [security event](security-events.md) `risk.accepted` in the same transaction,
which holds the risk's id and none of the texts.

Asking takes the capability `ask_management` and recording takes `accept_risk`. Every request to
management has one row in the [resource registry](../crates/dusk/src/registry.rs), with the record
type `risk_decision`, and is kept in the table `risk_decision`.

## The requests

| Request | Takes | Answer |
| --- | --- | --- |
| `GET /api/risks` | `view` | 200 with a part of the list |
| `GET /api/risks/{id}` | `view` | 200 with the risk |
| `POST /api/risks` | `edit_records` | 201 with the new risk |
| `PUT /api/risks/{id}` | `edit_records` | 200 with the changed risk |
| `GET /api/risks/{id}/decision` | `view` | 200 with where the treatment stands |
| `POST /api/risks/{id}/decision` | `ask_management` | 201 with where it stands then |
| `GET /api/decisions/people` | `ask_management` | 200 with who can be asked |
| `POST /api/decisions/{id}` | `accept_risk` | 200 with where the risk stands then |

`GET /api/risks` reads these query parameters, each of which can be left out: `search`, `sort`
(`title`, `likelihood` or `impact`), `order` (`asc` or `desc`) and `from`, the number of risks to
pass over. Anything else in one of them gives 400. The answer holds at most 50 risks:

```json
{"items":[…],"matched":2,"total":4}
```

`POST` and `PUT` take JSON such as the following. `likelihood` is `unknown`, `unlikely`,
`possible` or `likely`, and `impact` is `unknown`, `minor`, `serious` or `severe`:

```json
{"title":"…","description":"…","likelihood":"possible","impact":"unknown"}
```

`POST` can also take `source`, the id of a supplier. One that does not exist and one that the
person may not view give the same 422.

`POST /api/risks/{id}/decision` takes `{"question":"…","to":"<person id>"}`, with a question of at
most 1000 characters. A risk that was asked about already gives 409, and a person who cannot decide
gives 422. `POST /api/decisions/{id}`, with the id of the request, takes
`{"outcome":"accept","why":"…"}`: `outcome` is `reduce`, `accept`, `share` or `avoid`, and `why` is
required, at most 10 000 characters. A request that was decided already gives 409.
