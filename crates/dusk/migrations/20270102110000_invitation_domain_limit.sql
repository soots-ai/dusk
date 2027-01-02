-- Whether invitations are limited to the organization's email domains. See docs/invitations.md.
ALTER TABLE organization ADD COLUMN limit_invitations boolean NOT NULL DEFAULT true;
