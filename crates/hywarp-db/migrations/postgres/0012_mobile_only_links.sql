-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Mobile-only links (docs/adr/0021-mobile-only-links.md). A link with
-- `mobile_only` 1 redirects phones and tablets, and shows every other
-- visitor the QR code of its short address. 0 for a link that redirects
-- everyone, and every version of a link keeps it
-- (docs/adr/0009-record-keeping.md).
ALTER TABLE links ADD COLUMN mobile_only BIGINT NOT NULL DEFAULT 0;
ALTER TABLE links_history ADD COLUMN mobile_only BIGINT NOT NULL DEFAULT 0;
