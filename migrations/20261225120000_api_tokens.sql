-- API tokens: revocable bearer credentials tied to a user, for the browser extension and
-- scripts. A request with `Authorization: Bearer <token>` acts as the token's user, with
-- that user's role.
--
-- `token_hash` is the SHA-256 of the token: the token itself is shown once, when it is
-- created, and never stored. `hint` is its first characters, so the list can tell tokens apart.
CREATE TABLE api_tokens (
    id           TEXT PRIMARY KEY,                                       -- UUID, used to revoke
    user_id      TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    token_hash   TEXT NOT NULL UNIQUE,
    hint         TEXT NOT NULL,
    created_at   TEXT NOT NULL,                                          -- RFC3339
    last_used_at TEXT NULL,                                              -- RFC3339, updated at most every few minutes
    expires_at   TEXT NULL                                               -- RFC3339; NULL = never
);

CREATE INDEX idx_api_tokens_user ON api_tokens(user_id);
