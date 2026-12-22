-- Collections get an owner and a visibility, and names are unique per owner instead of
-- globally. Everything that exists today (collections and Favourites) goes to the seeded
-- `admin`: collections stay shared, Favourites become private.
--
-- SQLite can't drop the UNIQUE on `name`, so the table is rebuilt. Dropping the old one
-- with foreign keys on would cascade-delete the rows that point at it, and the pragma that
-- turns them off does nothing inside the migration's transaction. So the child rows are
-- kept in temporary tables and put back after the swap (ids unchanged).
CREATE TEMP TABLE keep_collection_projects AS SELECT * FROM collection_projects;
CREATE TEMP TABLE keep_collection_sources AS SELECT * FROM collection_sources;
CREATE TEMP TABLE keep_collection_source_items AS SELECT * FROM collection_source_items;

CREATE TABLE collections_new (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    system_key  TEXT NULL,
    owner_id    TEXT NOT NULL REFERENCES users(id),
    visibility  TEXT NOT NULL DEFAULT 'shared' CHECK (visibility IN ('shared', 'private')),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    UNIQUE (owner_id, name)
);

INSERT INTO collections_new (id, name, description, system_key, owner_id, visibility, created_at, updated_at)
SELECT id, name, description, system_key,
       (SELECT id FROM users WHERE username = 'admin'),
       CASE WHEN system_key IS NULL THEN 'shared' ELSE 'private' END,
       created_at, updated_at
FROM collections;

DROP TABLE collections;
ALTER TABLE collections_new RENAME TO collections;
CREATE UNIQUE INDEX idx_collections_owner_system_key ON collections(owner_id, system_key) WHERE system_key IS NOT NULL;

INSERT INTO collection_projects SELECT * FROM keep_collection_projects;
INSERT INTO collection_sources SELECT * FROM keep_collection_sources;
INSERT INTO collection_source_items SELECT * FROM keep_collection_source_items;

DROP TABLE keep_collection_projects;
DROP TABLE keep_collection_sources;
DROP TABLE keep_collection_source_items;
