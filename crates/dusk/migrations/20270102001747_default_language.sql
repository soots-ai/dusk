-- The organization's default language, once an administrator has chosen it. See docs/languages.md.
CREATE TABLE default_language (
    -- One row at most. No row: nobody has chosen.
    only_row boolean PRIMARY KEY DEFAULT true CHECK (only_row),
    language text NOT NULL CHECK (language IN ('en', 'nl'))
);
