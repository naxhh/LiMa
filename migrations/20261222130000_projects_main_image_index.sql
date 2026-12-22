-- Sync clears the cover of any project that used a deleted file; without this it reads every project per file.
CREATE INDEX idx_projects_main_image ON projects(main_image_id);
