# Tools to check Dusk

Start Dusk's services from built programs, take a person through invitation, passkey and sign in
in a headless browser with a virtual authenticator, and read the database.

## Needed

- A folder with the built `dusk` program, such as `target/release` after the
  [build](../../docs/build.md).
- On `PATH`: PostgreSQL 17 (`initdb`, `postgres`, `pg_isready`, `psql`), Rauthy 0.38.5
  (`rauthy`), `chrome-headless-shell` and Python 3. Only its standard library is used.
- A user other than root: PostgreSQL does not run as root.

Nothing else of the repository is used, so this folder also works as a copy elsewhere. Run the
examples below from inside it, in this order.

## Start the services

```sh
./verify start ../../target/release
```

The argument is the folder of the programs: give another one to check another build. PostgreSQL,
Rauthy and Dusk run on free ports of 127.0.0.1, each time with empty data and new secrets. They
keep running until `stop`. The command prints where the server is and where the logs are.

Only one run works at a time: the product fixes the port of its mail drop, 8025.

## Invite a person

```sh
./verify invite first@example.test
```

Runs `dusk invite`, which prints the link and keeps waiting for the person. The first person who
joins is the administrator.

## Finish the passkey step

```sh
./verify passkey first@example.test
```

Opens the person's link and makes a passkey with a virtual authenticator.

## Sign in

```sh
./verify signin first@example.test
```

Signs in at the identity provider with that passkey, and prints what the page then shows.

## Open a page as that person

```sh
./verify open first@example.test /
```

Prints the path the browser ended at, the title, whether the page says that the server can't be
reached, the answer of `/api/session` and the page's text. Add `--screenshot page.png` for a
picture of 1440 by 900 pixels.

The browser reaches the server at `https://dusk.test`, which only exists for these tools: each
browser command serves HTTPS in front of the server with a certificate made at `start`.

## Query the database

```sh
./verify query "SELECT email, status, passkey_count FROM person"
```

Runs the SQL with `psql` and prints the result.

## Stop everything

```sh
./verify stop
```

Stops every process and removes all data. The data of a run is in `dusk-verify-<user id>` in the
temporary folder (`TMPDIR`).

## Signed in pages for the mockup check

`./visual-session` is for a program, which speaks to it on standard input and output:

1. At start it starts a PostgreSQL of its own and prints one line,
   `{"args":[...],"env":{...}}`.
2. Start the server as `dusk --listen <address:port>` followed by `args`, with `env` added to the
   environment. Use `args` instead of other arguments, not after them: `dusk` takes each argument
   once.
3. Once the server serves and has applied its migrations, write the line `ready <url>`. It adds a
   person with the role owner and a session that needs no renewal, and prints
   `{"cookies":[{"name":"...","value":"..."}]}`.
4. Close its input. It stops PostgreSQL and removes its data.

It needs no identity provider: while it runs, it answers the server's question about the test
person's account itself. Several can run at the same time.

## Keep in step with the image

`verify` starts the identity provider as [`image/start.sh`](../../image/start.sh) does at a first
start, with its own copy of [`image/rauthy.toml`](../../image/rauthy.toml). A change there to the
settings, the API keys or Dusk's client belongs in `verify` too.
