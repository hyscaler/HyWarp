-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Where a click's city is, for the map of the analytics page
-- (docs/adr/0022-detailed-analytics.md, amended 2026-12-01): the GeoIP
-- record's latitude and longitude in tenths of a degree, rounded, so no
-- value is finer than about 10 km. NULL when the record has none.
ALTER TABLE link_visits ADD COLUMN lat_tenths INTEGER;
ALTER TABLE link_visits ADD COLUMN lon_tenths INTEGER;
