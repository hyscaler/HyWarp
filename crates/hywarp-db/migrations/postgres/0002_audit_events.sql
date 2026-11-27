-- SPDX-License-Identifier: AGPL-3.0-or-later
-- What happened, by whom, from where; never changed or deleted (ADR 0009).
-- No foreign key: events outlive the users they name, whose email is kept
-- as it was.
CREATE TABLE audit_events (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    created_at BIGINT NOT NULL,
    created_by BIGINT,
    created_by_email TEXT,
    action TEXT NOT NULL,
    target TEXT,
    ip TEXT
);

CREATE INDEX audit_events_created_at ON audit_events (created_at);
