-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Links sent by email (password resets, email confirmations): only the
-- SHA-256 is kept; each is used once and expires.
CREATE TABLE email_tokens (
    token_hash TEXT PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    purpose TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    expires_at BIGINT NOT NULL,
    used_at BIGINT
);

CREATE INDEX email_tokens_user ON email_tokens (user_id);
