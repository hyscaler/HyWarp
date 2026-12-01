-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Privacy safeguards of detailed analytics (docs/adr/0022-detailed-analytics.md,
-- amended 2026-12-01).
--
-- A click row's address and user agent are blanked after
-- ANALYTICS_IDENTIFIER_DAYS, so unique visitors are counted by a key that
-- stays: the SHA-256 of a secret of the click's UTC day, the address and
-- the user agent, written with the row. Empty on rows kept before this
-- migration, which are counted by their address and user agent instead.
ALTER TABLE link_visits ADD COLUMN visitor TEXT NOT NULL DEFAULT '';

-- The secret of each UTC day, shared by every server of the installation
-- (docs/adr/0024-several-instances.md) so one visitor gets one key a day
-- whichever server they reach. Deleted by the hourly sweep once the day
-- after it is over too (a click queued at midnight still finds it), after
-- which no key of that day can be made again from an address and a user
-- agent. Short-lived state like the tables of migration 0015:
-- no soft delete, no authors, no history.
CREATE TABLE visitor_salts (
    day BIGINT PRIMARY KEY,
    salt TEXT NOT NULL,
    created_at BIGINT NOT NULL
);
