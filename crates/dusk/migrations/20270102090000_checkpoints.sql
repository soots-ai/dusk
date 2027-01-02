-- The exported checkpoints of the chain of security events. See docs/security-events.md.
CREATE TABLE checkpoint (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    sequence bigint NOT NULL,
    hash bytea NOT NULL,
    exported_at timestamptz NOT NULL,
    -- No reference to person: a checkpoint stays as it was written.
    exported_by uuid NOT NULL
);

-- The application role only reads and adds.
REVOKE ALL ON checkpoint FROM dusk_app;
GRANT SELECT, INSERT ON checkpoint TO dusk_app;
