# The Dusk image

One image runs the Dusk server, PostgreSQL 17 and the Rauthy identity provider. Only the Dusk
server is reachable from outside, over plain HTTP; it forwards `/auth/v1/` to Rauthy.
Put a proxy in front of it for HTTPS. The container runs as an ordinary user and needs no network
access.

It can use [a PostgreSQL server of your own](external-database.md) instead. Then the PostgreSQL in
the image is not started, and the container needs to reach that server.

## Build

From a clean checkout. The build downloads the base images, the locked Rust dependencies and what
[the build of the web client](build.md) needs.

```sh
docker build -t dusk:dev .
```

## Run

```sh
docker run -d --name dusk -p 8080:8080 -v dusk-data:/var/lib/dusk \
  -e DUSK_PUBLIC_URL=https://dusk.example.org -e DUSK_PORT=8080 -e DUSK_DATA_DIR=/var/lib/dusk \
  -e DUSK_DATABASE=bundled -e DUSK_DEFAULT_LANGUAGE=en dusk:dev
```

To move to a newer version, follow [Upgrade](upgrade.md): it says what to back up first.

Every variable is described in [Configuration](configuration.md). The bundled database and the
identity provider's store, keys and secrets are in the volume `dusk-data`. The identity provider names itself
after `DUSK_PUBLIC_URL`, here `https://dusk.example.org/auth/v1/`. How people [sign in](sign-in.md) has
a page of its own.

## A first start that did not finish

A first start that was stopped or that failed is finished by the next one: `docker start dusk`.
What is there already is kept. A restart policy does this by itself.

