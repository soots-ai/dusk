-- A session that was signed out, until the identity provider has ended its side too.
ALTER TABLE session ADD COLUMN provider_end_due boolean NOT NULL DEFAULT false;
