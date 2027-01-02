-- The view of a list that a person saved for next time. See docs/inventory.md.

CREATE TABLE saved_list_view (
    person_id uuid NOT NULL REFERENCES person (id) ON DELETE CASCADE,
    list text NOT NULL,
    view jsonb NOT NULL,
    PRIMARY KEY (person_id, list)
);
