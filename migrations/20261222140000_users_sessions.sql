-- Users and their login sessions. Auth is always on: the `admin` user is seeded here so
-- upgrades and fresh installs take the same path. It has no password yet; the server sets
-- one on its first start (see `auth::bootstrap`).
--
-- `users` holds identity only. `password_hash` is nullable so users who sign in another
-- way (OIDC, later) need no password.
CREATE TABLE users (
    id                   TEXT PRIMARY KEY,                               -- UUID
    username             TEXT NOT NULL UNIQUE COLLATE NOCASE,
    email                TEXT NULL,
    role                 TEXT NOT NULL CHECK (role IN ('admin', 'member', 'viewer')),
    disabled             INTEGER NOT NULL DEFAULT 0,
    must_change_password INTEGER NOT NULL DEFAULT 0,
    password_hash        TEXT NULL,                                      -- argon2id, PHC string
    created_at           TEXT NOT NULL,                                  -- RFC3339
    updated_at           TEXT NOT NULL                                   -- RFC3339
);

-- Server-side sessions. `id` is the SHA-256 of the cookie token: the token itself is never stored.
CREATE TABLE sessions (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    auth_method  TEXT NOT NULL,                                          -- 'password', later 'oidc'
    created_at   TEXT NOT NULL,                                          -- RFC3339
    last_seen_at TEXT NOT NULL,                                          -- RFC3339
    expires_at   TEXT NOT NULL,                                          -- RFC3339
    user_agent   TEXT NULL,
    ip           TEXT NULL
);

CREATE INDEX idx_sessions_user ON sessions(user_id);
CREATE INDEX idx_sessions_expires ON sessions(expires_at);

INSERT INTO users (id, username, role, must_change_password, created_at, updated_at)
VALUES (
    lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2)
          || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2)
          || '-' || hex(randomblob(6))),
    'admin', 'admin', 1,
    strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
);
