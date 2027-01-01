-- The tasks and their notes. Each task has its row in resource_registry, with the record type
-- task. A task without an owner has the nil UUID as its owner there, which is no person's.
CREATE TABLE task (
    id uuid PRIMARY KEY,
    title text NOT NULL CHECK (title <> ''),
    kind text NOT NULL CHECK (kind IN ('investigate', 'fix', 'review', 'exercise',
        'evidence_request', 'procedure', 'improvement')),
    -- Null while nobody has taken it.
    owner_id uuid REFERENCES person (id),
    due date,
    status text NOT NULL DEFAULT 'open'
        CHECK (status IN ('open', 'blocked', 'done', 'cancelled')),
    -- What is in the way: only a blocked task has it, and it always does.
    blocker text NOT NULL DEFAULT '',
    created_by uuid NOT NULL REFERENCES person (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((status = 'blocked') = (blocker <> ''))
);

CREATE TABLE task_note (
    id uuid PRIMARY KEY,
    task_id uuid NOT NULL REFERENCES task (id) ON DELETE CASCADE,
    author_id uuid NOT NULL REFERENCES person (id),
    text text NOT NULL CHECK (text <> ''),
    added_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX task_note_task ON task_note (task_id);
