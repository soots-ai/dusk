# Self hosting

From a clean machine to a first sign in, and then how to keep Dusk running. One container holds
the Dusk server, PostgreSQL 17 and the Rauthy identity provider: see [The image](image.md).

## What you need

- An x86-64 machine with Docker.
- A checkout of the Dusk sources. No image is published: you build it.
- A network for the build, which downloads the base images and the Rust dependencies. The running
  container needs none, unless you use a mail server or a database of your own.
- A host name, and a [proxy](#https-and-the-public-address) that serves it over HTTPS with a
  certificate that browsers trust.
- A device that can hold a passkey and checks that it is you: a computer or phone with a
  fingerprint, face or screen lock PIN, or a security key with a PIN.

A mail server is [optional](#mail-or-none).

## HTTPS and the public address

Choose the public address first, such as `https://dusk.example.org`: `https`, a host name, an
optional port and no path. **Keep it for the life of the deployment.** Passkeys are tied to it, so
it cannot be changed later. In the commands below, put your own address in place of
`https://dusk.example.org` and your own email address in place of `first@example.org`.

The container serves plain HTTP, and only your proxy should reach that port. The proxy must:

- serve the public address over HTTPS;
- forward every request to the port of the container, unchanged apart from the header below;
- set `X-Forwarded-For` to the address of the client, **replacing** what the client sent
  ([why](configuration.md#the-proxy-in-front)).

## Build the image

From the root of the checkout:

```sh
docker build -t dusk:dev .
```

## Run it

```sh
docker run -d --name dusk --restart unless-stopped -p 127.0.0.1:8080:8080 \
  -v dusk-data:/var/lib/dusk \
  -e DUSK_PUBLIC_URL=https://dusk.example.org -e DUSK_PORT=8080 -e DUSK_DATA_DIR=/var/lib/dusk \
  -e DUSK_DATABASE=bundled -e DUSK_DEFAULT_LANGUAGE=en dusk:dev
```

`-p 127.0.0.1:8080:8080` opens the port to this machine only, for a proxy that runs on it. For a
proxy elsewhere, publish the port on an address that only the proxy can reach.

`DUSK_DEFAULT_LANGUAGE` is `en` or `nl`. Every variable is in [Configuration](configuration.md),
and a PostgreSQL server of your own in [External database](external-database.md). Settings are read
at the start. To change one, run `docker stop dusk` and `docker rm dusk`, then the command above
with the new value. The data stays.

Wait until Dusk is ready:

```sh
docker exec dusk dusk ready
```

It prints `ready` and exits with code 0. Until then it exits with code 1 and says what is not ready,
so run it again after a moment. If it stays that way, read `docker logs dusk` and see
[A first start that did not finish](image.md#a-first-start-that-did-not-finish).

## Invite the first administrator

```sh
docker exec dusk dusk invite first@example.org
```

It prints a link that works once, says when it expires and waits. Leave it running. No mail is
sent.

1. Open the link on the device that will hold the passkey.
2. Pick **Passkey**, type a name for the passkey and press **Register**. Confirm on the device.
   The page says that it was successful (it speaks of a password, but you made none) and goes on
   by itself after a few seconds.
3. At the sign in page, type the invited email address, press **Login** and confirm on the device
   again.

You are signed in and see the Overview, and the command says that you made a passkey. For a new
link, and for how long a link lasts, see
[Invite the first administrator](image.md#invite-the-first-administrator).

Then [set up the organization](organization.md#set-it-up) and
[invite others](invitations.md), a second administrator first.

## Mail, or none

Without a mail server nothing is sent, and `dusk invite` prints each link. For the people you
invite later, **Settings, Invitations** shows the command to run for each.

With a mail server, invitations are mailed. Add `-e` with `DUSK_SMTP_HOST` to the
[run command](#run-it), and as needed `DUSK_SMTP_PORT` (default `587`), `DUSK_SMTP_MODE`
(`starttls`, the default, `tls` or `none`), `DUSK_SMTP_USER`, `DUSK_SMTP_PASSWORD` and
`DUSK_SMTP_FROM`. The first administrator still gets their link from `dusk invite`. See
[Mail](image.md#mail).

## Where the data is

In the Docker volume `dusk-data`, which the container sees as `/var/lib/dusk`:

- `postgres`: the bundled database;
- `identity`: the identity provider's folder, with its store of accounts and passkeys, its keys and
  its secrets.

Removing the container keeps the volume. Removing the volume deletes everything. With an external
database there is no `postgres` folder: that data is on your server.

## Restart

```sh
docker stop dusk
docker start dusk
```

The data is kept. `docker exec dusk dusk ready` tells when Dusk is ready again. After a crash or a
restart of the machine, Docker starts the container by itself, unless you had stopped it.

`docker logs dusk` shows what happens: see [Logs](configuration.md#logs). An administrator who lost
their passkeys gets back in with [`dusk recover`](image.md#recover-an-administrator).

## Back up

Back up the whole data folder, so the database and the identity provider's folder match. Stop Dusk
first: do not copy a running database.

```sh
docker stop dusk
(umask 077 && docker run --rm --user root -v dusk-data:/var/lib/dusk --entrypoint tar dusk:dev \
  -C /var/lib/dusk -cf - . > dusk-backup.tar)
docker start dusk
```

Check that the file can be read to its end (this prints nothing):

```sh
tar -tf dusk-backup.tar > /dev/null
```

The backup keeps the owner and the permissions of every file, which a restore needs. It holds the
keys, the secrets and all records, so keep it, and every copy, as secret as the data itself. The
next backup under this name replaces it, so copy it elsewhere first.

With an external database, follow [its backup](external-database.md#back-up) instead.

### Restore

This **deletes what is in the volume now** and puts the backup in its place. On a new machine,
build the image first and leave out the first three commands.

```sh
docker stop dusk
docker rm dusk
docker volume rm dusk-data
docker run --rm -i --user root -v dusk-data:/var/lib/dusk --entrypoint tar dusk:dev \
  -C /var/lib/dusk -xpf - < dusk-backup.tar
```

Then use the [run command](#run-it) again, with the same public address.

## Upgrade

Bring the checkout to the newer version. Build the image while Dusk keeps running, then stop it,
back it up and remove the container. Do not go on when the backup fails.

```sh
docker build -t dusk:dev .
docker stop dusk
(umask 077 && docker run --rm --user root -v dusk-data:/var/lib/dusk --entrypoint tar dusk:dev \
  -C /var/lib/dusk -cf - . > dusk-backup.tar)
docker rm dusk
```

Then use the [run command](#run-it) again and wait until `docker exec dusk dusk ready` prints
`ready`. The database is brought up to date by itself at the start: see
[Migrations](migrations.md). With an external database,
[back that up](external-database.md#back-up) too, while Dusk is stopped.

An older version does not work on upgraded data: when the newer one changed the database, the
older one is not ready, and `dusk ready` names `database`. So going back takes the backup from
before the upgrade: build the older version from its checkout, then [restore](#restore). What was
done after the backup is lost.

An upgrade does not add what only a first start makes, such as a key that an early version did not
have: see [API keys](image.md#api-keys).
