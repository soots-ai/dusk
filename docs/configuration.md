# Configuration

The image is configured with environment variables only. There is no config file, no prompt and no
setup page. An empty value counts as not set.

| Variable | Required | Default | Meaning |
|---|---|---|---|
| `DUSK_PUBLIC_URL` | yes | | The public web address: `https`, a host name and an optional port, and no path, for example `https://dusk.example.org`. Keep it for the life of a deployment: passkeys are tied to it. |
| `DUSK_PORT` | yes | | The port that serves plain HTTP, from 1 to 65535. Not 8025, 8081, 8100 or 8200, which the identity provider and its mail drop use inside the image. |
| `DUSK_DATA_DIR` | yes | | The folder that holds all data. In the image use the volume `/var/lib/dusk`. |
| `DUSK_DATABASE` | yes | | Which database: `bundled`, the PostgreSQL in the image, or `external`, [a PostgreSQL server of your own](external-database.md). The other `DUSK_DATABASE_` variables count only with `external`. |
| `DUSK_DATABASE_HOST` | with `external` | | Host name or address of the external database. |
| `DUSK_DATABASE_PORT` | no | `5432` | Its port, from 1 to 65535. |
| `DUSK_DATABASE_NAME` | with `external` | | The database. |
| `DUSK_DATABASE_USER` | with `external` | | The user that Dusk signs in as. See [the rights it needs](external-database.md#prepare-the-database). |
| `DUSK_DATABASE_PASSWORD` | with `external`, or the file | | The password of that user. |
| `DUSK_DATABASE_PASSWORD_FILE` | with `external`, or the password | | The path of a file that holds the password, instead of `DUSK_DATABASE_PASSWORD`. One line end at its end is not part of it. |
| `DUSK_DATABASE_TLS` | no | `prefer` | `prefer` encrypts when the server offers it, `require` never connects without encryption. Neither checks the certificate: see [TLS](external-database.md#tls). |
| `DUSK_SMTP_HOST` | no | | Host name of the mail server. With it set, the identity provider's mail, [invitation links](invitations.md) included, is [sent through it](image.md#mail). |
| `DUSK_SMTP_PORT` | no | `587` | Port of the mail server, from 1 to 65535. |
| `DUSK_SMTP_USER` | no | | User name at the mail server. |
| `DUSK_SMTP_PASSWORD` | no | | Password at the mail server. |
| `DUSK_SMTP_FROM` | no | `DUSK_SMTP_USER` when that is an address, else `dusk@<public host>` | Address that mail is sent from, also as `Name <address>`. |
| `DUSK_SMTP_MODE` | no | `starttls` | How to connect to the mail server: `starttls`, `tls` or `none`. |
| `DUSK_DEFAULT_LANGUAGE` | yes | | The default language: `en` or `nl`. It counts until an administrator has chosen one in Settings. See [Languages](languages.md). |
| `DUSK_LOG_LEVEL` | no | `info` | How much is logged: `error`, `warn`, `info`, `debug` or `trace`. See [Logs](#logs). |
| `DUSK_RECENT_SIGN_IN_MINUTES` | no | `15` | In minutes, from 1 to 720: how old a sign in may be for a sensitive action. See [Recent sign in](sign-in.md#recent-sign-in). |
| `DUSK_INVITE_WAIT_SECONDS` | no | `1800` | How long [`dusk invite`](image.md#invite-the-first-administrator) waits for the person, in seconds, from 1 to 1800. The default is 30 minutes. Only that command reads it. |

The server brings the database up to date at every start, and ends when it cannot: see
[Migrations](migrations.md) and [Upgrade](upgrade.md).
People [sign in](sign-in.md) at the public web address.

No other variable changes a setting: besides these, PostgreSQL, the identity provider and the
server get only `PATH`, `HOME` and `LANG` from the environment. The settings of the mail server and
of the database are for the server alone.

## A start that cannot succeed

When a required variable is missing or a value is not allowed, the start prints one line that names
the variable, and exits with code 1. Nothing else is started and no data is written. The line never
repeats the value. The same goes for an
[external database that cannot be used](external-database.md#a-start-that-stops).

A data folder that cannot be used stops the start too, with a line that names the folder and the
cause. When the folder cannot be written to, give the user that Dusk runs as the right to write to
it and to the folders in it. For another cause, such as a full disk, remove that cause. Then start
Dusk again. For a setup that fails later, see
[A first start that did not finish](image.md#a-first-start-that-did-not-finish).

## Logs

The server, PostgreSQL and the identity provider write to the container's standard output, so
`docker logs` shows all of them. No log file is written. Every line starts with the part that wrote
it: `dusk:`, `postgres:` or `rauthy:`.

The server writes one line for each request, with the method, the path, the status and the time it
took. It leaves out everything after the `?`, and writes `***` for a token that a link of the
identity provider has in its path:

```text
dusk: 2026-01-31T12:00:00.000000Z INFO GET /auth/v1/users/1a2b/reset/*** 200 1.4ms
```

`DUSK_LOG_LEVEL` applies to all three parts, with these limits, so that no level shows a secret:

- The server logs requests from `info` up.
- PostgreSQL's startup and shutdown lines appear at every level. It never logs the text of a
  statement.
- The identity provider goes no further than `info`, also at `debug` and `trace`, and it writes no
  access log of its own.

## The proxy in front

The image serves plain HTTP. Put a proxy in front of it that serves the public web address over
HTTPS and sets `X-Forwarded-For` to the address of the client, replacing what the client sent. The
identity provider reads the client's address from it.
