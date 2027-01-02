-- The people whose passkeys an administrator reset and who have not signed in since. See
-- docs/sign-in.md.
CREATE TABLE passkey_reset (
    person_id uuid PRIMARY KEY REFERENCES person (id) ON DELETE CASCADE,
    -- The account that the new link sets up: only it can sign the person in. Empty until there is
    -- one, and then no account can.
    account text,
    -- Until when the link that was mailed or printed is valid. Empty while there is none.
    expires_at timestamptz
);
