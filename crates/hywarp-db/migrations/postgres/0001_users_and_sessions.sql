-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Additive only (docs/adr/0004-portable-sql.md): never drop or narrow a column.
-- Flags are 0/1 integers and times Unix seconds, the same in every engine.
-- Records keep who made and changed them, and are deleted softly where the
-- project chose so (docs/adr/0009-record-keeping.md).
CREATE TABLE users (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    email TEXT NOT NULL,
    name TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'member')),
    password_hash TEXT NOT NULL,
    totp_secret TEXT,
    totp_enabled BIGINT NOT NULL DEFAULT 0,
    totp_last_step BIGINT,
    disabled BIGINT NOT NULL DEFAULT 0,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    created_by BIGINT,
    updated_by BIGINT,
    deleted_at BIGINT,
    deleted_by BIGINT,
    deleted_id BIGINT NOT NULL DEFAULT 0,
    email_verified_at BIGINT,
    last_login_at BIGINT
);

-- Unique among live users: deleted_id is 0 while live and the row's own id
-- once deleted, so deleted rows never collide. MySQL has no partial indexes.
CREATE UNIQUE INDEX users_email ON users (email, deleted_id);

CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    csrf_token TEXT NOT NULL,
    mfa_pending BIGINT NOT NULL DEFAULT 0,
    created_at BIGINT NOT NULL,
    expires_at BIGINT NOT NULL,
    last_seen_at BIGINT NOT NULL,
    ip TEXT NOT NULL,
    user_agent TEXT NOT NULL
);

CREATE INDEX sessions_user_id ON sessions (user_id);
CREATE INDEX sessions_expires_at ON sessions (expires_at);
