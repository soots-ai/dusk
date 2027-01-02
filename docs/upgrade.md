# Upgrade

A newer version of Dusk applies its [database migrations](migrations.md) by itself when it starts.
Upgrade by starting the newer image over the same data, after a backup. There are no downgrades.
This page does not cover a new major version of PostgreSQL or of the identity provider.

## Steps

The names are those of [Run](image.md#run).

1. Stop Dusk:

   ```sh
   docker stop dusk
   ```

2. [Back up](#back-up).
3. Start the newer image with the same volume and settings: remove the old container with
   `docker rm dusk` (without `-v`), then use the same `docker run` command with the newer image.
4. Check that it is [ready](image.md#ready):

   ```sh
   docker exec dusk dusk ready
   ```

   `docker logs dusk` then has the line `the database is up to date`.

## Back up

Back up with Dusk stopped. A backup holds the data, keys and secrets: keep it as secret as the data.

With the **bundled database**, back up the whole data folder. This writes the volume `dusk-data` to
the file `dusk-data.tar` in the current folder, which only `root` can read:

```sh
docker run --rm --user 0 -v dusk-data:/var/lib/dusk:ro -v "$PWD":/backup --entrypoint sh dusk:dev \
  -c 'umask 077 && tar -C /var/lib/dusk -cf /backup/dusk-data.tar .'
```

With an **external database**, back up the database and the folder `identity` in `DUSK_DATA_DIR`,
at the same moment: see [External database](external-database.md#back-up).

## When the upgrade fails

The migrations of one start are applied all together or not at all. When one fails, the start
prints a line that starts with `dusk:` and names it, changes nothing in the database and ends with
code 1. The container stops, and `dusk ready` never says `ready`. The identity provider does not
get the newer version's settings.

Start the earlier image again with the same volume and settings. It works with the data as it was.
With a restart policy, stop the container first.

[When a migration fails](migrations.md#when-a-migration-fails) says what else the line can tell.

## An older image

An image that is older than the data does not start: it prints that the database is from a newer
version of Dusk, changes nothing and ends with code 1. Start the newer image again. To go back to
an earlier version after an upgrade that worked, restore the backup that you made before it.
