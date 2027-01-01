-- The roles of persons. A role is active until ended_at is set, and a person has at most one
-- active role.
CREATE TABLE role_assignment (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    person_id uuid NOT NULL REFERENCES person (id) ON DELETE CASCADE,
    role text NOT NULL,
    assigned_at timestamptz NOT NULL DEFAULT now(),
    ended_at timestamptz
);

CREATE UNIQUE INDEX role_assignment_one_active ON role_assignment (person_id)
    WHERE ended_at IS NULL;

-- The first administrator who joined before there were roles: the person of the invitation's
-- account, or of its email address when it kept no account.
INSERT INTO role_assignment (person_id, role)
SELECT id, 'administrator' FROM person
WHERE EXISTS (
    SELECT FROM invitation
    WHERE becomes_first_administrator AND invitation.status = 'joined' AND CASE
        WHEN account IS NULL THEN invitation.email = person.email
        ELSE EXISTS (
            SELECT FROM person_identity
            WHERE person_id = person.id AND subject = invitation.account
        )
    END
);
