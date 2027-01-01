-- A person of the organization. Only an active one has access.
CREATE TABLE person (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    email text NOT NULL,
    status text NOT NULL CHECK (status IN ('active', 'suspended', 'removed'))
);

-- The account at an identity provider with which a person signs in. A person is found by issuer
-- and subject together, never by email address.
CREATE TABLE person_identity (
    issuer text NOT NULL,
    subject text NOT NULL,
    person_id uuid NOT NULL REFERENCES person (id) ON DELETE CASCADE,
    PRIMARY KEY (issuer, subject)
);

-- A signed in browser. Its cookie holds a random value, of which only the hash is here. The
-- tokens of the identity provider never leave the server.
CREATE TABLE session (
    token_hash bytea PRIMARY KEY,
    issuer text NOT NULL,
    subject text NOT NULL,
    person_id uuid NOT NULL REFERENCES person (id) ON DELETE CASCADE,
    access_token text NOT NULL,
    id_token text NOT NULL,
    refresh_token text,
    -- Set when the session was refused for good: it does not come back.
    ended boolean NOT NULL DEFAULT false,
    expires_at timestamptz NOT NULL
);
