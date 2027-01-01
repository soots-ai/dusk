-- The application database role. The program signs in as the owner of the database, who applies
-- the migrations, and works as this role. A role belongs to the whole PostgreSQL cluster, so it
-- can be there already. See docs/security-events.md.
DO $$
BEGIN
    CREATE ROLE dusk_app NOLOGIN;
EXCEPTION
    WHEN duplicate_object OR unique_violation THEN NULL;
END
$$;

-- An owner who is no superuser needs this to work as the role.
DO $$
BEGIN
    IF NOT pg_has_role('dusk_app', 'SET') THEN
        GRANT dusk_app TO CURRENT_USER;
    END IF;
END
$$;

-- The role works with every table, also those of later migrations, but only reads which
-- migrations are applied.
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO dusk_app;
REVOKE INSERT, UPDATE, DELETE ON _sqlx_migrations FROM dusk_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO dusk_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT USAGE, SELECT ON SEQUENCES TO dusk_app;

-- The security events: a chain in which each event's hash covers the one before.
CREATE TABLE security_event (
    sequence bigint PRIMARY KEY,
    occurred_at timestamptz NOT NULL,
    -- No reference to person: an event stays as it was written.
    actor_id uuid,
    initiator_id uuid,
    action text NOT NULL,
    policy_version text NOT NULL,
    payload_hash bytea NOT NULL,
    previous_hash bytea NOT NULL,
    hash bytea NOT NULL
);

CREATE TABLE security_event_payload (
    sequence bigint PRIMARY KEY REFERENCES security_event (sequence),
    content text NOT NULL
);

-- Of these two the role only reads and adds.
REVOKE ALL ON security_event, security_event_payload FROM dusk_app;
GRANT SELECT, INSERT ON security_event, security_event_payload TO dusk_app;
