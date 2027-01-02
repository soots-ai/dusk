-- The procedures that are started from an installed pack. Each has its row in resource_registry,
-- with the record type procedure, and its owner there.
CREATE TABLE procedure (
    id uuid PRIMARY KEY,
    -- The name of the procedure.
    title text NOT NULL CHECK (title <> ''),
    -- The pack it started from, and the version of the pack at that moment.
    pack text NOT NULL REFERENCES installed_pack (pack),
    pack_version text NOT NULL,
    sponsor_id uuid REFERENCES person (id),
    -- The answers to the questions of the pack, each with the texts that were answered.
    answers jsonb NOT NULL,
    -- The phases and work packages of the pack as it was.
    plan jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

-- What a person filled in before creating a procedure. It is no record of its own.
CREATE TABLE procedure_draft (
    person_id uuid NOT NULL REFERENCES person (id),
    pack text NOT NULL REFERENCES installed_pack (pack),
    -- The chosen answer of each question, by the id of the question.
    answers jsonb NOT NULL,
    step smallint NOT NULL CHECK (step IN (1, 2)),
    name text NOT NULL,
    sponsor_id uuid REFERENCES person (id),
    saved_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (person_id, pack)
);
