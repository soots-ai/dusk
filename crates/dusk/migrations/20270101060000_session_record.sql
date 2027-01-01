-- The record of a session: when it was issued, last seen and due for renewal at the identity
-- provider, how the person signed in, the identity provider's session, and when and why it ended.
ALTER TABLE session
    ADD COLUMN issued_at timestamptz,
    ADD COLUMN last_seen_at timestamptz,
    -- A session from before has no refresh token: it is due at once and then ends.
    ADD COLUMN renew_at timestamptz NOT NULL DEFAULT now(),
    ADD COLUMN auth_methods text[] NOT NULL DEFAULT '{}',
    ADD COLUMN provider_session text,
    ADD COLUMN ended_at timestamptz,
    ADD COLUMN end_reason text;

UPDATE session SET issued_at = expires_at - interval '12 hours';
UPDATE session SET last_seen_at = issued_at;
UPDATE session SET ended_at = LEAST(expires_at, now()), end_reason = 'earlier_version' WHERE ended;

ALTER TABLE session
    ALTER COLUMN issued_at SET NOT NULL,
    ALTER COLUMN last_seen_at SET NOT NULL,
    ALTER COLUMN renew_at DROP DEFAULT,
    ADD CONSTRAINT session_ended_with_reason CHECK ((ended_at IS NULL) = (end_reason IS NULL)),
    DROP COLUMN ended;
