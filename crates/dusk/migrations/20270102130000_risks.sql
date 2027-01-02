-- The risk register. Each risk has its row in resource_registry, with the record type risk. No
-- overall rating is kept: one that is shown follows from likelihood and impact.
CREATE TABLE risk (
    id uuid PRIMARY KEY,
    title text NOT NULL CHECK (title <> ''),
    description text NOT NULL,
    likelihood text NOT NULL CHECK (likelihood IN ('unknown', 'unlikely', 'possible', 'likely')),
    impact text NOT NULL CHECK (impact IN ('unknown', 'minor', 'serious', 'severe')),
    -- The supplier in the inventory that the risk was added from, if it was added from one.
    source_id uuid REFERENCES inventory_record (id),
    created_by uuid NOT NULL REFERENCES person (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    changed_by uuid NOT NULL REFERENCES person (id),
    changed_at timestamptz NOT NULL DEFAULT now()
);
