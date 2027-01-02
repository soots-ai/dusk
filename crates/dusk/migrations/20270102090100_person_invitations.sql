-- What an invitation made in the settings says besides the address: the name, the role the person
-- is invited with, and who made it when. Invitations of the first administrator have none of it.
-- A removed invitation keeps its address, so that its security events can still name it.
ALTER TABLE invitation
    ADD COLUMN name text,
    ADD COLUMN role text CHECK (role IN ('administrator', 'owner', 'member', 'viewer')),
    ADD COLUMN invited_by uuid REFERENCES person (id) ON DELETE SET NULL,
    ADD COLUMN invited_at timestamptz;

-- One open invitation for an address.
CREATE UNIQUE INDEX invitation_one_open ON invitation (email)
    WHERE NOT becomes_first_administrator AND status IN ('pending', 'expired');
