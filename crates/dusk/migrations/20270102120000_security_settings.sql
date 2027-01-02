-- The organization's security settings, which an administrator changes. See docs/sign-in.md.
CREATE TABLE security_settings (
    -- One row, which is there from the start with the defaults.
    only_row boolean PRIMARY KEY DEFAULT true CHECK (only_row),
    mfa_required boolean NOT NULL DEFAULT true,
    strict_confirmation boolean NOT NULL DEFAULT false,
    -- How long a new session lasts at most.
    session_hours integer NOT NULL DEFAULT 12 CHECK (session_hours IN (8, 12, 24, 168)),
    -- When MFA was last turned on again, in seconds since 1970; empty when it never was.
    mfa_since bigint
);
INSERT INTO security_settings DEFAULT VALUES;
