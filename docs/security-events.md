# Security events

Dusk writes each security event once to a chain without gaps, in which each hash covers the one
before. So a change or a removal shows when the hashes are computed again.

## What is recorded

| Action key | When | Acting person | Payload |
|---|---|---|---|
| `invitation.sent` | `dusk invite` makes an invitation or renews it with a new link | none: nobody is signed in on the host's console | `{"account":"<the account at the identity provider>"}` |
| `person.signed_in` | a sign in gives a session | the person who signed in | `{}` |
| `chain.checked` | a person [checks the chain](#checking-the-chain) | the person who asked | what it found: `{"result":"verified","events":<count>}`, or `{"result":"changed","sequence":<number>}`, or the same with `"gap"` |
| the capability's key, such as `invite_person` | the server [refuses](refusals.md) an action for lack of that capability | the person who asked | `{"outcome":"denied"}` |

The event is written in the same transaction as what it records. When it cannot be written, the
invitation or the session is not made either. A refusal is different: when its event cannot be
written, the action stays refused and the log gets an error line.

A payload holds no secret, link, token, key or email address. Rows cannot be erased.

## The list

A person with `read_security_events` reads the events in **Settings**, **Security events**, at
`/settings/events`. The list only reads: nothing in it changes or removes an event. Anyone else
sees that the list is not available for their role.

| Column | Shows |
|---|---|
| When | `occurred_at` in UTC, as `YYYY-MM-DD HH:MM`. The filters take these days |
| Who | the email address of the acting person, or that it was the server's console |
| Action | the action in words. Every [refusal](refusals.md) is **Action denied** |
| Detail | the values of the payload, without `outcome` of a refusal. A refusal starts with what was refused, and an invitation's `account` shows as the invited email address |
| Hash | the first 8 hexadecimal digits of `hash` |

The newest event is first. **Save for next time** keeps the search and the filters of the signed
in person in that browser, and **Clear** forgets them. A short message confirms each, or says that
the browser did not do it.

### The list endpoint

`GET /api/security-events` is what the page asks. Every parameter may be left out:

| Parameter | Takes |
|---|---|
| `search` | a text that the row holds, in any letter case. Every character counts as itself |
| `person` | the email address of the acting person |
| `action` | an action key, or `denied` for the refusals |
| `from`, `to` | the first and the last day, as `YYYY-MM-DD`, both included |
| `sort` | `when`, `who`, `action`, `detail` or `hash` |
| `order` | `asc` or `desc`. Without `sort` and `order` the newest is first |
| `lang` | `en` (the default) or `nl`: the words that `search` and `sort` go by |

| Status | Meaning |
|---|---|
| 200 | `{"events": […], "total": …, "people": […], "actions": […]}`: the events asked for, how many there are in all, and what they can be filtered by |
| 400 | a parameter cannot be used |
| 401, 403, 503 | as for [the protected endpoint](sign-in.md#the-protected-endpoint) |
| 403 `{"reason": "not_allowed", …}` | the person lacks the capability. The refusal is recorded |

## Checking the chain

On the same page, **Verify the chain** recomputes every hash of the chain and checks that no number
is missing. It shows either how many events the chain has, or the first number that fails and how:

| Kind | Means |
|---|---|
| changed | the event or its payload is not what was written, or its link to the event before does not fit |
| gap | there is no event with that number |

The check only reads, apart from recording itself as one event afterwards, which the next check
counts. Events written while it runs are not part of it. It cannot see a chain whose later hashes
were all made to fit again, or whose newest events were removed: see [The hashes](#the-hashes).

The page asks `POST /api/security-events/verify`, with no body. The server takes it only from a page
of Dusk:

| Status | Meaning |
|---|---|
| 200 | `{"verified":<count>}`, or `{"changed":<number>}` or `{"gap":<number>}` |
| 401, 403, 503 | as for [the protected endpoint](sign-in.md#the-protected-endpoint) |
| 403 | another website asks |
| 403 `{"reason": "not_allowed", …}` | the person lacks `read_security_events`. The refusal is recorded |

## Tables

`security_event` has one row for each event:

| Column | Type | Holds |
|---|---|---|
| `sequence` | `bigint` | 1 for the first event, then each next number, without a gap |
| `occurred_at` | `timestamptz` | when it was written, to the microsecond |
| `actor_id` | `uuid` | the acting person (`person.id`), or empty |
| `initiator_id` | `uuid` | the person who started it, only when that is not the acting person |
| `action` | `text` | the action key |
| `policy_version` | `text` | the version of the authorization policies of the server that wrote it |
| `payload_hash` | `bytea` | the hash of the payload |
| `previous_hash` | `bytea` | the `hash` of the event one number lower; 32 zero bytes for number 1 |
| `hash` | `bytea` | the hash of this event |

`security_event_payload` has the payload of each event:

| Column | Type | Holds |
|---|---|---|
| `sequence` | `bigint` | the number of its event |
| `content` | `text` | the payload, as JSON |

## The hashes

Both are SHA-256, kept as 32 bytes.

`payload_hash` is the hash of the bytes of `content` in UTF-8, exactly as stored.

`hash` is the hash of these eight fields, one after the other. Every column but `hash` is in it:

1. `sequence`, as decimal digits
2. `occurred_at`, as the microseconds since 1970-01-01 00:00:00 UTC, in decimal digits
3. `actor_id`, as 36 characters: lower case hexadecimal digits with hyphens
4. `initiator_id`, in the same way
5. `action`, in UTF-8
6. `policy_version`, in UTF-8
7. `payload_hash`, its 32 bytes
8. `previous_hash`, its 32 bytes

Each field is its length in bytes, as an unsigned 32 bit number with the most significant byte
first, and then the bytes. An empty (`NULL`) column is the four bytes `FF FF FF FF` and nothing
after them.

The chain is whole when the numbers are 1, 2, 3 and so on, each `hash` and `payload_hash` is what
the row gives, and each `previous_hash` is the `hash` of the event before. Removing the newest
events leaves a shorter chain that is still whole: to notice that, compare with a number and hash
that were kept elsewhere.

This query gives each event as the fields above, in hexadecimal where they are bytes:

```sh
docker exec dusk psql -c "SELECT sequence, (extract(epoch FROM occurred_at) * 1000000)::bigint AS microseconds, actor_id, initiator_id, action, policy_version, encode(payload_hash, 'hex'), encode(previous_hash, 'hex'), encode(hash, 'hex'), content FROM security_event JOIN security_event_payload USING (sequence) ORDER BY sequence"
```

## The application database role

The role is `dusk_app`. On these two tables it may only `SELECT` and `INSERT`: the database refuses
an `UPDATE`, `DELETE` or `TRUNCATE` from it. It reads and changes all other tables, except that it
only reads which [migrations](migrations.md) are applied. It owns no table.

The server and `dusk invite` sign in as the owner of the database, which in the image is
`postgres`, and work as `dusk_app` from the start of each session (the start up option
`role=dusk_app`). Only the migrations and the look at which of them are applied run as the owner.
So `dusk_app` keeps the program from changing an event by mistake. It does not stop someone who can
run statements of their choice on such a connection (`SET ROLE`), or who is the owner: the chain is
what shows their changes.

The migration creates the role. With `--database`, its user must therefore own the database and be
allowed to create roles.

## The writing function

`security_events::write` in `crates/dusk/src/security_events.rs` adds an event, in the transaction
it is given. It takes a database lock until that transaction ends, so that writers at the same time
get one number after the other. The transaction must be `READ COMMITTED`, which is the default.
