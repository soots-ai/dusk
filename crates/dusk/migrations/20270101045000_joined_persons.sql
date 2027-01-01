-- The account at the identity provider that was made for the invitation. Only that account joins
-- with it. Invitations made before this column have none.
ALTER TABLE invitation ADD COLUMN account text;

-- How many passkeys the account had when the person joined.
ALTER TABLE person ADD COLUMN passkey_count integer;
