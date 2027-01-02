# Database migrations

Dusk applies its database migrations at every start, by itself. They are built into the program.
Each one is applied once, oldest first, and they only go forward: there are no down migrations.

The server serves its pages while it does this. When the database does not answer yet, it tries
again until it does. With an [external database](external-database.md#a-start-that-stops) a start
first checks that it can sign in. It is [ready](image.md#ready) once all migrations of the program are applied.

## What was applied

The table `_sqlx_migrations` in the database lists the applied migrations, each with its version
(the date and time in its file name), its description and the time it was applied
(`installed_on`):

```sh
docker exec dusk psql -c "SELECT version, description, installed_on FROM _sqlx_migrations ORDER BY version"
```

## Add a migration

Add one SQL file to `crates/dusk/migrations/` and build the server again. The name starts with the
date and time (UTC) at which you write it, as `YYYYMMDDHHMMSS_name.sql`, for example
`20270131120000_add_member.sql`. So two changes that each add a migration do not clash. A migration
that arrives in a later version with an earlier date than those already applied is applied too: it
must not count on running before the newer ones.

Never change or remove a file that was released. To change the database again, add another file.

The program works as the role [`dusk_app`](security-events.md#the-application-database-role), which
may read and change each new table that a migration creates in the schema `public`.

## When a migration fails

A migration runs in one transaction, unless its file starts with `-- no-transaction`, so a failed
one leaves nothing behind. The server writes one `ERROR` line that names it, with the SQLSTATE code
of PostgreSQL when there is one, and without the statement or the database's message. It keeps
serving its pages, but it is not ready: `/ready` and `dusk ready` name `database`. It tries again at
the next start.

The same happens when an applied migration was changed afterwards, and when the database has a
migration that the program does not have, as after going back to an older version.

## Sign in with psql

For an external database, run `psql` against your server. In the image the bundled PostgreSQL listens on its Unix socket only, and `psql` in the container needs no
password:

```sh
docker exec -it dusk psql
```

Without a folder for that socket (`/var/run/postgresql` cannot be written), PostgreSQL listens on
`127.0.0.1` port 5432 instead, and every sign in needs a password. The first start creates a random
one in the file `postgres-password` in `DUSK_DATA_DIR`, which only the user that runs Dusk can
read:

```sh
PGPASSWORD="$(cat "$DUSK_DATA_DIR/postgres-password")" psql -h 127.0.0.1 -U postgres
```

A data folder that was first started with a socket folder has no such password.
