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
   person is linked to the account. Otherwise the person lands on `/signed-out`.

When a sign in cannot be finished, for example because the identity provider does not accept the
code, the callback answers 503 and says so. An answer with an error, or one that is not for a sign
in that this browser began, leads back to `/signin`. Neither makes a session, and the log has a line
for each.

A person is found by **issuer and subject together**, never by email address. Signing in adds and
changes no person.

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

## Persons

| Table | Columns | Holds |
|---|---|---|
| `person` | `id`, `email`, `status` | A person. `status` is `active`, `suspended` or `removed`; only `active` has access |
| `person_identity` | `issuer`, `subject`, `person_id` | The account with which a person signs in |

The table `session` holds the sessions.

### Make a person active by hand

Accepting an invitation does not make a person yet. Until it does, add one with psql, for an
account that exists, such as the one made with [`dusk invite`](image.md#invite-the-first-administrator).

The issuer is `DUSK_PUBLIC_URL` followed by `/auth/v1/`, as `issuer` in
`/auth/v1/.well-known/openid-configuration` gives it. The subject is the `id` of the account in the
list of users, which the [day to day key](image.md#api-keys) may read:

```sh
key="$(docker exec dusk cat /var/lib/dusk/identity/keys/dusk)"
curl -s -H "Authorization: API-Key $key" http://127.0.0.1:8080/auth/v1/users
```

Then, with that `id` as `subject` (without a container, [sign in with psql](migrations.md#sign-in-with-psql)):

```sh
docker exec -i dusk psql -v subject=THE_ID <<'SQL'
WITH new AS (
    INSERT INTO person (email, status) VALUES ('first@example.org', 'active') RETURNING id
)
INSERT INTO person_identity (issuer, subject, person_id)
SELECT 'https://dusk.example.org/auth/v1/', :'subject', id FROM new;
SQL
```

To suspend that person, or to make them active again:

```sh
docker exec dusk psql -c "UPDATE person SET status = 'suspended' WHERE email = 'first@example.org'"
docker exec dusk psql -c "UPDATE person SET status = 'active' WHERE email = 'first@example.org'"
```
