# Security events

Dusk writes each security event once to a chain without gaps, in which each hash covers the one
before. So a change or a removal shows when the hashes are computed again.

## What is recorded

| Action key | When | Acting person | Payload |
|---|---|---|---|
| `invitation.sent` | a person [invites someone](invitations.md), or `dusk invite` makes a link | the person who asked; none for `dusk invite`: nobody is signed in on the host's console | `{"invitation":"<id>","role":"<role>"}` from the settings; `{"invitation":"<id>"}` from `dusk invite` for such an invitation; `{"account":"<the account at the identity provider>"}` for the first administrator |
| `invitation.resent` | a person sends an expired invitation again | the person who asked | `{"invitation":"<id>","role":"<role>"}` |
| `invitation.removed` | a person removes an invited person | the person who asked | `{"invitation":"<id>"}` |
| `invitation.accepted` | an invited person [joins](sign-in.md#joining) | the person who joined | `{"invitation":"<id>","role":"<role>"}` |
| `role.changed` | an administrator [changes a person's role](sign-in.md#change-a-role) | the person who asked | `{"person":"<id>","old":"member","new":"viewer"}`; `old` is `null` for a person who had no role |
| `person.suspended` | an administrator [suspends a person](sign-in.md#suspend-a-person) | the person who asked | `{"person":"<id>"}` |
| `person.restored` | an administrator restores a suspended person | the person who asked | `{"person":"<id>"}` |
| `person.removed` | an administrator [removes a person](sign-in.md#remove-a-person) | the person who asked | `{"person":"<id>"}` |
| `items.reassigned` | with that removal, when the person owned items | the person who asked | `{"person":"<the removed person>","to":"<who takes over>"}` |
| `person.signed_in` | a sign in gives a session | the person who signed in | `{}` |
| `account.recovery` | [`dusk recover`](image.md#recover-an-administrator) is run | none: nobody is signed in on the host's console | `{"outcome":"<outcome>","person":"<id>"}`, see below |
| `chain.checked` | a person [checks the chain](#checking-the-chain) | the person who asked | what it found: `{"result":"verified","events":<count>}`, or `{"result":"changed","sequence":<number>}`, or the same with `"gap"` |
| `checkpoint.exported` | a person [exports a checkpoint](#checkpoints) | the person who asked | `{}` |
| `default_language.changed` | a person chooses the organization's [default language](languages.md#the-organizations-default-language) | the person who asked | `{"language":"en"}` or `{"language":"nl"}` |
| `organization.set_up` | the [organization](organization.md) is set up | the person who finished it | `{"name":"<name>","domains":"<domain>, <domain>"}` |
| `organization.changed` | a later change of the organization's name or domains | the person who made it | as above, the new values |
| `invitation_limit.turned_off` | [invitations are no longer limited](invitations.md#limit-to-the-organizations-domains) to the organization's domains | the person who switched it | `{}` |
| `invitation_limit.turned_on` | invitations are limited to the domains again | the person who switched it | `{}` |
| `mfa_requirement.changed` | [MFA is turned off or on](sign-in.md#turn-mfa-off-and-on) | the person who switched it | `{"old":"on","new":"off"}`, or the other way |
| `confirmation_strength.changed` | the [confirmation strength](sign-in.md#confirmation-strength) is changed | the person who changed it | `{"old":"standard","new":"strict"}`, or the other way |
| `session_length.changed` | the [maximum session length](sign-in.md#maximum-session-length) is changed | the person who changed it | `{"old":12,"new":8}`, in hours |
| `risk.added` | a [risk](risks.md) is added | the person who added it | `{"risk":"<id>"}` |
| `risk.changed` | a risk is changed | the person who changed it | `{"risk":"<id>"}` |
| `safeguard.added` | a [safeguard](safeguards.md) is added | the person who added it | `{"safeguard":"<id>"}` |
| `safeguard.changed` | a safeguard is changed | the person who changed it | `{"safeguard":"<id>"}` |
| `safeguard.linked` | a safeguard is linked to a risk | the person who linked them | `{"risk":"<id>","safeguard":"<id>"}` |
| `safeguard.unlinked` | that link is removed | the person who removed it | `{"risk":"<id>","safeguard":"<id>"}` |
| `pack.installed` | a person [installs a procedure pack](procedure-packs.md#install-a-bundled-pack) | the person who installed it | `{"name":"<name of the pack>","version":"<version>"}` |
| `check.applied` | a safeguard is [applied](checks.md) | the person who applied it | `{"check":"<id>","safeguard":"<id>"}` |
| `check.assessed` | what a check found is saved | the person who checked | `{"check":"<id>","safeguard":"<id>"}` |
| the capability's key, such as `invite_person` | the server [refuses](refusals.md) an action for lack of that capability | the person who asked | `{"outcome":"denied"}` |

For `account.recovery` the outcome is `refused` when the run changed nothing. A run that goes
ahead writes `started` before it removes anything, and then `done`, or `failed` when it could not
finish. `person` is the ID of the active person with the address, and left out when there is none.
When `started` cannot be written, nothing is removed.

The other events are written in the same transaction as what they record. When one cannot be
written, the change or the session is not made either. A refusal is different: when its event cannot be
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
| Detail | the values of the payload, without `outcome` of a refusal. A refusal starts with what was refused, an invitation's `invitation` or `account` shows as the invited email address, a changed setting as `old → new`, a suspended, restored or removed person as their email address, a hand over of items as the email address of the removed person `→` that of who takes over, and a changed role as the person's email address and `old → new`, with `–` for no role |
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
were all made to fit again, or whose newest events were removed: a [checkpoint](#checkpoints)
shows those.

The page asks `POST /api/security-events/verify`, with no body. The server takes it only from a page
of Dusk:

| Status | Meaning |
|---|---|
| 200 | `{"verified":<count>}`, or `{"changed":<number>}` or `{"gap":<number>}` |
| 401, 403, 503 | as for [the protected endpoint](sign-in.md#the-protected-endpoint) |
| 403 | another website asks |
| 403 `{"reason": "not_allowed", …}` | the person lacks `read_security_events`. The refusal is recorded |

## Checkpoints

A checkpoint is the number and the hash of the newest event at one moment. Keep the file outside
the database, where who can change the database cannot change it. It shows later that the events
up to that number were removed or written again.

On the same page, **Export a checkpoint** downloads it as `dusk-checkpoint-<sequence>.json`:

```json
{
  "sequence": 41,
  "hash": "<64 hexadecimal digits>",
  "time": "2027-01-31T12:00:00.123456Z",
  "exported_by": "<the id of the person>"
}
```

| Field | Holds |
|---|---|
| `sequence` | the number of the newest event before the export, or 0 when there was none |
| `hash` | the `hash` of that event, in lower case hexadecimal digits, or 64 zeros for number 0 |
| `time` | when it was exported, in UTC, to the microsecond |
| `exported_by` | `person.id` of who exported it |

Each export is kept in the table `checkpoint` and adds one event, `checkpoint.exported`, after the
event that the file names: all of it or nothing.

### Check a checkpoint with Dusk

`dusk verify <file>` recomputes the chain up to the number of the file and compares the hash. Give
it the settings of the server (`--listen`, `--identity-provider` and `--database`, when the server
has them). In the image, copy the file into the container first:

```sh
docker cp dusk-checkpoint-41.json dusk:/tmp/checkpoint.json
docker exec dusk dusk verify /tmp/checkpoint.json
```

| Exit code | Means |
|---|---|
| 0 | the chain reaches the checkpoint: every event up to its number is whole, and the last of them has its hash |
| 1 | the chain does not match the checkpoint, and the line says what differs |
| 2 | it could not be checked: the file or the database cannot be used |

### Check a checkpoint without Dusk

This takes the checkpoint file, `psql` and `python3`. First get the events, one JSON list on each
line (with another database, run `psql` against it instead):

```sh
docker exec dusk psql -At -c "SELECT json_build_array(sequence::text, trunc(extract(epoch FROM occurred_at) * 1000000)::text, actor_id, initiator_id, action, policy_version, encode(payload_hash, 'hex'), encode(previous_hash, 'hex'), encode(hash, 'hex'), content) FROM security_event FULL JOIN security_event_payload USING (sequence) ORDER BY sequence" > events.jsonl
```

Save this as `check.py` and run `python3 check.py dusk-checkpoint-41.json events.jsonl`. It does
what [The hashes](#the-hashes) says:

```python
import hashlib, json, sys

with open(sys.argv[1], encoding="utf-8") as file:
    checkpoint = json.load(file)
number, previous = 0, bytes(32)
with open(sys.argv[2], encoding="utf-8") as file:
    for line in file:
        if number == checkpoint["sequence"]:
            break
        *columns, content = json.loads(line)
        fields = [None if c is None else c.encode() for c in columns[:6]]
        fields += [None if c is None else bytes.fromhex(c) for c in columns[6:8]]
        data = b"".join(
            b"\xff" * 4 if f is None else len(f).to_bytes(4, "big") + f for f in fields
        )
        digest = hashlib.sha256(data).digest()
        if (
            columns[0] != str(number + 1)
            or content is None
            or hashlib.sha256(content.encode()).hexdigest() != columns[6]
            or columns[7] != previous.hex()
            or columns[8] != digest.hex()
        ):
            break
        number, previous = number + 1, digest
if number == checkpoint["sequence"] and previous.hex() == checkpoint["hash"]:
    print(f"The chain reaches the checkpoint at event {number}.")
else:
    sys.exit(f"The chain does not match the checkpoint at event {checkpoint['sequence']}.")
```

### The export endpoint

The page asks `POST /api/security-events/checkpoint`, with no body. The server takes it only from
a page of Dusk:

| Status | Meaning |
|---|---|
| 200 | the checkpoint, with the fields of the file |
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

`checkpoint` has one row for each exported checkpoint:

| Column | Type | Holds |
|---|---|---|
| `id` | `uuid` | the row's own key |
| `sequence` | `bigint` | the `sequence` of the file |
| `hash` | `bytea` | the `hash` of the file, as 32 bytes |
| `exported_at` | `timestamptz` | the `time` of the file |
| `exported_by` | `uuid` | the `exported_by` of the file |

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
that were kept elsewhere, as in a [checkpoint](#checkpoints).

This query gives each event as the fields above, in hexadecimal where they are bytes:

```sh
docker exec dusk psql -c "SELECT sequence, (extract(epoch FROM occurred_at) * 1000000)::bigint AS microseconds, actor_id, initiator_id, action, policy_version, encode(payload_hash, 'hex'), encode(previous_hash, 'hex'), encode(hash, 'hex'), content FROM security_event JOIN security_event_payload USING (sequence) ORDER BY sequence"
```

## The application database role

The role is `dusk_app`. On these three tables it may only `SELECT` and `INSERT`: the database refuses
an `UPDATE`, `DELETE` or `TRUNCATE` from it. It reads and changes all other tables, except that it
only reads which [migrations](migrations.md) are applied. It owns no table.

The server, `dusk invite` and `dusk recover` sign in as the owner of the database, which in the
bundled database is `postgres` and in an [external one](external-database.md) is
`DUSK_DATABASE_USER`, and work as `dusk_app` from the start of each session (the start up option
`role=dusk_app`). Only the migrations and the look at which of them are applied run as the owner.
So `dusk_app` keeps the program from changing an event by mistake. It does not stop someone who can
run statements of their choice on such a connection (`SET ROLE`), or who is the owner: the chain is
what shows their changes, and a [checkpoint](#checkpoints) shows a chain that they wrote again.

The migration creates the role. With `--database` or an external database, the user must therefore
own the database and be [allowed to create roles](external-database.md#prepare-the-database).

## The writing function

`security_events::write` in `crates/dusk/src/security_events.rs` adds an event, in the transaction
it is given. It takes a database lock until that transaction ends, so that writers at the same time
get one number after the other. The transaction must be `READ COMMITTED`, which is the default.
