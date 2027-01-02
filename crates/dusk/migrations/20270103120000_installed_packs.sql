-- The bundled procedure packs that are installed. Each has its row in resource_registry, with the
-- record type procedure_pack.
CREATE TABLE installed_pack (
    id uuid PRIMARY KEY,
    -- Which of the bundled packs it is. A pack is installed once.
    pack text NOT NULL UNIQUE,
    -- The name of the pack.
    title text NOT NULL CHECK (title <> ''),
    version text NOT NULL,
    author text NOT NULL,
    -- The description in each language of the pack, by the code of the language.
    description jsonb NOT NULL,
    installed_by uuid NOT NULL REFERENCES person (id),
    installed_at timestamptz NOT NULL DEFAULT now()
);
