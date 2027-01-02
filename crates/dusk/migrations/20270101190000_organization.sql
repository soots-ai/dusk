-- The one organization of the deployment, from Finish setup on. See docs/organization.md.
CREATE TABLE organization (
    -- The key that keeps it at one row.
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    name text NOT NULL CHECK (name <> ''),
    domains text[] NOT NULL CHECK (cardinality(domains) > 0),
    -- No reference to person: who completed it stays as it was written.
    completed_by uuid NOT NULL,
    completed_at timestamptz NOT NULL DEFAULT now()
);

-- A paused setup or change: nothing in it counts until Finish setup.
CREATE TABLE organization_setup (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    name text NOT NULL CHECK (name <> ''),
    domains text[] NOT NULL CHECK (cardinality(domains) > 0),
    step smallint NOT NULL CHECK (step IN (1, 2)),
    saved_by uuid NOT NULL,
    saved_at timestamptz NOT NULL DEFAULT now()
);
