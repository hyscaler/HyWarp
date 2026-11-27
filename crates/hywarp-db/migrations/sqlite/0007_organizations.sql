-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Organizations (docs/adr/0011-organizations.md,
-- docs/adr/0012-organization-details.md): memberships get an ID and are
-- removed softly, workspaces and memberships keep every version, and
-- invitations by email (docs/adr/0009-record-keeping.md).

-- Memberships are removed softly, so one user may have several removed
-- memberships of a workspace and at most one live one: a table with an ID
-- replaces the one keyed by workspace and user.
DROP INDEX workspace_members_user;
ALTER TABLE workspace_members RENAME TO workspace_members_old;

CREATE TABLE workspace_members (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id BIGINT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role IN ('owner', 'admin', 'member', 'viewer')),
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    created_by BIGINT,
    updated_by BIGINT,
    deleted_at BIGINT,
    deleted_by BIGINT,
    deleted_id BIGINT NOT NULL DEFAULT 0
);

INSERT INTO workspace_members (workspace_id, user_id, role, created_at, updated_at, created_by,
    updated_by)
    SELECT workspace_id, user_id, role, created_at, updated_at, created_by, updated_by
    FROM workspace_members_old ORDER BY workspace_id, user_id;
DROP TABLE workspace_members_old;

CREATE UNIQUE INDEX workspace_members_live ON workspace_members (workspace_id, user_id, deleted_id);
CREATE INDEX workspace_members_user ON workspace_members (user_id);

-- Every version of every workspace: its state after each change. No
-- foreign key: versions outlive the workspace.
CREATE TABLE workspaces_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id BIGINT NOT NULL,
    version BIGINT NOT NULL,
    change_type TEXT NOT NULL,
    changed_at BIGINT NOT NULL,
    changed_by BIGINT,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    slug TEXT
);

CREATE UNIQUE INDEX workspaces_history_version ON workspaces_history (workspace_id, version);

INSERT INTO workspaces_history (workspace_id, version, change_type, changed_at, changed_by,
    kind, name, slug)
    SELECT id, 1, 'created', created_at, created_by, kind, name, slug FROM workspaces;

-- Every version of every membership.
CREATE TABLE workspace_members_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    member_id BIGINT NOT NULL,
    version BIGINT NOT NULL,
    change_type TEXT NOT NULL,
    changed_at BIGINT NOT NULL,
    changed_by BIGINT,
    workspace_id BIGINT NOT NULL,
    user_id BIGINT NOT NULL,
    role TEXT NOT NULL
);

CREATE UNIQUE INDEX workspace_members_history_version
    ON workspace_members_history (member_id, version);
CREATE INDEX workspace_members_history_workspace ON workspace_members_history (workspace_id);

INSERT INTO workspace_members_history (member_id, version, change_type, changed_at, changed_by,
    workspace_id, user_id, role)
    SELECT id, 1, 'created', created_at, created_by, workspace_id, user_id, role
    FROM workspace_members;

-- Invitations to an organization, by email. Only the SHA-256 of the token
-- is kept; each is used once and expires. Revoking is the soft delete.
CREATE TABLE invitations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id BIGINT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    email TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('owner', 'admin', 'member', 'viewer')),
    token_hash TEXT NOT NULL,
    expires_at BIGINT NOT NULL,
    accepted_at BIGINT,
    accepted_by BIGINT,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    created_by BIGINT,
    updated_by BIGINT,
    deleted_at BIGINT,
    deleted_by BIGINT,
    deleted_id BIGINT NOT NULL DEFAULT 0
);

CREATE UNIQUE INDEX invitations_token ON invitations (token_hash);
CREATE INDEX invitations_workspace ON invitations (workspace_id);

-- Every version of every invitation, never with its token.
CREATE TABLE invitations_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    invitation_id BIGINT NOT NULL,
    version BIGINT NOT NULL,
    change_type TEXT NOT NULL,
    changed_at BIGINT NOT NULL,
    changed_by BIGINT,
    workspace_id BIGINT NOT NULL,
    email TEXT NOT NULL,
    role TEXT NOT NULL
);

CREATE UNIQUE INDEX invitations_history_version ON invitations_history (invitation_id, version);
