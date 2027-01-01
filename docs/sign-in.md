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
authorization code flow only. The identity provider gets it at its first start. A data folder that
was first started with an earlier version of Dusk has no such client: sign in answers 503 there,
so start with a new data folder.

## The session

The cookie is `__Host-dusk_session`: HTTP only, secure and `SameSite=Lax`. It holds a random value,
of which the database keeps only the hash. A session lasts 12 hours. A second cookie,
`__Host-dusk_sign_in`, exists only while a sign in runs: it binds the answer of the identity
provider to the browser that began it.

The server checks on **every request** that the person is active and still linked to the account,
and that the identity provider still has the account, enabled. A session that fails this once is
ended and does not come back.

## The protected endpoint

`GET /api/session` answers for a signed in person only:

| Status | Body | Meaning | The web client |
|---|---|---|---|
| 200 | `{"id": …, "email": …}` | The person who is signed in | shows the workspace |
| 401 | `{"reason": "none"}` | No session | goes to `/signin` |
| 401 | `{"reason": "expired"}` | The session is older than 12 hours | goes to `/signed-out?reason=expired` |
| 403 | `{"reason": "revoked"}` | The session was ended, or the person or account may not come in | goes to `/signed-out?reason=revoked` |
| 403 | `{"reason": "suspended"}` | The person is suspended | goes to `/signed-out?reason=suspended` |
| 503 | | The database or the identity provider cannot be asked | stays in the workspace, without data |

The pages `/signin` and `/signed-out` need neither the database nor the identity provider.

## Joining

An invited person opens the link from [`dusk invite`](image.md#invite-the-first-administrator) and
picks Passkey. After the passkey, that page goes on to the sign in of Dusk: the person enters the
invited email address, uses the passkey and is signed in.

The person becomes active once the identity provider shows a passkey of the account, never before:

- while `dusk invite` waits, the command records it;
- otherwise the next sign in does, also after the command ended and after the link expired.

The invitation is then `joined` and its link no longer works. It joins once, and only with the
account that was made for it. A person who is later suspended or removed, or whose account link is
deleted, does not join again. An invitation that an earlier version of Dusk marked `accepted` joins
at the next sign in.

## Persons

| Table | Columns | Holds |
|---|---|---|
| `person` | `id`, `email`, `status`, `passkey_count` | A person. `status` is `active`, `suspended` or `removed`; only `active` has access. `passkey_count` is how many passkeys the account had when the person joined |
| `person_identity` | `issuer`, `subject`, `person_id` | The account with which a person signs in |

The table `session` holds the sessions.

### Suspend a person

To suspend a person, or to make them active again (without a container,
[sign in with psql](migrations.md#sign-in-with-psql)):

```sh
docker exec dusk psql -c "UPDATE person SET status = 'suspended' WHERE email = 'first@example.org'"
docker exec dusk psql -c "UPDATE person SET status = 'active' WHERE email = 'first@example.org'"
```
