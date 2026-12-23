-- Integration tokens (the Bambu token synced MakerWorld collections download with) belong to a
-- user instead of the whole server, so a user's imports and syncs use their own account.
--
-- The one global token that exists today goes to the first admin, who owns every collection
-- that exists today. Without an admin there is nobody to give it to and it is dropped.
--
-- SQLite can't change a primary key in place, so the table is rebuilt. Nothing references it.
CREATE TABLE integration_tokens_new (
    user_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    token      TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (user_id, name)
);

INSERT INTO integration_tokens_new (user_id, name, token, updated_at)
SELECT (SELECT id FROM users WHERE role = 'admin' ORDER BY created_at, id LIMIT 1),
       name, token, updated_at
FROM integration_tokens
WHERE EXISTS (SELECT 1 FROM users WHERE role = 'admin');

DROP TABLE integration_tokens;
ALTER TABLE integration_tokens_new RENAME TO integration_tokens;
