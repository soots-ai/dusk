-- When the person used the passkey to sign in; empty when the sign in did not use it.
ALTER TABLE session ADD COLUMN passkey_at timestamptz;
