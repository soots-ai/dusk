# The Dusk image

One image runs the Dusk server, PostgreSQL 17 and the Rauthy identity provider. Only the Dusk
server is reachable from outside, over plain HTTP; it forwards `/auth/v1/` to Rauthy.
Put a proxy in front of it for HTTPS. The container runs as an ordinary user and needs no network
access.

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

Every variable is described in [Configuration](configuration.md). The database and the identity
provider's store, keys and secrets are in the volume `dusk-data`. The identity provider names itself
after `DUSK_PUBLIC_URL`, here `https://dusk.example.org/auth/v1/`.

## The administrator of the identity provider

The first start creates the account `admin@localhost` with a random password. It is not in the log.
Read it from the data volume:

```sh
docker exec dusk cat /var/lib/dusk/identity/admin-password
```

Sign in at `<DUSK_PUBLIC_URL>/auth/v1/admin`, here `https://dusk.example.org/auth/v1/admin`, through
[the proxy in front](configuration.md#the-proxy-in-front): the identity provider refuses a sign in
from any other address. Before it opens the administrator page it asks you to register a passkey.
Then change the password. The file keeps the first password only, so delete it afterwards:

```sh
docker exec dusk rm /var/lib/dusk/identity/admin-password
```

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

The database answers once all [migrations](migrations.md) are applied, which the server does at
every start. It prints `ready` and exits with code 0. Otherwise it exits with code 1 and names only the parts that
do not answer, for example `not ready: database, identity provider`. The same answer is at
`/ready`, without signing in: status 200 when ready and 503 when not.

```sh
curl -s -w '%{http_code}\n' http://127.0.0.1:8080/ready
```

A part that is starting or hangs is named. A part that ends stops the whole container, so that a
restart policy can act: then nothing answers.

## Data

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

With these two arguments it serves only, and it reads three environment variables, all optional:
[`DUSK_LOG_LEVEL`](configuration.md#logs), [`DUSK_DEFAULT_LANGUAGE`](languages.md) and
`DUSK_DATA_DIR`. The server and `dusk ready` look in `DUSK_DATA_DIR` for the file
`postgres-password` when `--database` is left out and PostgreSQL listens on `127.0.0.1`: see
[Sign in with psql](migrations.md#sign-in-with-psql).
`--identity-provider` is where an identity provider listens for plain HTTP. `/ready` also checks a
database: `--database` takes its address, such as
`postgres://user:password@127.0.0.1:5432/dusk`, and left out it is the PostgreSQL of the image.
The server applies its [migrations](migrations.md) to that database.
`dusk ready` with the same arguments checks this server. Without arguments it is the entry point of
the image: it takes the settings in [Configuration](configuration.md) and runs PostgreSQL and Rauthy
too, both of which must be on the `PATH`.
