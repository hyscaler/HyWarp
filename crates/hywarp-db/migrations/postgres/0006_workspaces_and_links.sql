-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Workspaces and short links (docs/adr/0011-organizations.md). Every link
-- belongs to one workspace: a user's personal workspace or an
-- organization. Records keep who made and changed them, are deleted
-- softly, and keep every version (docs/adr/0009-record-keeping.md).
CREATE TABLE workspaces (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('personal', 'organization')),
    name TEXT NOT NULL,
    -- An organization's address; NULL for personal workspaces.
    slug TEXT,
    -- The user a personal workspace belongs to; NULL for organizations.
    personal_user_id BIGINT REFERENCES users (id) ON DELETE CASCADE,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    created_by BIGINT,
    updated_by BIGINT,
    deleted_at BIGINT,
    deleted_by BIGINT,
    deleted_id BIGINT NOT NULL DEFAULT 0
);

-- NULLs never collide, so only personal workspaces and organizations are
-- constrained, each by their own column.
CREATE UNIQUE INDEX workspaces_personal ON workspaces (personal_user_id);
CREATE UNIQUE INDEX workspaces_slug ON workspaces (slug, deleted_id);

CREATE TABLE workspace_members (
    workspace_id BIGINT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role IN ('owner', 'admin', 'member', 'viewer')),
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    created_by BIGINT,
    updated_by BIGINT,
    PRIMARY KEY (workspace_id, user_id)
);

CREATE INDEX workspace_members_user ON workspace_members (user_id);

-- Every user existing before this migration gets their personal workspace.
INSERT INTO workspaces (kind, name, personal_user_id, created_at, updated_at)
    SELECT 'personal', 'Personal', id, created_at, created_at FROM users;
INSERT INTO workspace_members (workspace_id, user_id, role, created_at, updated_at)
    SELECT id, personal_user_id, 'owner', created_at, created_at FROM workspaces
    WHERE personal_user_id IS NOT NULL;

CREATE TABLE links (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    workspace_id BIGINT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    -- Unique among live links across every workspace: links share one
    -- address space. Case-sensitive.
    slug TEXT NOT NULL,
    target_url TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    created_by BIGINT,
    updated_by BIGINT,
    deleted_at BIGINT,
    deleted_by BIGINT,
    deleted_id BIGINT NOT NULL DEFAULT 0
);

CREATE UNIQUE INDEX links_slug ON links (slug, deleted_id);
CREATE INDEX links_workspace ON links (workspace_id);

-- Every version of every link: its state after each change. No foreign
-- key: versions outlive the link.
CREATE TABLE links_history (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    link_id BIGINT NOT NULL,
    version BIGINT NOT NULL,
    change_type TEXT NOT NULL,
    changed_at BIGINT NOT NULL,
    changed_by BIGINT,
    workspace_id BIGINT NOT NULL,
    slug TEXT NOT NULL,
    target_url TEXT NOT NULL,
    title TEXT NOT NULL
);

CREATE UNIQUE INDEX links_history_version ON links_history (link_id, version);
