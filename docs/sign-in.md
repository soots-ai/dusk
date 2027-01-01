# Sign in

A person signs in at the identity provider, with the OpenID Connect authorization code flow and
PKCE, and comes back to Dusk with a session. The server keeps the session and the tokens. The web
client never gets a token: the browser holds one cookie.

## What happens

1. The web client asks `GET /api/session`. Without a session it goes to `/signin`.
2. The button leads to `/api/sign-in`, which sends the browser to the identity provider under
   `/auth/v1/`.
3. The person signs in there. The identity provider sends the browser back to
   `/api/sign-in/callback`, the only address it accepts for Dusk.
4. The server exchanges the code for tokens, checks them, and makes a session when an active
   person is linked to the account. An invited person [joins](#joining) here when that has not
   happened yet. Otherwise the person lands on `/signed-out`.

When a sign in cannot be finished, for example because the identity provider does not accept the
code, the callback answers 503 and says so. An answer with an error, or one that is not for a sign
in that this browser began, leads back to `/signin`. Neither makes a session, and the log has a line
for each.

A person is found by **issuer and subject together**, never by email address. Apart from
[joining](#joining), signing in adds and changes no person.

Dusk is the client `dusk` at the identity provider. It is confidential, asks for MFA and has the
authorization code flow, with refresh tokens to [renew a session](#renewal). The identity provider
gets it at its first start, and Dusk does not change it later. So start with a new data folder when
yours was first started with an earlier version of Dusk:

- without the client, sign in answers 503;
- with a client that has no refresh tokens, a person can sign in, but the session ends at its
  first renewal, about half an hour later, with the reason `refresh_refused`.

## The session

The cookie is `__Host-dusk_session`: HTTP only, secure and `SameSite=Lax`. It holds a random value,
of which the database keeps only the hash. A session ends **12 hours after the sign in**, whatever
happens in between. A second cookie, `__Host-dusk_sign_in`, exists only while a sign in runs: it
binds the answer of the identity provider to the browser that began it.

The server checks on **every request** that the person is active and still linked to the account,
and that the identity provider still has the account, enabled. A session that fails this once is
ended and does not come back.

### Renewal

An access token lasts 30 minutes. A session is due for renewal a minute before that. At the next
request the server asks the identity provider for new tokens with the refresh token, and then
answers the request. The person notices nothing, the cookie stays the same and the end of the
session does not move. Requests that arrive at the same time wait for one renewal, and a renewal
is finished also when the browser no longer waits for it. A person who made no request for hours
is renewed in the same way, until the session ends.

- When the identity provider **refuses** the refresh token (it answers 400), the session ends.
- When it does **not answer** within 8 seconds, or answers with anything else, such as a server
  error, the request gets 503 without data. The session does not end: a later request tries again.

While the identity provider cannot be asked about the account, every request gets 503 in the same
way.

A refresh token works once, so the server listens for an answer for 5 minutes, also after the
requests that waited got their 503, and keeps new tokens that come late. A request that finds no
answer after 8 seconds asks again. While one request has no answer, a refusal of another for the
same token does not end the session.

The new tokens can still be lost: the connection breaks after the identity provider used the
refresh token, its answer takes more than 5 minutes, Dusk stops while it waits, or the database
cannot store them. The next renewal is then refused, the session ends with `refresh_refused` and
the person signs in again.

### The session record

The table `session` holds one row for each session:

| Column | Holds |
|---|---|
| `token_hash` | The SHA-256 hash of the cookie's value |
| `issuer`, `subject` | The account with which the person signed in |
| `person_id` | The person |
| `access_token`, `id_token`, `refresh_token` | The tokens of the identity provider, never sent to the browser or logged |
| `issued_at` | When the person signed in |
| `expires_at` | When the session ends at the latest: 12 hours after `issued_at` |
| `last_seen_at` | The last request that the database allowed |
| `renew_at` | From when the next request renews the session |
| `auth_methods` | How the person signed in: the `amr` claim of the ID token |
| `provider_session` | The identity provider's own session: the `sid` claim of the ID token |
| `ended_at` | When the session ended; empty while it has not |
| `end_reason` | Why it ended, as below; empty while it has not |

An end is recorded at the first request that finds it. A row is deleted at a sign in, once it is a
day past `expires_at`.

| `end_reason` | The session ended because |
|---|---|
| `expired` | it reached `expires_at` |
| `refresh_refused` | the identity provider refused to renew it, or there was no refresh token to renew it with |
| `account_unavailable` | the account is disabled at the identity provider, or deleted there |
| `person_suspended` | the person is suspended |
| `person_removed` | the person is removed |
| `link_removed` | the person is no longer linked to the account |
| `earlier_version` | an earlier version of Dusk ended it and kept no reason |

### Try it without waiting

Make every running session due for renewal (without a container,
[sign in with psql](migrations.md#sign-in-with-psql)):

```sh
docker exec dusk psql -c "UPDATE session SET renew_at = now() WHERE ended_at IS NULL"
```

Move every running session past its end:

```sh
docker exec dusk psql -c "UPDATE session SET expires_at = now() - interval '1 minute' WHERE ended_at IS NULL"
```

## The protected endpoint

`GET /api/session` answers for a signed in person only:

| Status | Body | Meaning | The web client |
|---|---|---|---|
| 200 | `{"id": …, "email": …}` | The person who is signed in | shows the workspace |
| 401 | `{"reason": "none"}` | No session | goes to `/signin` |
| 401 | `{"reason": "expired"}` | The session is older than 12 hours | goes to `/signed-out?reason=expired` |
| 403 | `{"reason": "revoked"}` | The session was ended, for example by a refused renewal, or the person or account may not come in | goes to `/signed-out?reason=revoked` |
| 403 | `{"reason": "suspended"}` | The person is suspended | goes to `/signed-out?reason=suspended` |
| 503 | | The database or the identity provider cannot be asked | stays on the page, without data, and says [that the server can't be reached](#when-the-server-cannot-check) |

The pages `/signin` and `/signed-out` need neither the database nor the identity provider.

### When the server cannot check

When the web client gets no usable answer, it shows Can't reach the server below the heading of the
page, with a button Try again. That is so for a 503, for any other answer that is not in the table,
for a request that fails and when there is no answer within 15 seconds. The button asks again and
goes where the answer says.

## Joining

An invited person opens the link from [`dusk invite`](image.md#invite-the-first-administrator) and
picks Passkey. After the passkey, that page goes on to the sign in of Dusk: the person enters the
invited email address, uses the passkey and is signed in.

The person becomes active once the identity provider shows a passkey of the account, never before:

- while `dusk invite` waits, the command records it;
- otherwise the next sign in does, also after the command ended and after the link expired.

The first administrator gets the role `administrator` when they join.

The invitation is then `joined` and its link no longer works. It joins once, and only with the
account that was made for it. A person who is later suspended or removed, or whose account link is
deleted, does not join again. An invitation that an earlier version of Dusk marked `accepted` joins
at the next sign in.

## Persons

| Table | Columns | Holds |
|---|---|---|
| `person` | `id`, `email`, `status`, `passkey_count` | A person. `status` is `active`, `suspended` or `removed`; only `active` has access. `passkey_count` is how many passkeys the account had when the person joined |
| `person_identity` | `issuer`, `subject`, `person_id` | The account with which a person signs in |
| `role_assignment` | see [Roles](#roles) | The roles of persons |

### Roles

A person holds at most one active role: `administrator`, `owner`, `member` or `viewer`. A person
without an active role may do nothing. What each role may do is in one table, in
`crates/dusk/src/authorization/roles.rs`.

The table `role_assignment` holds the roles of persons:

| Column | Holds |
|---|---|
| `person_id` | The person |
| `role` | The role |
| `assigned_at` | When the person got it |
| `ended_at` | When it ended; empty while it is active |

A role ends when `ended_at` is set. The database refuses a second active role for a person, so end
the active one before giving another. Upgrading from a version without roles gives `administrator`
to the first administrator who joined, and no role to anybody else.

### Suspend a person

To suspend a person, or to make them active again (without a container,
[sign in with psql](migrations.md#sign-in-with-psql)):

```sh
docker exec dusk psql -c "UPDATE person SET status = 'suspended' WHERE email = 'first@example.org'"
docker exec dusk psql -c "UPDATE person SET status = 'active' WHERE email = 'first@example.org'"
```
