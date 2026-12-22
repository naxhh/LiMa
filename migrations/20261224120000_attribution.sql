-- Who created a project through the API and who moved something to the trash. Both are
-- optional: projects found on disk and everything that exists today stay NULL. Users are
-- never hard-deleted, but if one is, the link is dropped rather than the row.
ALTER TABLE projects ADD COLUMN created_by TEXT NULL REFERENCES users(id) ON DELETE SET NULL;
ALTER TABLE trash ADD COLUMN deleted_by TEXT NULL REFERENCES users(id) ON DELETE SET NULL;
