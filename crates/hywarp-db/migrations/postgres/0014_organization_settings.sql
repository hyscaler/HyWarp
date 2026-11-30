-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Organization settings (docs/adr/0023-organization-switcher-and-settings.md):
-- a description and a logo, invitations that can be sent again, and audit
-- events that know their workspace.

-- The logo's bytes live in the row, so a backup of the database holds
-- everything (ADR 0002). Its type is the one the server found in the
-- bytes, its hash their SHA-256.
ALTER TABLE workspaces ADD COLUMN description TEXT NOT NULL DEFAULT '';
ALTER TABLE workspaces ADD COLUMN logo BYTEA;
ALTER TABLE workspaces ADD COLUMN logo_type TEXT;
ALTER TABLE workspaces ADD COLUMN logo_hash TEXT;

-- A version keeps which logo it had, by hash, never the bytes.
ALTER TABLE workspaces_history ADD COLUMN description TEXT NOT NULL DEFAULT '';
ALTER TABLE workspaces_history ADD COLUMN logo_hash TEXT;

-- When the invitation's link last went out, and what became of it:
-- 'pending', 'sent' or 'failed' by email, 'link' when it was handed to the
-- inviter instead. NULL for invitations made before this was kept.
ALTER TABLE invitations ADD COLUMN sent_at BIGINT;
ALTER TABLE invitations ADD COLUMN send_status TEXT;
UPDATE invitations SET sent_at = created_at;

-- The workspace an event happened in, and a few words on what it touched
-- (a member's email, a link's slug), kept as they were then.
ALTER TABLE audit_events ADD COLUMN workspace_id BIGINT;
ALTER TABLE audit_events ADD COLUMN detail TEXT;
CREATE INDEX audit_events_workspace ON audit_events (workspace_id, id);

-- Earlier events get their workspace from their target. The action is
-- checked too: a failed sign-in keeps whatever was typed as its target.
UPDATE audit_events SET workspace_id = CAST(split_part(target, ':', 2) AS BIGINT)
    WHERE (action LIKE 'organization.%' OR action LIKE 'member.%')
    AND target LIKE 'organization:%';
UPDATE audit_events SET workspace_id = CAST(split_part(target, ':', 2) AS BIGINT)
    WHERE action = 'link.imported' AND target LIKE 'workspace:%';
UPDATE audit_events SET workspace_id = (SELECT i.workspace_id FROM invitations i
        WHERE i.id = CAST(split_part(audit_events.target, ':', 2) AS BIGINT))
    WHERE action LIKE 'invitation.%' AND target LIKE 'invitation:%';
UPDATE audit_events SET workspace_id = (SELECT l.workspace_id FROM links l
        WHERE l.id = CAST(split_part(audit_events.target, ':', 2) AS BIGINT))
    WHERE action LIKE 'link.%' AND target LIKE 'link:%';
UPDATE audit_events SET workspace_id = (SELECT t.workspace_id FROM tags t
        WHERE t.id = CAST(split_part(audit_events.target, ':', 2) AS BIGINT))
    WHERE action LIKE 'tag.%' AND target LIKE 'tag:%';
