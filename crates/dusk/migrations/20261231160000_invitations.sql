-- An invitation to join the organization.
CREATE TABLE invitation (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    email text NOT NULL,
    becomes_first_administrator boolean NOT NULL DEFAULT false,
    delivery_command text,
    status text NOT NULL,
    expires_at timestamptz NOT NULL
);

-- A person who was invited and has not joined yet.
CREATE TABLE pending_person (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    invitation_id uuid NOT NULL REFERENCES invitation (id)
);
