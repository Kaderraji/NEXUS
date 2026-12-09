-- NEXUS schema, version 1.
--
-- Deletion policy: deleting an application removes its preferences and its
-- lifecycle history (ON DELETE CASCADE). Engine profiles are deliberately NOT
-- linked by foreign key and are never removed automatically.
--
-- Engine values are constrained here as well as in the Rust model so a corrupt
-- writer cannot store an engine the application cannot interpret.

CREATE TABLE applications (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    url TEXT NOT NULL,
    engine TEXT NOT NULL CHECK (engine IN ('webkit', 'chromium', 'auto')),
    profile_id TEXT NOT NULL,
    background_enabled INTEGER NOT NULL DEFAULT 0,
    keep_alive INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE profiles (
    id TEXT PRIMARY KEY,
    engine TEXT NOT NULL CHECK (engine IN ('webkit', 'chromium', 'auto')),
    storage_path TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE app_preferences (
    app_id TEXT PRIMARY KEY,
    restore_on_startup INTEGER NOT NULL DEFAULT 0,
    notifications_enabled INTEGER NOT NULL DEFAULT 1,
    FOREIGN KEY (app_id) REFERENCES applications(id) ON DELETE CASCADE
);

CREATE TABLE lifecycle_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    app_id TEXT NOT NULL,
    previous_state TEXT,
    next_state TEXT NOT NULL,
    event_time TEXT NOT NULL,
    details TEXT,
    FOREIGN KEY (app_id) REFERENCES applications(id) ON DELETE CASCADE
);

-- Lifecycle history is always read per application and newest-first.
CREATE INDEX idx_lifecycle_events_app ON lifecycle_events(app_id, id);
-- The dashboard sorts by name.
CREATE INDEX idx_applications_name ON applications(name);
