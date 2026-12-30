# The Dusk image

One image runs the Dusk server, PostgreSQL 17 and the Rauthy identity provider. Only the Dusk
server is reachable from outside, over plain HTTP on port 8080; it forwards `/auth/v1/` to Rauthy.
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
docker run -d --name dusk -p 8080:8080 -v dusk-postgres:/var/lib/postgresql/data -v dusk-rauthy:/var/lib/rauthy dusk:dev
```

The database is in the volume `dusk-postgres`; the identity provider's store, keys and secrets are
in `dusk-rauthy`. On its first start the identity provider writes the password of `admin@localhost`
to the container log, once. It names itself `http://localhost:8080/auth/v1/`, as set in
`image/rauthy.toml`.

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
docker run -d --name dusk-offline --network none -v dusk-offline-postgres:/var/lib/postgresql/data -v dusk-offline-rauthy:/var/lib/rauthy dusk:dev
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

It needs no environment variables. `--identity-provider` is where an identity provider listens for
plain HTTP.
