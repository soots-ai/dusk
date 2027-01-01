# Refusals

The server is the guard: it asks the policy interface for every action that takes a capability,
whatever a page shows or hides. A refusal says who can do the action and never names the
capability.

| The person | Answer |
| --- | --- |
| may not do the action | 403 with `{"reason":"not_allowed","who":["administrator","owner"]}`: the roles that can |
| may not view the record | 404 `Not found.`, the same answer as for a record that does not exist |
| is not signed in | as `GET /api/session`, such as 401 with `{"reason":"none"}` |

Each of the first two is one [security event](security-events.md): the acting person, the
capability's key as the action key, the version of the policies, and the payload
`{"outcome":"denied"}`. A request without a session, a record that does not exist and a record
left out of a list are not refusals and give no event. When the policy engine fails, the action is
refused and recorded in the same way.

For a developer: an endpoint asks through `Guard` in `crates/dusk/src/refusal.rs`, which decides,
records and answers. It does not ask the policy interface or `registry::resolve` itself, which do
not record.

## Try a refusal

Opening a [section of the settings](sign-in.md#what-a-person-sees) asks for a capability. To try
more, a **test build** has routes that do nothing. It is built
with the Cargo feature `test-routes`, which is off by default; never release a build that has it.
With what [the build](build.md) needs:

```sh
cargo build --release --locked --offline --package dusk --features test-routes
```

Start that `dusk` as usual and sign in. It serves these addresses too:

| Address | Takes | When allowed |
| --- | --- | --- |
| `POST /api/test/invite` | `invite_person` | 200 |
| `GET /api/test/records/<id>` | `view` | 200 with the record's title |
| `POST /api/test/records/<id>/edit` | `edit_records` | 200 |
| `POST /api/test/engine-error` | `invite_person`, and the policy engine fails on it | never |

This SQL adds a record with a title and prints its id. Run it with `psql` on Dusk's database, as
its owner (without a container, [sign in with psql](migrations.md#sign-in-with-psql)):

```sql
CREATE TABLE IF NOT EXISTS test_record (id uuid PRIMARY KEY, title text NOT NULL);
GRANT SELECT ON test_record TO dusk_app;
WITH added AS (
    INSERT INTO test_record (id, title) VALUES (gen_random_uuid(), 'Quarterly review')
    RETURNING id
)
INSERT INTO resource_registry (record_type, record_id, workspace_id, owner_id)
SELECT 'test_record', id, gen_random_uuid(), gen_random_uuid() FROM added
RETURNING record_id;
```
