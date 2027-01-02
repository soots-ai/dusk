-- Checks: a safeguard applied to the whole organisation or to one record of the inventory, and
-- what a person found when they checked it there. Each has its row in resource_registry, with the
-- record type check.
CREATE TABLE safeguard_check (
    id uuid PRIMARY KEY,
    -- The registry reads a record's title under this name. A check is named after its safeguard,
    -- as that is called now, so nothing is kept here.
    title text NOT NULL DEFAULT '',
    safeguard_id uuid NOT NULL REFERENCES safeguard (id),
    -- NULL is the whole organisation.
    place_id uuid REFERENCES inventory_record (id),
    -- The answers are NULL until the safeguard is checked, which happens once.
    -- missing is not in place, partial partly so, present in place, inapplicable not applicable.
    in_place text CHECK (in_place IN
        ('unknown', 'missing', 'partial', 'present', 'inapplicable')),
    works text CHECK (works IN ('unknown', 'untested', 'ineffective', 'partial', 'effective')),
    why text,
    assessed_by uuid REFERENCES person (id),
    assessed_at timestamptz,
    applied_by uuid NOT NULL REFERENCES person (id),
    applied_at timestamptz NOT NULL DEFAULT now(),
    CHECK (num_nulls(in_place, works, why, assessed_by, assessed_at) IN (0, 5)),
    CHECK (in_place <> 'inapplicable' OR why <> '')
);
