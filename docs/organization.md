# The organization

A deployment is for one organization. Until it is set up, the Overview of an administrator shows
**Finish setting up your organization**, and **Open** leads to the setup page at `/setup`.

## Set it up

1. **Your organization**: the name, and the domain or domains that colleagues use for work email.
   The domain of the administrator's own address is filled in.
2. **Your team**: so far the administrator alone. **Finish setup** stores the organization.

**Save and leave** keeps what was typed and the step, also when the server restarts. Nothing in a
paused setup counts: there is no organization until Finish setup.

An administrator can open `/setup` again later to change the name or the domains. Such a change
counts from Finish setup too.

A name has 1 to 200 characters. There are 1 to 20 domains, separated by commas, each a domain name
such as `company.example`. A domain in another script is written in its `xn--` form.

## Who may

Reading and changing takes the capability `manage_security`, which only administrators have.
Anyone else who opens `/setup` reads that only administrators can do this. The server asks for the
capability on every request, and a [refusal](refusals.md) is recorded.

## Endpoints

| Request | Does | Body |
|---|---|---|
| `GET /api/organization` | says how far the setup is | none |
| `PUT /api/organization/setup` | keeps a paused setup | `{"name": "…", "domains": "a.example, b.example", "step": 1}` |
| `POST /api/organization` | Finish setup, and every later change | `{"name": "…", "domains": "…"}` |

The server takes a change only from a page of Dusk.

| Status | Meaning |
|---|---|
| 200, 204 | done. `GET` and `PUT` answer with `complete`, `name`, `domains`, `step` and `email` |
| 401, 403, 503 | as for [the protected endpoint](sign-in.md#the-protected-endpoint) |
| 403 | another website asks |
| 403 `{"reason": "not_allowed", …}` | the person lacks the capability |
| 422 `{"reason": …}` | `name_required`, `name_too_long`, `domains_invalid` or `step_unknown`; nothing is stored |

## Tables

`organization` has no row until Finish setup, and then exactly one:

| Column | Type | Holds |
|---|---|---|
| `singleton` | `boolean` | always true: the key that allows one row |
| `name` | `text` | the name |
| `domains` | `text[]` | the email domains, in lower case |
| `completed_by` | `uuid` | `person.id` of who pressed Finish setup the first time |
| `completed_at` | `timestamptz` | when |

`organization_setup` holds a paused setup or change, at most one row, until the next Finish setup:
`name`, `domains`, `step` (1 or 2), `saved_by` (`person.id`) and `saved_at`.

## Security events

Finishing the setup is the [security event](security-events.md) `organization.set_up`, and each
later change of the name or the domains is `organization.changed`.
