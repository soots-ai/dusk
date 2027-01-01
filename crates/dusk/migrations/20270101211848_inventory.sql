-- The records of the inventory register: one table for every kind. Each has its row in
-- resource_registry, with the kind as the record type.
CREATE TABLE inventory_record (
    id uuid PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('system', 'third_party', 'data', 'operation')),
    name text NOT NULL CHECK (name <> ''),
    -- The registry reads a record's title under this name.
    title text NOT NULL GENERATED ALWAYS AS (name) STORED,
    description text NOT NULL,
    criticality text NOT NULL CHECK (criticality IN ('high', 'medium', 'low', 'unknown')),
    lifecycle text NOT NULL CHECK (lifecycle IN ('planned', 'in_use', 'retired')),
    created_by uuid NOT NULL REFERENCES person (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    changed_by uuid NOT NULL REFERENCES person (id),
    changed_at timestamptz NOT NULL DEFAULT now()
);
