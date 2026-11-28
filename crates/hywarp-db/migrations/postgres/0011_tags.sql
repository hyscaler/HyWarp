-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Tags on links (docs/adr/0017-tags.md). A tag belongs to one workspace and
-- is a full record: who made and changed it, a soft delete, and every
-- version in tags_history (docs/adr/0009-record-keeping.md).
CREATE TABLE tags (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    workspace_id BIGINT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    -- The name lower-cased: names are unique among live tags of a
    -- workspace without regard to case.
    name_key TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    created_by BIGINT,
    updated_by BIGINT,
    deleted_at BIGINT,
    deleted_by BIGINT,
    deleted_id BIGINT NOT NULL DEFAULT 0
);

CREATE UNIQUE INDEX tags_name ON tags (workspace_id, name_key, deleted_id);

-- Every version of every tag: its state after each change. No foreign key:
-- versions outlive the tag.
CREATE TABLE tags_history (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    tag_id BIGINT NOT NULL,
    version BIGINT NOT NULL,
    change_type TEXT NOT NULL,
    changed_at BIGINT NOT NULL,
    changed_by BIGINT,
    workspace_id BIGINT NOT NULL,
    name TEXT NOT NULL
);

CREATE UNIQUE INDEX tags_history_version ON tags_history (tag_id, version);

-- Which tags a link has. A row is the fact itself, not a record that is
-- edited: it is added and removed with the link's tag set, and each
-- version of the link keeps that set in links_history.tags, so changes
-- stay auditable (docs/adr/0017-tags.md).
CREATE TABLE link_tags (
    link_id BIGINT NOT NULL REFERENCES links (id) ON DELETE CASCADE,
    tag_id BIGINT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    created_at BIGINT NOT NULL,
    created_by BIGINT,
    PRIMARY KEY (link_id, tag_id)
);

CREATE INDEX link_tags_tag ON link_tags (tag_id);

-- The tag names a version of a link had, one per line, in name order.
ALTER TABLE links_history ADD COLUMN tags TEXT NOT NULL DEFAULT '';
