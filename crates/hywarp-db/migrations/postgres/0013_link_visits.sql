-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Detailed analytics (docs/adr/0022-detailed-analytics.md): one row per
-- click, written only while ANALYTICS_DETAILED is on. The rows hold
-- personal data (address, user agent), so they are events with an end:
-- deleted for good after ANALYTICS_RETENTION_DAYS, with no soft delete and
-- no history. No foreign key: like the counters of link_clicks, they do not
-- depend on the link still being there.
CREATE TABLE link_visits (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    link_id BIGINT NOT NULL,
    -- Unix seconds, and its UTC day (days since 1970-01-01).
    clicked_at BIGINT NOT NULL,
    day BIGINT NOT NULL,
    -- The visitor's address in canonical text form; empty when unknown.
    ip TEXT NOT NULL DEFAULT '',
    -- At most 512 characters, without control characters.
    user_agent TEXT NOT NULL DEFAULT '',
    -- phone, tablet, desktop or other.
    device TEXT NOT NULL DEFAULT 'other',
    os TEXT NOT NULL DEFAULT 'Other',
    browser TEXT NOT NULL DEFAULT 'Other',
    -- As in link_clicks: the host only; empty when unknown or withheld.
    referrer_host TEXT NOT NULL DEFAULT '',
    bot BIGINT NOT NULL DEFAULT 0,
    -- CSS pixels, reported by the browser; NULL when it did not report.
    screen_width BIGINT,
    screen_height BIGINT,
    -- ISO 3166-1 alpha-2 and the city's English name, from the GeoIP
    -- database; empty without one or when it does not know the address.
    country TEXT NOT NULL DEFAULT '',
    city TEXT NOT NULL DEFAULT '',
    -- SHA-256 of the one-time token the browser reports its screen size
    -- with; NULL once used, and for clicks that got a plain redirect.
    screen_token TEXT
);

CREATE INDEX link_visits_link_day ON link_visits (link_id, day);
CREATE INDEX link_visits_clicked_at ON link_visits (clicked_at);
CREATE INDEX link_visits_screen_token ON link_visits (screen_token);
