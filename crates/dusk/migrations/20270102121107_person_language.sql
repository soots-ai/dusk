-- The language a person chose for themselves. Empty: the organization's default counts. See
-- docs/languages.md.
ALTER TABLE person ADD COLUMN language text CHECK (language IN ('en', 'nl'));