When it cannot be finished, a line that starts with `dusk:` says so, and
[`dusk ready`](#ready) does not say `ready`. Remove the cause and start Dusk again:

| The log says | What to do |
|---|---|
| the data folder cannot be written to | Give the user that the container runs as, `999`, the right to write to the data folder and to the folders in it. |
| the data folder cannot be used | Remove the cause that the line names, for example a full disk. |
| could not make the database | The lines above say why, for example that no space is left. |
| database migration ... failed, or the database is from a newer version | See [When the upgrade fails](upgrade.md#when-the-upgrade-fails) and [An older image](upgrade.md#an-older-image). |
| could not set up the identity provider | The lines above say why. |
| the identity provider is not set up yet | Dusk tries again by itself. If this goes on, `docker restart dusk`: the identity provider is then set up anew. |
| a service stopped | The lines above say why. |

Do not delete anything in the data folder to get past a failed start.

When Dusk or the machine was killed, PostgreSQL leaves a lock file behind. The start removes it
once no PostgreSQL works in the data folder anymore. Never let two containers use one data folder.

## The identity provider's first start

There is no default administrator: the first start removes the account `admin@localhost` that
Rauthy creates, and no administrator password is written to a file or to the log. Until that is
done, [`dusk ready`](#ready) does not say `ready`. A setup that did not finish begins again at the
next start, with new keys and an empty store: nobody could use it yet. A finished one is never
redone.

From the first start on:

- every client asks for MFA, and MFA is checked again when a session is renewed;
- passkeys require user verification;
- one time codes by email are off;
- no client has a password only flow;
- nobody can register themselves;
- no password can be saved: the password policy asks for at least 128 and at most 8 characters.

An administrator can [turn MFA off](sign-in.md#turn-mfa-off-and-on), which lifts the first and the
last of these until it is turned on again.

### Colours, logo and icon

The pages of the identity provider under `/auth/v1/` get Dusk's look through its own theme
settings:

- All its pages have Dusk's colours, in a light and a dark set. Rauthy takes the browser's setting
  at the first visit and keeps it in that browser; the button on its pages changes it.
- The sign in page also shows Dusk's logo, and has Dusk's browser icon.
- The page that makes a passkey, the account page and the page of a link that no longer works show
  no logo and keep the icon of Rauthy. Rauthy has no setting for them. Layout and texts are
  Rauthy's own too.

Dusk sets this with the key [`dusk-mfa`](#api-keys), which may read and update clients and lasts
as long as the deployment. No key or right is added for it. At the first start
[`dusk ready`](#ready) does not say `ready` until it is done. Dusk sets it again at every later
start, which `/ready` does not wait for. When it cannot, the log says so and Dusk tries again.

An installation that was first started by an earlier version of Dusk gets this look at its first
start with this one. There is nothing to do, and no other data changes.

An installation without the file `identity/keys/dusk-mfa` keeps Rauthy's own colours, logo and
icon after the update, and the key cannot be added later. To get Dusk's look, set Dusk up anew
with an empty data folder and [invite the first administrator](#invite-the-first-administrator)
again. What is in the old data folder does not come along, so keep it.

### API keys

The first start also creates Dusk's own client at the identity provider, for [sign in](sign-in.md).
Its secret is in `identity/keys/dusk-client`, which only its owner can read.

The first start creates five API keys of the identity provider. A key file holds one line,
`<name>$<value>`, and only its owner can read it. A request carries that line in the header
`Authorization: API-Key <name>$<value>`. No key is in the log.

| Key | For | Rights | File in the data folder |
|---|---|---|---|
| `dusk-install` | the first start only; it lives one day | users: read, create, delete | removed when the first start is done |
| `dusk` | the day to day work of Dusk | users: read, create, update, delete; sessions: read, delete | `identity/keys/dusk` |
| `dusk-password-policy` | updating the password policy | secrets: update, which is what the password policy takes | `identity/keys/dusk-password-policy` |
| `dusk-mfa` | [turning MFA off and on](sign-in.md#turn-mfa-off-and-on): whether Dusk's client asks for it; the [colours, logo and icon](#colours-logo-and-icon) | clients: read, update | `identity/keys/dusk-mfa` |
| `dusk-recovery` | [recovery](#recover-an-administrator), on the host | users: read, delete; sessions: delete | `identity/keys/dusk-recovery` |

For example, in the image the recovery key is in `/var/lib/dusk/identity/keys/dusk-recovery`.

### Mail

The identity provider's mail always goes to a mail drop inside the image, on `127.0.0.1:8025`. So
it starts also when the mail server does not answer.

- With [SMTP settings](configuration.md), the drop sends each mail on to that mail server. A mail
  that cannot be sent is tried twice more within a minute or so, and then given up with a line in
  the log. It is not kept. `starttls` and `tls` take a certificate that the system of the image
  trusts.
- Without them the drop discards the mail. Nothing is sent.

While [`dusk invite`](#invite-the-first-administrator) or [`dusk recover`](#recover-an-administrator)
runs, the drop also hands it a copy of each mail, and the mail to the person it invites or recovers
is not sent on.

## Invite the first administrator

`dusk invite` is the only way the first administrator is created. Run it on the host, with the
person's email address, while the container runs:

```sh
docker exec dusk dusk invite first@example.org
```

It prints a one time link to set up the account, and when the link expires. Give the link to that
person. No mail is sent. The link is printed only there and is in no log.

After that, people are invited in [Settings, Invitations](invitations.md). Without a mail server
the page there shows this command with their address.
For anyone but the first administrator, the command refuses an address outside the
[organization's domains](invitations.md#limit-to-the-organizations-domains) while invitations are
limited to them: it prints `Use a work address at <domains>` and ends with status 1.

- The invitation lasts 3 days.
- The person picks Passkey. After the passkey the page goes on to the sign in of Dusk.
- The person [becomes active](sign-in.md#joining) once the identity provider shows a passkey. The
  invitation is then `joined` and its link no longer works. The person's number of passkeys is in
  the column `passkey_count` of the table `person`.
- The command then waits for the person. Once the person has made a passkey, it says so and ends
  with status 0, within a few seconds. An account without a passkey does not count.
- A person who finishes after the command ended becomes active at their next sign in.
- Without a passkey it waits at most 30 minutes, then ends with a non zero status. The invitation
  stays pending after that, and also when you stop the command with Ctrl-C. A shorter wait can be
  set with [`DUSK_INVITE_WAIT_SECONDS`](configuration.md).
- Run it again for the same address to get a new link, which lasts 3 days again. The old link no
  longer works.
- While the first administrator's invitation is pending, every other address is refused.
- After the first administrator finished, an address gets a link only while it has an
  [invitation](invitations.md) that has not expired.

To try all of this with a passkey on a real device, follow the [manual checks](manual-checks.md).

## Recover an administrator

An administrator who lost their passkeys, and so cannot sign in, gets back in from the server
host. Run `dusk recover` with that administrator's email address, while the container runs:

```sh
docker exec dusk dusk recover first@example.org
```

It removes every passkey of that administrator, ends all their sessions and prints a fresh link
with which they make a passkey again. Give the link to that person. No mail is sent. The link is
printed only there and is in no log.

- The link lasts 30 minutes and works once. Run the command again for a new one, also when the
  time ran out: every earlier link then no longer works.
- The person, their role and their records stay as they are. Their account at the identity
  provider is replaced: the old one is removed with its passkeys and links, and a new one is made
  for the same person with the day to day key `dusk`.
- A link that is not used in time leaves an account without a passkey, which the identity provider
  removes by itself. Nothing is lost: run the command again.
- It needs the address of an active administrator. For anyone else, an unknown address or a
  deployment without an administrator it says so, changes nothing and ends with a non zero status.
  It creates no person and no password.
- An administrator whose account is disabled at the identity provider is refused in the same way:
  recovery does not lift that block. An account that is gone is recovered.
- It needs access to the host. There is no way to do this from the web.
- Every run, a refused one too, is a [security event](security-events.md), and no setting turns
  that off. Without the event nothing is removed.
- When it stops half way, passkeys may be gone already: run it again.
- When a run cannot write its security event, it says so.
- Its messages are in the language of the variable [`DUSK_DEFAULT_LANGUAGE`](configuration.md), `en`
  or `nl`. The choice in Settings does not change them.

It works with the recovery key, `identity/keys/dusk-recovery` in the data folder, which the
identity provider gets at its [first start](#api-keys). The identity provider reads keys only
then, so a key that is added later is not read. **An installation that was first started by a
version of Dusk without that key has no `identity/keys/dusk-recovery` and cannot be recovered this
way.** Its operator must set Dusk up anew with an empty data folder and
[invite the first administrator](#invite-the-first-administrator) again; what is in the old data
folder does not come along, so keep it. Do this while somebody can still sign in, not when you
need the recovery. If the file is only lost, put it back from a backup.

To try this with a passkey on a real device, follow the
[manual checks](manual-checks.md#recover-a-locked-out-administrator).

## Logs

`docker logs dusk` shows all three parts. See [Logs](configuration.md#logs).

## Check

The server's page (prints `200`):

```sh
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8080/
```

The identity provider's discovery document (prints JSON, then `200`):

```sh
curl -s -w '\n%{http_code}\n' http://127.0.0.1:8080/auth/v1/.well-known/openid-configuration
```

The user the container runs as (prints `999`):

```sh
docker exec dusk id -u
```

## Ready

Whether the server, the database and the identity provider all answer:

```sh
docker exec dusk dusk ready
```

The database counts as answering once all [migrations](migrations.md) are applied, which the server
does at every start, and the server has read the chosen [default language](languages.md). The
identity provider answers once its [first start](#the-identity-providers-first-start) is done. It
prints `ready` and exits with code 0. Otherwise it exits with code 1 and names only the parts that
do not answer, for example `not ready: database, identity provider`. The same answer is at
`/ready`, without signing in: status 200 when ready and 503 when not.

```sh
curl -s -w '%{http_code}\n' http://127.0.0.1:8080/ready
```

A part that is starting or hangs is named. A part that ends stops the whole container, so that a
restart policy can act: then nothing answers.

## Data

This is about the bundled database. For your own server see
[External database](external-database.md#back-up).

Write a row into the database:

```sh
docker exec dusk psql -c "CREATE TABLE marker(v text); INSERT INTO marker VALUES ('kept')"
```

Read it back:

```sh
docker exec dusk psql -c "SELECT v FROM marker"
```

Stop and start the container:

```sh
docker stop dusk && docker start dusk
```

The data also survives replacing the container: `docker stop dusk`, `docker rm dusk` (without
`-v`), then the run command above again.

## Without a network

```sh
docker run -d --name dusk-offline --network none -v dusk-offline-data:/var/lib/dusk \
  -e DUSK_PUBLIC_URL=https://dusk.example.org -e DUSK_PORT=8080 -e DUSK_DATA_DIR=/var/lib/dusk \
  -e DUSK_DATABASE=bundled -e DUSK_DEFAULT_LANGUAGE=en dusk:dev
```

Check both addresses from inside the container, on port 8080 (each answer starts with
`HTTP/1.1 200 OK`; allow up to a minute after the start):

```sh
docker exec dusk-offline bash -c 'for path in / /auth/v1/.well-known/openid-configuration; do exec 3<>/dev/tcp/127.0.0.1/8080; printf "GET %s HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n" "$path" >&3; cat <&3; echo; done'
```

## The server without a container

[Build it](build.md), then run it:

```sh
target/release/dusk --listen 127.0.0.1:8080 --identity-provider 127.0.0.1:8081
```

With these two arguments it serves only, and it reads four environment variables, all optional:
[`DUSK_LOG_LEVEL`](configuration.md#logs), [`DUSK_DEFAULT_LANGUAGE`](languages.md),
`DUSK_PUBLIC_URL` and `DUSK_DATA_DIR`. [Sign in](sign-in.md) needs the last two: the public web
address, and the folder in whose `identity` folder the identity provider's keys are. The server and `dusk ready` look in `DUSK_DATA_DIR` for the file
`postgres-password` when `--database` is left out and PostgreSQL listens on `127.0.0.1`: see
[Sign in with psql](migrations.md#sign-in-with-psql).
`--identity-provider` is where an identity provider listens for plain HTTP. `/ready` also checks a
database: `--database` takes its address, such as
`postgres://user:password@127.0.0.1:5432/dusk`, and left out it is the PostgreSQL of the image.
The server applies its [migrations](migrations.md) to that database, which makes the
[application database role](security-events.md#the-application-database-role), and ends with code 1
when it cannot.
`dusk ready` with the same arguments checks this server. Without arguments it is the entry point of
the image: it takes the settings in [Configuration](configuration.md) and runs PostgreSQL and Rauthy
too, both of which must be on the `PATH`.
