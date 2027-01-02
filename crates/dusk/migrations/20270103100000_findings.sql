-- Findings: what a check found short. A check whose result is not in place or weak has one. Each
-- has its row in resource_registry, with the record type finding.
CREATE TABLE finding (
    id uuid PRIMARY KEY,
    -- The registry reads a record's title under this name. A finding is named after its result and
    -- its safeguard, in the language of who reads it, so nothing is kept here.
    title text NOT NULL DEFAULT '',
    check_id uuid NOT NULL UNIQUE REFERENCES safeguard_check (id),
    severity text NOT NULL CHECK (severity IN ('high', 'medium', 'low')),
    -- NULL while no task has been made for it. It has at most one, and a task follows up at most
    -- one finding.
    task_id uuid UNIQUE REFERENCES task (id),
    -- NULL while it is open.
    closed_by uuid REFERENCES person (id),
    closed_at timestamptz,
    created_by uuid NOT NULL REFERENCES person (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    changed_by uuid NOT NULL REFERENCES person (id),
    changed_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((closed_by IS NULL) = (closed_at IS NULL)),
    CHECK (closed_at IS NULL OR task_id IS NOT NULL)
);

-- The checks that fell short before there were findings get theirs, as of the day they were
-- checked.
WITH short AS (
    SELECT gen_random_uuid() AS id, id AS check_id,
           CASE WHEN in_place = 'missing' THEN 'high' ELSE 'medium' END AS severity,
           assessed_by, assessed_at
    FROM safeguard_check
    WHERE in_place = 'missing'
       OR (in_place <> 'inapplicable'
           AND (in_place = 'partial' OR works IN ('ineffective', 'partial')))
), made AS (
    INSERT INTO finding
        (id, check_id, severity, created_by, created_at, changed_by, changed_at)
    SELECT id, check_id, severity, assessed_by, assessed_at, assessed_by, assessed_at
    FROM short
)
INSERT INTO resource_registry (record_type, record_id, workspace_id, owner_id)
SELECT 'finding', id, '01900000-0000-7000-8000-000000000001', assessed_by
FROM short;
