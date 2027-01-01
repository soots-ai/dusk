-- One row for every record that can be linked or guarded. See crates/dusk/src/registry.rs.
CREATE TABLE resource_registry (
    record_type text NOT NULL,
    record_id uuid NOT NULL,
    workspace_id uuid NOT NULL,
    parent_type text,
    parent_id uuid,
    owner_id uuid NOT NULL,
    -- What else the policies read of the record.
    attributes jsonb NOT NULL DEFAULT '{}',
    PRIMARY KEY (record_type, record_id),
    CHECK ((parent_type IS NULL) = (parent_id IS NULL))
);

-- For the list of a type in a workspace.
CREATE INDEX resource_registry_workspace ON resource_registry (record_type, workspace_id);
