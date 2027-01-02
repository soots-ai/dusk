-- When a person last confirmed that a record of the inventory is still correct (the day in UTC),
-- and who. Both are empty until somebody does.
ALTER TABLE inventory_record
    ADD COLUMN last_confirmed date,
    ADD COLUMN confirmed_by uuid REFERENCES person (id),
    ADD CONSTRAINT inventory_record_confirmed_check
        CHECK ((last_confirmed IS NULL) = (confirmed_by IS NULL));
