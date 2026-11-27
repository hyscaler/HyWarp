-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Click statistics (docs/adr/0013-click-statistics.md): one row per link,
-- UTC day, referrer host and bot flag, counting clicks. Counters are events,
-- not records: no soft delete and no history (ADR 0013). No foreign key, so
-- the counts outlive a deleted link, as its history does.
CREATE TABLE link_clicks (
    link_id BIGINT NOT NULL,
    -- Days since 1970-01-01, UTC.
    day BIGINT NOT NULL,
    -- The referrer's host only, lower-case; empty when unknown, withheld or
    -- over the per-day cap.
    referrer_host TEXT NOT NULL DEFAULT '',
    -- 1 for crawlers, link previews and command line clients, else 0.
    bot INTEGER NOT NULL DEFAULT 0,
    clicks BIGINT NOT NULL,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    PRIMARY KEY (link_id, day, referrer_host, bot)
);
