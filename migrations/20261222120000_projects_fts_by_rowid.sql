-- Keep the search index in sync without scanning it. project_id is UNINDEXED in projects_fts,
-- so looking a row up by it reads the whole table. projects_fts_rows gives every project a
-- stable FTS rowid (the implicit rowid of `projects` can change on VACUUM).

DROP TRIGGER trg_projects_ai;
DROP TRIGGER trg_projects_au;
DROP TRIGGER trg_projects_ad;
DROP TRIGGER trg_project_tags_ai;
DROP TRIGGER trg_project_tags_ad;
DROP TRIGGER trg_tags_au;
DROP VIEW v_project_tags_text;
DROP TABLE projects_fts;

CREATE TABLE projects_fts_rows (
  fts_rowid  INTEGER PRIMARY KEY,
  project_id TEXT NOT NULL UNIQUE
);

CREATE VIRTUAL TABLE projects_fts
USING fts5(
  project_id UNINDEXED,
  name,
  tags
);

INSERT INTO projects_fts_rows(project_id) SELECT id FROM projects;

INSERT INTO projects_fts(rowid, project_id, name, tags)
SELECT
  r.fts_rowid,
  p.id,
  p.name,
  (SELECT COALESCE(GROUP_CONCAT(t.name, ' '), '')
   FROM project_tags pt JOIN tags t ON t.id = pt.tag_id
   WHERE pt.project_id = p.id)
FROM projects p
JOIN projects_fts_rows r ON r.project_id = p.id;

-- A new project has no tags yet: trg_project_tags_ai adds them.
CREATE TRIGGER trg_projects_ai AFTER INSERT ON projects BEGIN
  INSERT INTO projects_fts_rows(project_id) VALUES (NEW.id);
  INSERT INTO projects_fts(rowid, project_id, name, tags)
  SELECT fts_rowid, NEW.id, NEW.name, '' FROM projects_fts_rows WHERE project_id = NEW.id;
END;

CREATE TRIGGER trg_projects_au AFTER UPDATE OF name ON projects BEGIN
  UPDATE projects_fts SET name = NEW.name
  WHERE rowid = (SELECT fts_rowid FROM projects_fts_rows WHERE project_id = NEW.id);
END;

CREATE TRIGGER trg_projects_ad AFTER DELETE ON projects BEGIN
  DELETE FROM projects_fts
  WHERE rowid = (SELECT fts_rowid FROM projects_fts_rows WHERE project_id = OLD.id);
  DELETE FROM projects_fts_rows WHERE project_id = OLD.id;
END;

CREATE TRIGGER trg_project_tags_ai AFTER INSERT ON project_tags BEGIN
  UPDATE projects_fts SET tags = (
    SELECT COALESCE(GROUP_CONCAT(t.name, ' '), '')
    FROM project_tags pt JOIN tags t ON t.id = pt.tag_id
    WHERE pt.project_id = NEW.project_id)
  WHERE rowid = (SELECT fts_rowid FROM projects_fts_rows WHERE project_id = NEW.project_id);
END;

CREATE TRIGGER trg_project_tags_ad AFTER DELETE ON project_tags BEGIN
  UPDATE projects_fts SET tags = (
    SELECT COALESCE(GROUP_CONCAT(t.name, ' '), '')
    FROM project_tags pt JOIN tags t ON t.id = pt.tag_id
    WHERE pt.project_id = OLD.project_id)
  WHERE rowid = (SELECT fts_rowid FROM projects_fts_rows WHERE project_id = OLD.project_id);
END;

CREATE TRIGGER trg_tags_au AFTER UPDATE OF name ON tags BEGIN
  UPDATE projects_fts SET tags = (
    SELECT COALESCE(GROUP_CONCAT(t.name, ' '), '')
    FROM project_tags pt JOIN tags t ON t.id = pt.tag_id
    WHERE pt.project_id = projects_fts.project_id)
  WHERE rowid IN (
    SELECT r.fts_rowid
    FROM project_tags pt JOIN projects_fts_rows r ON r.project_id = pt.project_id
    WHERE pt.tag_id = NEW.id);
END;
