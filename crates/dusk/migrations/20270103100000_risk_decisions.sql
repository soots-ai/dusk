-- Management decisions on risks: a question that asks somebody to decide how to treat a risk, and
-- the decision once it is recorded. Each has its row in resource_registry, with the record type
-- risk_decision.
CREATE TABLE risk_decision (
    id uuid PRIMARY KEY,
    -- The question. The registry reads a record's title under this name.
    title text NOT NULL CHECK (title <> ''),
    -- A risk is asked about once: one request can be open, and a decision stands.
    risk_id uuid NOT NULL UNIQUE REFERENCES risk (id),
    asked_of uuid NOT NULL REFERENCES person (id),
    asked_by uuid NOT NULL REFERENCES person (id),
    asked_at timestamptz NOT NULL DEFAULT now(),
    -- The rest is NULL until the decision is recorded, which happens once.
    outcome text CHECK (outcome IN ('reduce', 'accept', 'share', 'avoid')),
    why text CHECK (why <> ''),
    decided_by uuid REFERENCES person (id),
    decided_at timestamptz,
    CHECK (num_nulls(outcome, why, decided_by, decided_at) IN (0, 4))
);
