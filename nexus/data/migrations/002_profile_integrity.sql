-- NEXUS schema, version 2.
--
-- Adds the missing foreign key from applications.profile_id to profiles(id).
-- SQLite cannot add a constraint to an existing table, so the table is rebuilt.
--
-- This migration MUST run with `PRAGMA foreign_keys = OFF` (see
-- `database::migrations::run`): `DROP TABLE applications` performs an implicit
-- DELETE, and with foreign keys enabled the ON DELETE CASCADE clauses on
-- app_preferences and lifecycle_events would silently delete the user's
-- preferences and history. With them disabled the drop is inert, and the
-- migration runner verifies the result with `PRAGMA foreign_key_check` before
-- committing.
--
-- ON DELETE RESTRICT is the deletion policy: a profile row cannot be removed
-- while an application references it. Deleting an application is unaffected
-- (the application is the child side), which preserves the Phase 1 rule that
-- application deletion never destroys profile data.

-- Refuse to migrate a database whose applications reference missing profiles.
-- Enforcing the foreign key would otherwise either fail mid-rebuild or require
-- inventing profile rows, and both options lose data or lie about it. The CHECK
-- fails the statement, which aborts the migration transaction and leaves the
-- database at version 1 untouched.
CREATE TEMP TABLE migration_guard (ok INTEGER NOT NULL CHECK (ok = 1));
INSERT INTO migration_guard (ok)
VALUES (
    CASE WHEN EXISTS (
        SELECT 1
        FROM applications AS a
        LEFT JOIN profiles AS p ON p.id = a.profile_id
        WHERE p.id IS NULL
    ) THEN 0 ELSE 1 END
);
DROP TABLE migration_guard;

CREATE TABLE applications_new (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    url TEXT NOT NULL,
    engine TEXT NOT NULL CHECK (engine IN ('webkit', 'chromium', 'auto')),
    profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE RESTRICT,
    background_enabled INTEGER NOT NULL DEFAULT 0,
    keep_alive INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

INSERT INTO applications_new
    (id, name, url, engine, profile_id, background_enabled, keep_alive,
     created_at, updated_at)
SELECT id, name, url, engine, profile_id, background_enabled, keep_alive,
       created_at, updated_at
FROM applications;

DROP TABLE applications;
ALTER TABLE applications_new RENAME TO applications;

-- The index was dropped with the old table; recreate it with the same name.
CREATE INDEX idx_applications_name ON applications(name);
