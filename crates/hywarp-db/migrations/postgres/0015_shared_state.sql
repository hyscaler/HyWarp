-- SPDX-License-Identifier: AGPL-3.0-or-later
-- State that every server on one database must see, so several can serve
-- one installation (docs/adr/0024-several-instances.md). These tables hold
-- short-lived state, like sessions: rows end by time or by use, with no
-- soft delete and no history (ADR 0024 explains why ADR 0009 does not
-- apply to them).

-- Single sign-ons under way at the provider (ADR 0010): the state is kept
-- as its SHA-256, and a row is deleted when its callback uses it, once.
CREATE TABLE sso_pending (
    state_hash TEXT PRIMARY KEY,
    verifier TEXT NOT NULL,
    nonce TEXT NOT NULL,
    redirect TEXT NOT NULL,
    token_endpoint TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    expires_at BIGINT NOT NULL
);

CREATE INDEX sso_pending_expires_at ON sso_pending (expires_at);

-- Counted attempts of the shared rate limits, one row per attempt. The key
-- (which names an address or an email) is kept as its SHA-256.
CREATE TABLE rate_limit_events (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    key_hash TEXT NOT NULL,
    at BIGINT NOT NULL
);

CREATE INDEX rate_limit_events_key_at ON rate_limit_events (key_hash, at);
CREATE INDEX rate_limit_events_at ON rate_limit_events (at);

-- One row, one more with every change to the blocked hosts, in the same
-- write: each server compares it with the version of its copy in memory.
CREATE TABLE blocklist_version (
    id BIGINT PRIMARY KEY,
    version BIGINT NOT NULL
);

INSERT INTO blocklist_version (id, version) VALUES (1, 0);
