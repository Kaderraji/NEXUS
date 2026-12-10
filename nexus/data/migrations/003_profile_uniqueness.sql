-- NEXUS schema, version 3.
--
-- Enforces the ownership invariant that version 2 only half-expressed:
-- `applications.profile_id` had a foreign key but no uniqueness, so two
-- applications could reference one profile and share its website data.
--
-- A unique index is enough here and a table rebuild is not: the column and its
-- foreign key are already correct, so nothing has to be dropped. This keeps the
-- migration small and avoids re-running the cascade-sensitive rebuild.
--
-- Reuse of a retained (orphaned) profile is not decidable at the schema level:
-- a profile row carries no former owner, so an orphan is indistinguishable from
-- a fresh profile. Reuse is therefore refused by the layers that can see the
-- owner: `AppRegistry::create_app` always allocates a new UUID, and
-- `ProfileStore::create` refuses an `owner.json` naming another application.

-- Refuse to add the constraint over duplicate owners instead of failing with an
-- opaque index error. Naming the column makes the failure self-describing:
-- "CHECK constraint failed: duplicate_profile_owners = 0".
-- The statement aborts the migration transaction, so the database stays at
-- version 2 with every row untouched.
CREATE TEMP TABLE migration_guard (
    duplicate_profile_owners INTEGER NOT NULL CHECK (duplicate_profile_owners = 0)
);
INSERT INTO migration_guard (duplicate_profile_owners)
SELECT COALESCE(SUM(owners - 1), 0)
FROM (
    SELECT COUNT(*) AS owners
    FROM applications
    GROUP BY profile_id
    HAVING COUNT(*) > 1
);
DROP TABLE migration_guard;

CREATE UNIQUE INDEX idx_applications_profile ON applications(profile_id);
