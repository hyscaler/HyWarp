-- SPDX-License-Identifier: AGPL-3.0-or-later
-- API tokens that belong to an organization
-- (docs/adr/0026-organization-tokens.md). Only the SHA-256 of a token is
-- kept. Revoking is the token's soft delete and is never undone; a token
-- works only while its organization is live.
CREATE TABLE organization_tokens (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    workspace_id BIGINT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'member', 'viewer')),
    token_hash TEXT NOT NULL,
    prefix TEXT NOT NULL,
    expires_at BIGINT,
    last_used_at BIGINT,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    created_by BIGINT,
    updated_by BIGINT,
    deleted_at BIGINT,
    deleted_by BIGINT,
    deleted_id BIGINT NOT NULL DEFAULT 0
);

CREATE UNIQUE INDEX organization_tokens_hash ON organization_tokens (token_hash);
CREATE INDEX organization_tokens_workspace ON organization_tokens (workspace_id);

-- Every version of every token, never with its hash.
CREATE TABLE organization_tokens_history (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    token_id BIGINT NOT NULL,
    version BIGINT NOT NULL,
    change_type TEXT NOT NULL,
    changed_at BIGINT NOT NULL,
    changed_by BIGINT,
    workspace_id BIGINT NOT NULL,
    name TEXT NOT NULL,
    role TEXT NOT NULL,
    prefix TEXT NOT NULL,
    expires_at BIGINT
);

CREATE UNIQUE INDEX organization_tokens_history_version
    ON organization_tokens_history (token_id, version);

-- The name of the organization token an event was done by, as it was
-- then; NULL for events done by a person or the server.
ALTER TABLE audit_events ADD COLUMN token_name TEXT;
