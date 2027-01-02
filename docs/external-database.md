# External database

With `DUSK_DATABASE=external` Dusk keeps its data in a PostgreSQL 17 server of your own. The
PostgreSQL in the image is then not started, and no folder for it is made in `DUSK_DATA_DIR`. The
identity provider keeps its own store in the data folder as before.

Dusk does not move data from the bundled database to an external one, and it works with no other
database product.

## Settings

| Variable | Default | Meaning |
|---|---|---|
| `DUSK_DATABASE_HOST` | none, required | Host name or address of the server. |
| `DUSK_DATABASE_PORT` | `5432` | Its port, from 1 to 65535. |
| `DUSK_DATABASE_NAME` | none, required | The database. |
| `DUSK_DATABASE_USER` | none, required | The user that Dusk signs in as. |
| `DUSK_DATABASE_PASSWORD` | none | The password of that user. |
| `DUSK_DATABASE_PASSWORD_FILE` | none | The path of a file that holds the password. One line end at its end is not part of it. |
| `DUSK_DATABASE_TLS` | `prefer` | `prefer` or `require`: see [TLS](#tls). |

Set either `DUSK_DATABASE_PASSWORD` or `DUSK_DATABASE_PASSWORD_FILE`, not both. The file must be
readable by the user that runs Dusk, which in the image is `999`. The password is in no log.

```sh
docker run -d --name dusk -p 8080:8080 -v dusk-data:/var/lib/dusk \
  -v /path/to/password-file:/run/secrets/dusk-database:ro \
  -e DUSK_PUBLIC_URL=https://dusk.example.org -e DUSK_PORT=8080 -e DUSK_DATA_DIR=/var/lib/dusk \
  -e DUSK_DEFAULT_LANGUAGE=en -e DUSK_DATABASE=external \
  -e DUSK_DATABASE_HOST=db.example.org -e DUSK_DATABASE_NAME=dusk -e DUSK_DATABASE_USER=dusk \
  -e DUSK_DATABASE_PASSWORD_FILE=/run/secrets/dusk-database dusk:dev
```

[`dusk ready`](image.md#ready), [`dusk invite`](image.md#invite-the-first-administrator),
[`dusk recover`](image.md#recover-an-administrator) and
[`dusk verify`](security-events.md#check-a-checkpoint-with-dusk) read the same settings, so
`docker exec` needs nothing more. With a setting that is missing or not allowed they say so and
end with code 1, `dusk verify` with code 2. `dusk catalog` and `dusk vet` do not look at them.

## Prepare the database

Run this once on your server, as an administrator of it, with `psql`:

```sql
CREATE ROLE dusk LOGIN CREATEROLE PASSWORD 'choose-a-password';
CREATE DATABASE dusk OWNER dusk;
REVOKE CONNECT ON DATABASE dusk FROM PUBLIC;
```

In the password, write a single quote twice (`''`). The database starts empty and uses the
encoding `UTF8`.

The user needs these rights, and no superuser:

- `LOGIN` with a password.
- It owns the database: Dusk creates and changes its own tables in it.
- `CREATEROLE`, for the first start only. Dusk then creates the role
  [`dusk_app`](security-events.md#the-application-database-role), makes the user a member of it and
  does its daily work as that role, which can only add to the tables of security events and
  checkpoints. After the first start you may take the right away with
  `ALTER ROLE dusk NOCREATEROLE;`.

The role `dusk_app` belongs to the whole server. When the server already has it, for example for
another Dusk, also run `GRANT dusk_app TO dusk;` before the first start. Every member of that role
can change Dusk's data in each database that it can connect to, which is why the lines above take
`CONNECT` away from everybody else.

Dusk sets its role when a connection starts, so let it connect to PostgreSQL itself, not through a
connection pooler.

At every start Dusk brings the database up to date: see [Migrations](migrations.md). Before you
start a newer version, read [Upgrade](upgrade.md).

## TLS

- `prefer`: the connection is encrypted when the server offers TLS, and not encrypted otherwise.
- `require`: Dusk never connects without encryption. A server without TLS is refused.

Neither checks the server's certificate: not who signed it, not that it is for the host in
`DUSK_DATABASE_HOST`, and not that it is still valid. So `require` keeps others from reading the
traffic, but not from posing as your server. Use a network that you trust between Dusk and the
database.

## A start that stops

Before anything is created or started, Dusk signs in to the database once. A server that does not
answer is tried for 30 seconds. When the sign in does not work, the start prints one line that
names the setting to fix, without its value, and ends with code 1.

A server that answers but takes no connection now, for example because it has too many or is still
starting, is tried for 30 seconds too. The line then gives its SQLSTATE code instead.

After the sign in, a start also stops with code 1 when a [migration](migrations.md) cannot be
applied, for example for a missing right, or when the database is from a newer version of Dusk. It
changes nothing in the database: see [When a migration fails](migrations.md#when-a-migration-fails).

A database that stops answering later does not stop Dusk: [`dusk ready`](image.md#ready) names
`database` until it answers again.

## Back up

Back up both, at the same moment and with Dusk stopped, so that they match:

- the external database, for example with
  `pg_dump --host=db.example.org --username=postgres --format=custom --file=dusk.dump dusk`;
- the folder `identity` in `DUSK_DATA_DIR`, with the owners and permissions of its files. It holds
  the identity provider's store, keys and secrets, among them the accounts and passkeys.

Keep the backup as secret as the data. A dump of one database does not hold the server's roles. To
restore on a new server, make them first, then restore the dump as an administrator:

```sql
CREATE ROLE dusk LOGIN PASSWORD 'choose-a-password';
CREATE ROLE dusk_app NOLOGIN;
GRANT dusk_app TO dusk;
CREATE DATABASE dusk OWNER dusk;
REVOKE CONNECT ON DATABASE dusk FROM PUBLIC;
```

```sh
pg_restore --host=db.example.org --username=postgres --dbname=dusk dusk.dump
```
