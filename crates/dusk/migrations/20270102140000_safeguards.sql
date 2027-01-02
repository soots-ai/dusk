-- Safeguards: what the organization does, or wants to do, to manage a risk. Each has its row in
-- resource_registry, with the record type safeguard.
CREATE TABLE safeguard (
    id uuid PRIMARY KEY,
    title text NOT NULL CHECK (title <> ''),
    area text NOT NULL CHECK (area IN ('preventive', 'operational', 'organisational')),
    -- What would show that it is in place and works.
    criteria text NOT NULL,
    created_by uuid NOT NULL REFERENCES person (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    changed_by uuid NOT NULL REFERENCES person (id),
    changed_at timestamptz NOT NULL DEFAULT now()
);

-- Which safeguards address which risks. A safeguard can address several risks, and a risk can
-- have several safeguards.
CREATE TABLE risk_safeguard (
    risk_id uuid NOT NULL REFERENCES risk (id),
    safeguard_id uuid NOT NULL REFERENCES safeguard (id),
    PRIMARY KEY (risk_id, safeguard_id)
);

CREATE INDEX risk_safeguard_safeguard ON risk_safeguard (safeguard_id);
