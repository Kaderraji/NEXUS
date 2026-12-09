# Database

SQLite at `~/.local/share/nexus/nexus.db`, opened with:

| Pragma | Value | Why |
|---|---|---|
| `foreign_keys` | `ON` | SQLite defaults to off; enforcement is required |
| `journal_mode` | `WAL` | concurrent reader without blocking the UI |
| `busy_timeout` | 5 s | tolerate a second process momentarily holding the lock |

Foreign keys are per connection, so `database::connection` sets them every time.

## Schema (version 1)

```sql
applications(id TEXT PK, name, url, engine, profile_id, background_enabled,
             keep_alive, created_at, updated_at)
profiles(id TEXT PK, engine, storage_path, created_at)
app_preferences(app_id TEXT PK -> applications(id) ON DELETE CASCADE,
                restore_on_startup, notifications_enabled)
lifecycle_events(id INTEGER PK AUTOINCREMENT, app_id -> applications(id) ON DELETE CASCADE,
                 previous_state, next_state, event_time, details)
```

`engine` is constrained to `('webkit', 'chromium', 'auto')` in both tables, so an
unexpected value cannot be stored or read back.

## Migrations

`data/migrations/001_initial.sql` is embedded with `include_str!` and applied by
`database::migrations::run`, tracked in `PRAGMA user_version`. Each migration and
its version bump run in one transaction: a failure leaves the previous version
intact. Published migrations are never edited; append `002_*.sql` and a new entry
in `MIGRATIONS`.

## Deletion semantics

Deleting an application removes its preferences and its lifecycle history
(cascade). **Profiles are intentionally not linked by foreign key**, so engine
profile metadata survives application deletion and no future profile directory is
dropped as a side effect of a row delete.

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
