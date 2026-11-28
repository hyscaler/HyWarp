-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Abuse controls for site admins (docs/adr/0016-abuse-controls.md): blocked
-- target hosts and link takedowns. Both are records: who made and changed
-- them, soft deletes (removing a blocked host, lifting a takedown) and
-- every version (docs/adr/0009-record-keeping.md).
CREATE TABLE blocked_hosts (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- A lower-case ASCII host name; it blocks itself and every subdomain.
    pattern TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    created_by BIGINT,
    updated_by BIGINT,
    deleted_at BIGINT,
    deleted_by BIGINT,
    deleted_id BIGINT NOT NULL DEFAULT 0
);

CREATE UNIQUE INDEX blocked_hosts_pattern ON blocked_hosts (pattern, deleted_id);

CREATE TABLE blocked_hosts_history (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    blocked_host_id BIGINT NOT NULL,
    version BIGINT NOT NULL,
    change_type TEXT NOT NULL,
    changed_at BIGINT NOT NULL,
    changed_by BIGINT,
    pattern TEXT NOT NULL,
    reason TEXT NOT NULL
);

CREATE UNIQUE INDEX blocked_hosts_history_version
    ON blocked_hosts_history (blocked_host_id, version);

-- A link a site admin took down. Its slug and target are kept as they were
-- then; a live takedown (deleted_at NULL) makes the link answer 410.
CREATE TABLE link_takedowns (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    link_id BIGINT NOT NULL REFERENCES links (id) ON DELETE CASCADE,
    slug TEXT NOT NULL,
    target_url TEXT NOT NULL,
    reason TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    created_by BIGINT,
    updated_by BIGINT,
    -- When and by whom it was lifted.
    deleted_at BIGINT,
    deleted_by BIGINT,
    deleted_id BIGINT NOT NULL DEFAULT 0
);

-- At most one live takedown per link.
CREATE UNIQUE INDEX link_takedowns_link ON link_takedowns (link_id, deleted_id);

CREATE TABLE link_takedowns_history (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    takedown_id BIGINT NOT NULL,
    version BIGINT NOT NULL,
    change_type TEXT NOT NULL,
    changed_at BIGINT NOT NULL,
    changed_by BIGINT,
    link_id BIGINT NOT NULL,
    slug TEXT NOT NULL,
    target_url TEXT NOT NULL,
    reason TEXT NOT NULL
);

CREATE UNIQUE INDEX link_takedowns_history_version
    ON link_takedowns_history (takedown_id, version);
