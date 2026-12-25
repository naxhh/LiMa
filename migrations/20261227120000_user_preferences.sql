-- Each user's interface choices (theme, sorts), so they follow the user across browsers.
-- A user who never chose anything has no row.
CREATE TABLE user_preferences (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    data    TEXT NOT NULL                                                -- JSON object, see `routes::preferences`
);
