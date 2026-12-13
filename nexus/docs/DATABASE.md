# Database

SQLite at `~/.local/share/nexus/nexus.db`, opened with:

| Pragma | Value | Why |
|---|---|---|
| `foreign_keys` | `ON` | SQLite defaults to off; enforcement is required |
| `journal_mode` | `WAL` | concurrent reader without blocking the UI |
| `busy_timeout` | 5 s | tolerate a second process momentarily holding the lock |

Foreign keys are per connection, so `database::connection` sets them every time.
`journal_mode = WAL` is persistent in the file, so it is set only after the
schema version is accepted (see below); a database this build does not
understand is never switched to WAL.

## Schema compatibility (downgrade guard)

Startup reads `PRAGMA user_version` before the first statement that can write.
`database::migrations::verify_supported` compares it with
`SUPPORTED_SCHEMA_VERSION`, which is derived from the migration list (currently
3).

| Database version | Result |
|---|---|
| 0 (fresh, empty file) | migrated normally |
| 1 or 2 (older supported) | migrated normally |
| 3 (current) | opened, nothing applied |
| above 3, or negative | refused: `NexusError::SchemaTooNew` / `SchemaUnreadable` |
| not an SQLite database | refused: `NexusError::SchemaUnreadable` |

A refused database is not migrated, not downgraded, not deleted and not
recreated. Reading the version does not modify the file, and the refusal happens
before `journal_mode` is set, so the file is left byte for byte unchanged and no
`-wal`/`-shm` file appears. The process writes the reason to stderr and the log
and exits with a failure code; the user is told to install a newer NEXUS or to
use a different data directory.

The check runs in `database::connection::open` and again at the start of
`run_migrations`, so a caller that builds its own connection is still refused.
`tests/database_tests.rs` covers each row of the table above.

## Schema (version 3)

```sql
applications(id TEXT PK, name, url, engine, profile_id,
             background_enabled, keep_alive, created_at, updated_at,
             profile_id REFERENCES profiles(id) ON DELETE RESTRICT)
UNIQUE INDEX idx_applications_profile(profile_id)
profiles(id TEXT PK, engine, storage_path, created_at)
app_preferences(app_id TEXT PK -> applications(id) ON DELETE CASCADE,
                restore_on_startup, notifications_enabled)
lifecycle_events(id INTEGER PK AUTOINCREMENT, app_id -> applications(id) ON DELETE CASCADE,
                 previous_state, next_state, event_time, details)
```

`engine` is constrained to `('webkit', 'chromium', 'auto')` in both tables, so an
unexpected value cannot be stored or read back.

## Profile ownership

`applications.profile_id` is the only place the relationship is stored; there is
no `profiles.app_id`, because a second copy could disagree with the first. The
foreign key makes the database enforce what the registry already assumes: an
application cannot reference a profile that does not exist.

`ON DELETE RESTRICT` is the deletion policy. It does not affect deleting an
application (the application is the child side), and it blocks deleting a profile
row that an application still references. That is deliberate: profile rows and
their directories outlive application deletion, so no ordinary delete can destroy
website data.

### Profile uniqueness

`idx_applications_profile` is a **unique** index on `applications(profile_id)`.
It is the database-level statement of "one independently owned profile per
application": two applications cannot share a profile even when the insert is
issued directly against SQLite, bypassing the registry. Version 3 added it;
version 2 had the foreign key but not the uniqueness, which allowed two rows to
point at one profile and therefore share its cookies and storage.

Reuse of a *retained* (orphaned) profile is not decidable in the schema: a
profile row records no former owner, so an orphan looks exactly like a fresh
profile. Reuse is refused where the owner is known — `AppRegistry::create_app`
always allocates a new UUID, and `ProfileStore::create` rejects an `owner.json`
that names another application.

## Migrations

`data/migrations/*.sql` are embedded with `include_str!` and applied by
`database::migrations::run`, tracked in `PRAGMA user_version`. Each migration and
its version bump run in one transaction.

Schema version 2 rebuilds `applications` to add the foreign key, because SQLite
cannot add a constraint in place. Three details matter:

1. **Foreign keys are disabled around the migration.** `DROP TABLE applications`
   performs an implicit `DELETE`; with enforcement on, the `ON DELETE CASCADE`
   clauses on `app_preferences` and `lifecycle_events` would delete the very rows
   the migration must preserve. `PRAGMA foreign_keys` is a no-op inside a
   transaction, so `run` switches it off before the transaction and back on after.
2. **Consistency is checked before commit.** With enforcement off, the only proof
   that the rebuild is sound is `SELECT COUNT(*) FROM pragma_foreign_key_check`,
   which runs inside the transaction. A non-zero count rolls the migration back.
3. **Orphans abort the migration.** A database whose applications reference
   missing profiles cannot be made valid without inventing rows, so migration 002
   fails a `CHECK` guard first. The failure leaves the database at version 1 with
   every row intact and the connection with foreign keys re-enabled.

Version 3 adds the unique index without rebuilding the table: the column and
its foreign key are already correct. It first counts duplicate owners and fails a
named guard (`duplicate_profile_owners = 0`) if any exist, so the database is
left at version 2 rather than receiving a half-applied constraint.

Published migrations are never edited; append `003_*.sql` and a new entry in
`MIGRATIONS`. Re-running `run` on a current database applies nothing.

`002_profile_integrity.sql` rebuilds `applications`, copies the rows, recreates
`idx_applications_name`, and verifies the result. Profile UUIDs and
`applications.profile_id` values are copied verbatim.

## Profile storage

`profiles.storage_path` is derived from the profile UUID under
`~/.local/share/nexus/profiles/`. The directory layout, the `owner.json` marker
and the permissions are owned by `src/profiles.rs` and documented in
`ARCHITECTURE.md`. The database stores the path so a profile can be located
without recomputing the XDG directories; `ProfileStore::verify_record` rejects a
stored path that does not match the profile's UUID.

## Indexes

- `idx_lifecycle_events_app (app_id, id)` — history is always read per app,
  newest/oldest by insertion order.
- `idx_applications_name (name)` — the dashboard sorts by name.

## Current state is derived

There is no `state` column. The current lifecycle state is the `next_state` of
the newest event, defaulting to `installed`. This removes a class of bug where a
cached column disagrees with the event log; the cost is one indexed lookup per
application when the dashboard refreshes.

## Timestamps

RFC 3339 UTC strings (`2026-12-09T18:30:00Z`), produced by `chrono`. Text keeps
the schema readable and sortable without timezone conversion at the boundary.
