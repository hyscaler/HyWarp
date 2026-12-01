-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Link defaults per organization (docs/adr/0025-link-defaults.md): what a
-- new link in it gets when the request leaves a field out. A personal
-- workspace keeps the column defaults and never uses them.
-- `default_expiry_days`: NULL for links that never expire, else days
-- after creation. `default_mobile_only` and `members_custom_slugs` are 0
-- or 1. Every version of an organization keeps them
-- (docs/adr/0009-record-keeping.md).
ALTER TABLE workspaces ADD COLUMN default_expiry_days BIGINT;
ALTER TABLE workspaces ADD COLUMN default_mobile_only BIGINT NOT NULL DEFAULT 0;
ALTER TABLE workspaces ADD COLUMN members_custom_slugs BIGINT NOT NULL DEFAULT 1;
ALTER TABLE workspaces_history ADD COLUMN default_expiry_days BIGINT;
ALTER TABLE workspaces_history ADD COLUMN default_mobile_only BIGINT NOT NULL DEFAULT 0;
ALTER TABLE workspaces_history ADD COLUMN members_custom_slugs BIGINT NOT NULL DEFAULT 1;
