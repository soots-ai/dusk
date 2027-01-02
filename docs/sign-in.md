# Sign in

A person signs in at the identity provider, with the OpenID Connect authorization code flow and
PKCE, and comes back to Dusk with a session. The server keeps the session and the tokens. The web
client never gets a token: the browser holds one cookie.

## What happens

1. The web client asks `GET /api/session`. Until it has the answer it only says that it is
   loading: nothing of the workspace shows. Without a session it goes to `/signin`.
2. The button there leads to `/api/sign-in`, which sends the browser to the identity provider
   under `/auth/v1/`. The button on `/signed-out`, after a session ended or expired, does the
   same.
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
gets it at its first start. Later Dusk changes only whether it asks for MFA, as the
[security settings](#security-settings) say. So start with a new data folder when yours was first
started with an earlier version of Dusk:

- without the client, sign in answers 503;
- with a client that has no refresh tokens, a person can sign in, but the session ends at its
  first renewal, about half an hour later, with the reason `refresh_refused`.

## MFA

Every session needs MFA, unless an administrator [turned it off](#turn-mfa-off-and-on). At the
sign in and at every [renewal](#renewal), the `amr` claim of the ID token must be a list of texts
that holds `mfa`. Otherwise the server refuses: also when the claim is missing or cannot be read,
and when a renewal gives no ID token. A refused sign in makes no session and leads to
`/signed-out?reason=revoked`. A refused renewal ends the session with `mfa_missing`, and the next
request gets 403. Nothing that the browser sends changes this.

The identity provider fills `amr` from the account at the moment it hands out tokens: a code that
it gave before the account had a passkey says `mfa` when it is exchanged after one was enrolled.
So while MFA is required, the client `dusk` asks for MFA (`force_mfa`), which keeps a session
without it from getting any code.

## Security settings

In **Settings**, **Organization security**, at `/settings/security`, an administrator (the capability
`manage_security`) changes three settings of the whole organization:

| Setting | Values | Default |
|---|---|---|
| Require MFA | on, off | on |
| Confirmation strength | Standard, Strict | Standard |
| Maximum session length | 8 hours, 12 hours, 24 hours, 7 days | 12 hours |

Owners see the values and cannot change them. Members and viewers do not have the section. Every
change is a [security event](security-events.md) with the old and the new value. Turning MFA off,
going back to Standard and choosing 7 days ask for a confirmation first.

### Turn MFA off and on

While MFA is **off**:

- new people can set a password instead of a passkey, through an invitation or a
  [`dusk recover`](image.md#recover-an-administrator) link, and sign in with it. A password takes
  14 to 128 characters with a lowercase letter, a capital, a digit and another character, is not one
  of the last 3 and expires after 180 days;
- a sign in and a renewal give a session also without MFA, and an invited person
  [joins](#joining) without a passkey;
- people with a passkey are not affected;
- the Overview of an administrator says **MFA is turned off** under **Needs attention**.

Turning it **on** again needs no confirmation. No password can be saved any more, every session
without MFA ends at once with the reason `mfa_required`, and a sign in that began while MFA was off
gives no session. Sessions with MFA go on. A person who has only a password gets no session until
their account has a passkey.

For both, Dusk changes the password policy at the identity provider, and whether its client `dusk`
asks for MFA (`force_mfa`). When the identity provider cannot be told, the setting stays as it was
and the page says that it did not work. Dusk tells it again at its next start.

Both changes take the keys [`dusk-password-policy` and `dusk-mfa`](image.md#api-keys). The
identity provider gets its keys at its first start only, so a deployment that was first started
with an earlier version of Dusk has no `dusk-mfa`: MFA stays required, and turning it off does not
work. To turn it off, start with a new data folder. The other two settings work without that.

### Confirmation strength

With **Strict**, a confirmation needs a [recent sign in](#recent-sign-in): turning MFA off, going
back to Standard and choosing 7 days. Without one the page asks the person to sign in again, and
nothing changes. Only a sign in with a passkey counts, so a person who signed in with a password
cannot confirm. With Standard these changes need no recent sign in.

### Maximum session length

It counts for sessions made after the change: a running session keeps its `expires_at`. The refresh
tokens of the identity provider live 7 days, so that a session of any length can be
[renewed](#renewal) until it ends.

### The endpoint

`GET /api/security-settings` answers a person with `read_security_events`, such as
`{"mfa_required":true,"strength":"standard","session_hours":12}`. `POST /api/security-settings`
changes one of them, with a body such as `{"mfa_required":false}`, `{"strength":"strict"}` or
`{"session_hours":8}`:

| Status | Meaning |
|---|---|
| 204 | the change is made, or the value was set already |
| 400 | the body names no setting and value |
| 401 | no session |
| 403 | the person lacks `manage_security`, which is recorded, or the request is from another website |
| 403 `{"reason": "sign_in_not_recent"}` | the confirmation is Strict and the sign in is not recent |
| 503 | the database or the identity provider cannot be asked; the setting stays as it was |

## Passkeys

A person adds a passkey on the account page of the identity provider, `/auth/v1/account`: Dusk
registers none itself. `GET /api/passkeys` answers a signed in person who has the capability `view`,
as every role does, with their own number of passkeys, such as `{"count":1}`. The identity provider
is asked each time. When it does not give the passkeys, `count` is `null`.

With one passkey, **Overview** shows **Add a backup passkey** under **Needs attention**, and it
cannot be dismissed. **Settings**, **Account** shows the number. Both are asked again when the person
returns to the page. To try it with a real device, see
[manual checks](manual-checks.md#add-a-backup-passkey).

## The session

The cookie is `__Host-dusk_session`: HTTP only, secure and `SameSite=Lax`. It holds a random value,
of which the database keeps only the hash. A session ends at the latest its
[maximum length](#maximum-session-length) after the sign in, **12 hours** unless an administrator
chose another, whatever happens in between. A second cookie, `__Host-dusk_sign_in`, exists only while a sign in runs: it
binds the answer of the identity provider to the browser that began it.

The server checks on **every request** that the person is active and still linked to the account,
and that the identity provider still has the account, enabled. A session that fails this once is
ended and does not come back.

### Sign out

A person signs out with **Sign out** in the account card, in the section **Account** of
**Settings**. The browser then shows the
sign in page, which says that they have been signed out. Only this session ends: the sessions of the
same person in other browsers go on.

The button sends `POST /api/sign-out`. The server

1. records the end of the session, with the reason `signed_out`. From then on the old cookie gets
   401, also when it is sent again by hand;
2. ends the identity provider's own session of this sign in, which revokes its refresh tokens, and
   revokes the refresh token it holds. The next sign in in that browser asks for the passkey again;
3. removes the cookie.

The answer is 204. It is 403 when the request does not come from a page of Dusk, so that another
website cannot sign a person out: the browser must say `Sec-Fetch-Site: same-origin`, or, when it
sends no such header, name the public address of Dusk in `Origin`. It is 503 when the database
cannot record the end. The session then goes on, and the page says that the person is not signed
out.

When the identity provider does not answer, the session in Dusk ends all the same, at once. The
server keeps in the database what is still to be done and tries again every few seconds, also
after a restart, so the provider's end follows when it answers again.

The identity provider is set to revoke the refresh tokens of a session at every logout
(`token_revoke_on_logout`), also when a person logs out on its own pages.

#### Try a sign out

The refresh token of a session is in the column `refresh_token` of its row in the table `session`.
The row is found by the SHA-256 hash of the cookie's value: copy the value of
`__Host-dusk_session` from the browser, and **before** you sign out take the token (without a
container, [sign in with psql](migrations.md#sign-in-with-psql)):

```sh
docker exec dusk psql -At -c "SELECT refresh_token FROM session WHERE token_hash = sha256('<cookie value>')"
```

Sign out, then send the token to the identity provider with Dusk's own client. Use the public
address of your deployment, and `$DUSK_DATA_DIR/identity/keys/dusk-client` for the secret without
a container:

```sh
curl -w ' %{http_code}\n' https://dusk.example.org/auth/v1/oidc/token \
  -d grant_type=refresh_token -d client_id=dusk \
  -d refresh_token='<refresh token>' \
  -d client_secret="$(docker exec dusk cat /var/lib/dusk/identity/keys/dusk-client)"
```

The identity provider refuses it with a 4xx status. A refresh token works once: one that the
identity provider accepted cannot be tried again.

### Renewal

An access token lasts 30 minutes. A session is due for renewal a minute before that. At the next
request the server asks the identity provider for new tokens with the refresh token, and then
answers the request. The person notices nothing, the cookie stays the same and the end of the
session does not move. Requests that arrive at the same time wait for one renewal, and a renewal
is finished also when the browser no longer waits for it. A person who made no request for hours
is renewed in the same way, until the session ends.

- When the identity provider **refuses** the refresh token (it answers 400), the session ends.
- When its answer does not say that [MFA](#mfa) was used, the session ends.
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
| `passkey_at` | When the person used the passkey in that sign in; empty when they did not. See [Recent sign in](#recent-sign-in) |
| `expires_at` | When the session ends at the latest: the [maximum session length](#maximum-session-length) of that moment after `issued_at` |
| `last_seen_at` | The last request that the database allowed |
| `renew_at` | From when the next request renews the session |
| `auth_methods` | How the person signed in: the `amr` claim of the ID token |
| `provider_session` | The identity provider's own session: the `sid` claim of the ID token |
| `ended_at` | When the session ended; empty while it has not |
| `end_reason` | Why it ended, as below; empty while it has not |
| `provider_end_due` | Whether the identity provider is still to end a signed out session |

A sign out is recorded when the person signs out; any other end at the first request that finds it.
A row is deleted at a sign in, once it is a day past `expires_at`.

| `end_reason` | The session ended because |
|---|---|
| `expired` | it reached `expires_at` |
| `signed_out` | the person signed out |
| `recovery` | [`dusk recover`](image.md#recover-an-administrator) was run for the person |
| `passkeys_reset` | an administrator [reset their passkeys](#reset-lost-passkeys) |
| `refresh_refused` | the identity provider refused to renew it, or there was no refresh token to renew it with |
| `mfa_missing` | a renewal did not say that [MFA](#mfa) was used |
| `mfa_required` | [MFA was turned on](#turn-mfa-off-and-on) again, and the session was made without it |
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
| 200 | `{"id": …, "email": …, "language": …, "capabilities": […]}` | The person who is signed in, their [own language](languages.md#a-persons-own-language) or `null`, and [what they may do](#what-a-person-sees) | shows the workspace |
| 401 | `{"reason": "none"}` | No session, also after a [sign out](#sign-out) | goes to `/signin` |
| 401 | `{"reason": "expired"}` | The session is older than its maximum length | goes to `/signed-out?reason=expired` |
| 403 | `{"reason": "revoked"}` | The session was ended, for example by a refused renewal, or the person or account may not come in | goes to `/signed-out?reason=revoked` |
| 403 | `{"reason": "suspended"}` | The person is suspended | goes to `/signed-out?reason=suspended` |
| 503 | | The database or the identity provider cannot be asked | stays on the page, without data, and says [that the server can't be reached](#when-the-server-cannot-check) |

The pages `/signin` and `/signed-out` need neither the database nor the identity provider.

### What a person sees

`capabilities` lists what the person may do now, such as `view` or `invite_person`, never the name
of a role. It is empty for a person without an active role. The web client uses it only to decide
what to draw: a control for an action that the person may not do is not there. The server checks
each action itself.

**Settings**, **Account** shows the person's name, email address, role and number of passkeys, and
has **Sign out**. It asks `GET /api/account`, which answers a signed in person who has the
capability `view` with their own `{"name": …, "email": …, "role": …}`. The name is the given and
family name of the account at the identity provider, or else the email address.

The menu of **Settings** holds these sections. Opening one that takes a capability is
`GET /api/settings/<name>`: 200 for a person who may, else a [refusal](refusals.md).

| Section | Address `/settings/…` | Takes |
|---|---|---|
| Account, Appearance, Language, Glossary, About | `account`, `appearance`, `language`, `glossary`, `about` | nothing |
| Organization, People, Invitations | `organization`, `people`, `invites` | `invite_person` |
| Procedure packs | `procedures` | `manage_packs` |
| Organization security, Security events | `security`, `events` | `read_security_events` |

The address of a section that the person may not open shows **Account**, except that
`/settings/events` says that the [list](security-events.md#the-list) is not available. `/settings` shows
**People** to a person who may open it, with the account below it, else **Account**. A [changed
role](#change-a-role) shows at the next load of the page.

### When the server cannot check

When the web client gets no usable answer, it shows the page with Can't reach the server below its
heading, with a button Try again. That is so for a 503, for any other answer that is not in the table,
for a request that fails and when there is no answer within 15 seconds. The button asks again and
goes where the answer says.

Until the server has confirmed the session, and while it gives no usable answer, a page shows
none of its content, and `/settings` shows no section, also not **Account**.

## Recent sign in

Someone who finds an open browser must not be able to do a sensitive action. So an endpoint can ask
for a recent sign in: one in which the person used the passkey, no longer ago than
[`DUSK_RECENT_SIGN_IN_MINUTES`](configuration.md), 15 minutes when that is not set.

Such an endpoint answers without a session as [the protected endpoint](#the-protected-endpoint)
does. A signed in person whose sign in is not recent gets **403** with
`{"reason": "sign_in_not_recent"}`. The session goes on: everything else still answers.

Only a sign in with the passkey counts. The server takes that from the identity provider: the ID
token names MFA, and the account has a passkey that was used since the sign in began. A
[renewal](#renewal) changes nothing about it, and neither does a return from the identity provider
on a session that it still has, unless the person used the passkey again. A session that an earlier
version of Dusk made has no recent sign in.

The web client then asks the person to confirm that it is them. **Sign in again** leads to
`/api/sign-in?again=<path of the page>`, which asks the identity provider to sign the person in anew
(`prompt=login`), and the browser comes back to that page. The path must be one of Dusk itself. The
sign in makes a new session for whoever signs in: somebody else gets their own, and the session of
the first person stays as it was.

[Inviting an administrator](invitations.md#who-may), sending such an invitation again, or
[making someone an administrator](#change-a-role), asks for a recent sign in. With [Strict confirmation](#confirmation-strength), so do the confirmations of the
security settings.

For a developer: an endpoint asks with `Window::require` from
`crates/dusk/src/recent_sign_in.rs`. On the client, `crates/client/src/recent_sign_in.rs` reads the
refusal and shows the prompt.

### Try a recent sign in

A **test build** also has an action which does nothing, for trying this alone. It is built with the
Cargo feature `test-action`, which is off by default; never release a build that has it. With what
[the build](build.md) needs:

```sh
cargo build --release --locked --offline --package dusk --features test-action
```

Start that `dusk` as usual, sign in, open `/test-action` and press **Run the test action**. The
button sends `POST /api/test-action`, which answers 200 when the sign in is recent.

To make the sign in of every running session 16 minutes old, without waiting (without a container,
[sign in with psql](migrations.md#sign-in-with-psql)):

```sh
docker exec dusk psql -c "UPDATE session SET passkey_at = now() - interval '16 minutes' WHERE ended_at IS NULL AND passkey_at IS NOT NULL"
```

## Joining

An invited person opens the [invitation link](invitations.md#the-link) and picks Passkey. After the
passkey, that page goes on to the sign in of Dusk: the person enters the invited email address,
uses the passkey and is signed in.

The person becomes active once the identity provider shows a passkey of the account, never before.
Only while [MFA is off](#turn-mfa-off-and-on), a sign in with a password is enough:

- while `dusk invite` waits, the command records it;
- otherwise the next sign in does, also after the command ended and after the link expired.

A person gets the role of their invitation when they join: the first administrator the role
`administrator`, a person invited in [Settings, Invitations](invitations.md) the role chosen there.
Joining is recorded as the [security event](security-events.md) `invitation.accepted`. When the
event cannot be written, the person does not join: the sign in fails, and a later one tries again.

The invitation is then `joined` and its link no longer works. It joins once, and only with the
account that was made for it. A person who is later suspended or removed, or whose account link is
deleted, does not join again. An invitation that an earlier version of Dusk marked `accepted` joins
at the next sign in.

### A link that lets nobody join

Such a link shows a page that says why, in the language of the organization, and offers no way to
set up an account:

| The link | The page says |
|---|---|
| was used | `This link has already been used`, with a link to sign in |
| has expired | `This link has expired`, and to ask an administrator of the organization for a new one |
| is of an invitation that was removed, or was replaced by a newer link | `This invitation is no longer valid`, and to ask an administrator for a new one |

A link of [`dusk recover`](image.md#recover-an-administrator) that was used shows the first of these
pages. One that a later run replaced, or that ran out, is of no invitation: the identity provider
says itself that it does not work. The link of a [passkey reset](#reset-lost-passkeys) is the same,
but one that ran out while the reset is still open shows the second page.

## Persons

| Table | Columns | Holds |
|---|---|---|
| `person` | `id`, `email`, `status`, `passkey_count`, `language` | A person. `status` is `active`, `suspended` or `removed`; only `active` has access. `passkey_count` is how many passkeys the account had when the person joined. `language` is the person's [own choice](languages.md#a-persons-own-language), `en`, `nl` or empty |
| `person_identity` | `issuer`, `subject`, `person_id` | The account with which a person signs in. [`dusk recover`](image.md#recover-an-administrator) and a [passkey reset](#reset-lost-passkeys) replace it |
| `passkey_reset` | `person_id`, `account`, `expires_at` | An open [passkey reset](#reset-lost-passkeys): the account that the new link sets up, and until when that link is valid. While there is a row, only that account signs the person in. The sign in removes it |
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

While there is one administrator, the Overview asks them to
[invite a second one](invitations.md#on-the-overview).

### Change a role

**Settings**, **People** lists the people of the organization with their role and status. Everyone
who may open the list sees the name given at a person's invitation, with the email address below
it, and the email address alone when no name was given. An administrator has **Change role** beside
every active person but themselves, also beside one who has no role yet, and
[**Suspend** or **Restore**](#suspend-a-person).

The new role applies from that person's next request, without signing in again. Making someone an
administrator asks for a [recent sign in](#recent-sign-in). At least one administrator always
remains: an active one who has an account to sign in with, also when a suspension and a change of
a role arrive at the same time. Each change is the
[security event](security-events.md) `role.changed`.

The page uses these requests. A change is taken only from a page of Dusk:

| Request | Does | Takes |
|---|---|---|
| `GET /api/people` | lists `{"roles": […], "default_role": "member", "people": […]}` | `invite_person` |
| `POST /api/people/<id>/role` with `{"role": "viewer"}` | gives the person that role | `manage_people` |

A change answers:

| Status | Meaning |
|---|---|
| 204 | the person has the role. Nothing is recorded when that was so already |
| 401, 503 | as for [the protected endpoint](#the-protected-endpoint) |
| 403 | another website asks |
| 403 `{"reason": "not_allowed", …}` | the person who asks lacks `manage_people`. The [refusal](refusals.md) is recorded |
| 403 `{"reason": "sign_in_not_recent"}` | making an administrator takes a recent sign in |
| 404 | there is no such person |
| 409 `{"reason": "last_administrator"}` | no administrator would remain |
| 409 `{"reason": "own_role"}` | nobody changes their own role |
| 409 `{"reason": "person_not_active"}` | the person is suspended or removed |
| 422 `{"reason": "role_unknown"}` | there is no such role |

### Reset lost passkeys

When somebody has lost their passkeys, an administrator presses **Reset passkeys** on their row in
**Settings**, **People**, and confirms. The person's sessions end and their passkeys are deleted.
Their role, records and history stay. It takes `manage_people` and a
[recent sign in](#recent-sign-in), and nobody resets their own passkeys: an administrator who is
locked out uses [`dusk recover`](image.md#recover-an-administrator).

- With a [mail server](configuration.md), the identity provider mails the person a link with which
  they make a new passkey. It works once and lasts 30 minutes. The row reads **Re enrolling** with
  the time until which the link is valid, and **Expired** after that, with **Resend** for a new
  link.
- Without one, the page shows the command that whoever runs the server runs on the host when the
  person is ready: `dusk recover <address>`. It prints the link. The row reads **Re enrolling**,
  **Link not issued by the app**, with **Show command**.

The row is as before once the person has signed in with the new passkey. Only an account that the
new link sets up signs them in: the old passkeys stop working at once, and so does a sign in that
was under way. A new link stops every earlier one.

The page sends `POST /api/people/{id}/passkey-reset`, also for **Resend**, without a body and from
a page of Dusk. It answers:

| Status | Body | Meaning |
|---|---|---|
| 200 | `{"command": …}` | Done. `command` is `null` when the link was mailed |
| 401, 403 | `{"reason": …}` | As [`GET /api/session`](#the-protected-endpoint), or `not_allowed` without `manage_people`, or `sign_in_not_recent`. Nothing changed |
| 404 | | Nobody has that ID |
| 409 | `{"reason": "own_account"}` or `{"reason": "person_not_active"}` | The person asked about themselves, or the other person is suspended or removed. Nothing changed |
| 503 | `{"reason": "reset_unfinished"}` | The sessions ended, but the identity provider did not do its part. The person cannot sign in: ask again |
| 503 | | The database or the identity provider cannot be asked. Nothing changed |

The reset is the [security event](security-events.md) `passkeys.reset`, and sending a link again is
`invitation.resent`. No log, event or answer holds a link.

### Suspend a person

**Suspend**, in the list of [people](#change-a-role), asks to confirm and takes away a person's
access. Their sessions end at once with the reason `person_suspended`: their next request gets 403
and their browser shows that their access is suspended. Signing in gives no session. **Restore**
lets them sign in again with the same passkey and role. No old session comes back, and what they
own stays theirs.

Nobody suspends themselves, and at least one administrator who is not suspended always remains.
Each change is a [security event](security-events.md): `person.suspended` or `person.restored`.

| Request | Does | Takes |
|---|---|---|
| `POST /api/people/<id>/suspend` | suspends the person | `manage_people` |
| `POST /api/people/<id>/restore` | makes a suspended person active again | `manage_people` |

Neither has a body. Both answer:

| Status | Meaning |
|---|---|
| 204 | the person is suspended, or active. Nothing is recorded when that was so already |
| 401, 503 | as for [the protected endpoint](#the-protected-endpoint) |
| 403 | another website asks |
| 403 `{"reason": "not_allowed", …}` | the person who asks lacks `manage_people`. The [refusal](refusals.md) is recorded |
| 404 | there is no such person |
| 409 `{"reason": "own_account"}` | nobody suspends themselves |
| 409 `{"reason": "last_administrator"}` | no administrator would remain |
| 409 `{"reason": "person_not_active"}` | the person is removed |
