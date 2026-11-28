-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Link expiry and disabling (docs/adr/0015-link-expiry.md). A link with an
-- `expires_at` in the past, or a `disabled_at`, answers 410 Gone and keeps
-- its slug. Both are NULL for a link that always redirects, and every
-- version of a link keeps them (docs/adr/0009-record-keeping.md).
ALTER TABLE links ADD COLUMN expires_at BIGINT;
ALTER TABLE links ADD COLUMN disabled_at BIGINT;
ALTER TABLE links_history ADD COLUMN expires_at BIGINT;
ALTER TABLE links_history ADD COLUMN disabled_at BIGINT;
