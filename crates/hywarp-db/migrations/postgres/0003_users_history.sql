-- SPDX-License-Identifier: AGPL-3.0-or-later
-- Every version of every user: its state after each change (ADR 0009).
-- Secrets (password hash, TOTP secret) are never copied here. No foreign
-- key: versions outlive the user.
CREATE TABLE users_history (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id BIGINT NOT NULL,
    version BIGINT NOT NULL,
    change_type TEXT NOT NULL,
    changed_at BIGINT NOT NULL,
    changed_by BIGINT,
    email TEXT NOT NULL,
    name TEXT NOT NULL,
    role TEXT NOT NULL,
    totp_enabled BIGINT NOT NULL,
    disabled BIGINT NOT NULL
);

CREATE UNIQUE INDEX users_history_version ON users_history (user_id, version);
