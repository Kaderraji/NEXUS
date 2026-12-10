# NEXUS Phase 2B.1 — Profile and Database Foundation

**Phase:** 2B.1 (implementation, first stage of 2B)
**Branch:** `feat/phase-1-foundation` (uncommitted, as the phase requires)
**Date:** 2026-12-10
**Gate verdict:** PASS (see §11)

---

## 1. Executive summary

Phase 2B.1 adds the storage foundation the runtime layer will stand on, without
adding any runtime. Three things now exist that did not:

1. **Database-enforced profile ownership.** Schema version 2 adds
   `applications.profile_id REFERENCES profiles(id) ON DELETE RESTRICT`. The
   migration rebuilds the table (SQLite cannot add a constraint in place) and is
   careful about the two traps that makes possible: foreign keys must be off
   around the `DROP TABLE` or the cascade clauses delete the user's preferences
   and lifecycle history, and the rebuild must be validated before commit because
   enforcement is off while it runs.
2. **A profile filesystem abstraction** (`src/profiles.rs`): deterministic
   `profiles/<uuid>/` paths, an `owner.json` identity marker, `0700`/`0600`
   permissions, and explicit `Missing` / `Empty` / `Valid` / `Foreign` /
   `Corrupt` / `Unavailable` states. It never adopts data it did not create and
   never deletes data it did.
3. **The `Error → Launching` retry edge**, documented as user-requested only.

The application registry now creates the profile directory with the application
and rolls it back if the insert fails; deleting an application leaves profile
storage untouched (and the new foreign key blocks removing a referenced profile
row); changing an engine allocates a **new** profile and keeps the old one.

**Evidence:** 54 tests pass, `fmt`/`clippy`/`check`/`build`/`make check` are
green, and the v2 migration was executed against a copy of a real version-1
database (1 application, 2 profiles) with every row, preference, lifecycle event
and profile UUID preserved. The live database file was not migrated.

Two implementation decisions worth flagging before review:

- **Orphans abort the migration.** A v1 database whose application references a
  missing profile cannot be made valid without inventing rows. Migration 002
  therefore fails a guard first and leaves the database at version 1, untouched.
  That is a deliberate refusal, not an oversight (§3.4).
- **Engine changes never reuse a profile.** Website data is not portable between
  engines, so the old profile is retained and unreferenced rather than converted.
  No engine migration is implemented (§4.3).

---

## 2. Existing architecture inspected

Read before changing anything:

| File | What it established |
|---|---|
| `src/models/profile.rs` | `Profile { id, engine, storage_path, created_at }`, metadata only |
| `src/models/app.rs` | `BrowserEngine::{WebKit, Chromium, Auto}`, URL validation, `AppConfig` |
| `src/database/migrations.rs` | `PRAGMA user_version`, one transaction per migration |
| `src/database/connection.rs` | `foreign_keys = ON`, WAL, 5 s busy timeout |
| `src/database/repositories.rs` | prepared statements, `ProfileRepository::insert/get`, constraint mapping |
| `data/migrations/001_initial.sql` | v1 schema: `applications.profile_id` with **no** FK, profiles never deleted |
| `src/core/app_registry.rs` | `create_app` wrote profile + app + preferences in one transaction; the profile directory was never created |
| `src/core/lifecycle.rs` | 9 states, 15 transitions, `Error` terminal |
| `src/config/settings.rs` | `Paths::profiles_dir()` already existed and was created by `ensure()` |
| `research/phase-2a/PHASE2A_ARCHITECTURE_REPORT.md` | proposed FK + rebuild, `owner.json`, `Error → Launching` |

The Phase 2A report was treated as a proposal, not as fact. Two differences
between it and the source mattered:

- The report said `Paths::profiles_dir()` "already exists and is created"; true,
  but the directory was empty and `create_app` never wrote into it.
- The report suggested `profiles.app_id` was *considered and rejected*. The code
  confirms the single-edge model, so no reverse column was added.

---

## 3. Migration design

### 3.1 The change

```sql
-- data/migrations/002_profile_integrity.sql
applications.profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE RESTRICT
```

`RESTRICT` is the deletion policy: a profile row cannot be deleted while an
application references it. Deleting an *application* is unaffected — it is the
child side — which preserves the Phase 1 rule that application deletion never
destroys profile storage.

### 3.2 Why the migration runner had to change

Two independent hazards:

1. **Cascade on drop.** `DROP TABLE applications` performs an implicit `DELETE`.
   With foreign keys enabled, `app_preferences` and `lifecycle_events` (both
   `ON DELETE CASCADE`) would be emptied. The rebuild therefore runs with
   `PRAGMA foreign_keys = OFF`.
2. **Pragma placement.** `PRAGMA foreign_keys` is a no-op inside a transaction.
   The runner now executes `PRAGMA foreign_keys = OFF` **before**
   `connection.transaction()`, and `ON` again afterwards — including on the error
   path, so a connection is never returned with enforcement disabled.

Because enforcement is off during the rebuild, the migration verifies itself
before commit:

```rust
let violations: i64 =
    transaction.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| row.get(0))?;
if violations > 0 {
    return Err(NexusError::Data(format!(
        "migration {} would leave {violations} foreign-key violation(s); rolled back",
        migration.version
    )));
}
```

A violation discards the whole migration and the version stays where it was.

### 3.3 The rebuild itself

`applications_new` is created with the foreign key, rows are copied verbatim
(including `profile_id`, so profile UUIDs do not change), the old table is
dropped, the new one renamed, and `idx_applications_name` recreated with its
original name. The `engine` `CHECK` constraint is preserved in the new table.

### 3.4 Orphaned data refuses to migrate

A v1 database can only contain an orphan through external corruption (Phase 1
always created the profile in the same transaction). Two options were rejected:

- inserting a placeholder profile would invent an identity and point an
  application at an empty engine directory;
- copying the orphan row and hoping the FK is never enforced would defeat the
  migration's purpose.

Instead the SQL aborts:

```sql
CREATE TEMP TABLE migration_guard (ok INTEGER NOT NULL CHECK (ok = 1));
INSERT INTO migration_guard (ok)
VALUES (CASE WHEN EXISTS (
    SELECT 1 FROM applications a LEFT JOIN profiles p ON p.id = a.profile_id
    WHERE p.id IS NULL
) THEN 0 ELSE 1 END);
```

A `CHECK` failure raises `SQLITE_CONSTRAINT`, which `run` maps to
`NexusError::Data("migration 2 failed: …")`, the transaction rolls back, and the
database stays at version 1 with all rows intact. Tested
(`migration_refuses_an_application_with_no_profile`).

### 3.5 Verification on a copy of a real version-1 database

The only existing database on this machine is the Phase 1.1 harness database
(under the temporary validation `HOME`); no user-home database exists. It was
copied with SQLite's backup API and migrated by a disposable verifier that links
the crate's own `database::open` and `run_migrations`:

```
before: version=1 apps=1 profiles=2 prefs=1 events=0 fk_violations=0 indexes=1
after:  version=2 apps=1 profiles=2 prefs=1 events=0 fk_violations=0 indexes=1
fk: applications.profile_id -> profiles
orphaned applications: 0
insert with unknown profile: rejected
delete referenced profile: restricted
second run: version=2 apps=1 profiles=2 prefs=1 events=0 fk_violations=0 indexes=1
```

(The duplicated `version=` in the tool's output is its own formatting; it prints
the version twice.)

`PRAGMA integrity_check` on the migrated copy: `ok`. The resulting schema:

```sql
CREATE TABLE IF NOT EXISTS "applications" (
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
CREATE INDEX idx_applications_name ON applications(name);
```

The source file was opened only for the backup; its schema version is still 1, it
still has 1 application and 2 profiles, and `integrity_check` is `ok`. Honest
detail: SQLite checkpointed the source's WAL while the backup was taken, so the
file's mtime changed. No row or schema changed.

---

## 4. Profile ownership model

### 4.1 One edge, one owner

```
applications ──profile_id──▶ profiles ──storage_path──▶ <data>/profiles/<uuid>/
```

`applications.profile_id` remains the single stored edge. No `profiles.app_id`
was added: it would duplicate the same relationship, could drift, and adds
nothing that `profiles LEFT JOIN applications` cannot answer.

### 4.2 One profile per application, not reusable

- A profile is created with its application and is never assigned to another.
- `update_app` **discards** any caller-supplied `profile_id` when the engine is
  unchanged (`an_ordinary_update_cannot_reassign_the_profile`), so an edit form
  cannot silently move an application onto another app's data.
- Profiles are not shared, pooled or cloned.

### 4.3 Engine changes

`profiles.engine` records the layout the data belongs to. WebKit and Chromium
storage are structurally incompatible, so:

| Situation | Behaviour |
|---|---|
| Engine unchanged | profile kept, `profile_id` forced back to the existing value |
| Engine changed | new profile UUID, new directory, new `profiles` row; app row updated in the same transaction |
| Old profile | row and directory retained, unreferenced — switching back creates *another* new profile, it does not recycle |
| Cross-engine migration | **not implemented**; documented as out of scope for this stage |

If the new profile cannot be created or the rows cannot be written, the fresh
directory is removed again (nothing but `owner.json` exists at that point) and the
application is left on its previous profile.

---

## 5. Filesystem layout and permissions

```
<XDG data>/nexus/profiles/           created by Paths::ensure()
└─ <profile-uuid>/                 0700, created with the application
   ├─ owner.json                   0600, atomic write (tmp + rename)
   ├─ webkit/                      NOT created here — engine adapter's job
   └─ chromium/                    NOT created here — engine adapter's job
```

`owner.json`:

```json
{
  "schema": 1,
  "app_id": "…",
  "profile_id": "…",
  "engine": "webkit",
  "created_by": "nexus/0.1.0"
}
```

### 5.1 States

| State | Meaning | `create` behaviour |
|---|---|---|
| `Missing` | no directory | creates directory + owner file |
| `Empty` | directory with no entries and no owner file (crash between `mkdir` and the write) | adopts by writing the owner file |
| `Valid` | owner file consistent with the expected identity | idempotent success |
| `Valid` (different identity) | belongs to another application | **error**, untouched |
| `Foreign` | non-empty, no owner file | **error**, untouched |
| `Corrupt` | unreadable owner file, schema mismatch, profile-id mismatch, symlink, or not a directory | **error**, untouched |
| `Unavailable` | I/O error while inspecting (permissions, disk) | **error** |

### 5.2 Path safety

- The profiles root must be absolute and must contain no `.`, `..` or prefix
  components. `Path::components()` normalises `.` away, so the check also scans
  the textual path — the test covers `/tmp/./profiles`, which the component walk
  alone would accept.
- Composition is always `root.join(uuid.to_string())`; a display name never
  reaches a path.
- `ProfileStore::verify_record` re-derives the path from `profile.id` and rejects
  a stored `storage_path` that is relative, contains `..`, or does not equal the
  derived path. The database is not trusted input.
- A profile path that is a symlink is reported `Corrupt` rather than followed.

### 5.3 No implicit deletion

- `delete_app` removes the row; the profile row and directory stay.
- The foreign key blocks deleting a referenced `profiles` row.
- `discard_new` is the only removal in this phase. It exists solely to roll back
  a directory this call just created, and refuses unless the directory contains
  nothing but `owner.json` (tested: adding a file makes it refuse).
- No "delete profile" API, command or UI exists.

---

## 6. Lifecycle change

`src/core/lifecycle.rs`:

```rust
// A failed attempt may be retried by the user. This is the only exit
// from `Error`, and nothing retries automatically: NEXUS never loops
// a failing launch.
AppState::Error => &[AppState::Launching],
```

- `Error → Active`, `Error → Installed`, and self-transitions remain rejected.
- Rejected transitions still write no event (`error_cannot_be_recovered_without_launching_first`).
- A retry is recorded like any other transition, in insertion order, with the
  failure cause left in the failed attempt's `details`
  (`retry_after_error_is_recorded_as_a_new_attempt`).
- No automatic retry loop, timer, supervisor or engine hook exists.

`docs/LIFECYCLE.md` no longer calls `Error` terminal and documents the edge as
explicit user retry.

---

## 7. Tests and exact results

`cargo test --locked`:

| Suite | Tests | Result |
|---|---|---|
| unit (`src/lib.rs`) | 21 | ok |
| `tests/database_tests.rs` | 14 | ok |
| `tests/lifecycle_tests.rs` | 8 | ok |
| `tests/profile_tests.rs` | 4 | ok |
| `tests/registry_tests.rs` | 7 | ok |
| **total** | **54** | **all pass** |

New coverage mapped to the brief:

| Requirement | Test |
|---|---|
| Existing database migration | `schema_v2_upgrade_preserves_every_existing_row` |
| Migration idempotency | same test (second run) + `migrations_create_schema_and_are_idempotent` |
| Foreign-key enforcement | `unknown_profile_references_are_rejected_after_the_migration` |
| Valid profile reference | `application_crud_round_trip` (inserts a profile first) |
| Invalid profile reference rejected | `unknown_profile_references_are_rejected_after_the_migration` |
| Profile deletion restriction | `profile_deletion_is_restricted_while_an_application_references_it` |
| Application deletion preserving profile data | `deleting_an_application_cascades_but_keeps_the_profile`, `deleting_an_application_keeps_its_profile_directory` |
| Lifecycle and preferences preservation | `schema_v2_upgrade_preserves_every_existing_row` |
| Existing profile UUID preservation | same test (`profile_id` compared verbatim) |
| Stable path generation | `paths_are_stable_and_derived_from_the_uuid` |
| Directory creation + permissions | `create_writes_an_owner_file_and_restrictive_modes` |
| Existing directory handling | `create_is_idempotent_for_the_same_owner`, `foreign_directories_are_never_taken_over` |
| Invalid UUID/path handling | `relative_and_traversing_roots_are_rejected`, `stored_paths_that_escape_the_profiles_directory_are_rejected` |
| Missing profile detection | `empty_and_missing_profiles_are_distinguished_and_adoptable` |
| No implicit deletion | `discard_new_refuses_to_remove_profile_data`, `deleting_an_application_keeps_its_profile_directory` |
| `Error → Launching` succeeds / persisted / ordering | lifecycle unit test + `retry_after_error_is_recorded_as_a_new_attempt` |
| Invalid transitions still rejected | `error_cannot_be_recovered_without_launching_first`, existing invalid-transition test |

All tests use in-memory databases and temporary directories; nothing touches the
real XDG paths.

### 7.1 Full gate output

```
cargo fmt --check                       → fmt: OK
cargo clippy --locked --all-targets --all-features -- -D warnings → clippy: OK
cargo check --locked --all-targets      → Finished
cargo test --locked                     → 54 passed, 0 failed
cargo build --locked                    → Finished
make check (repo root)                  → build, tests, fmt: OK, clippy: OK, lint OK
```

---

## 8. Files changed

| Path | Change |
|---|---|
| `data/migrations/002_profile_integrity.sql` | **new** — FK rebuild, orphan guard, index recreation |
| `src/profiles.rs` | **new** — layout, owner, states, create/inspect/verify/discard + 10 unit tests |
| `src/database/migrations.rs` | migration list, FK-off window, pre-commit `foreign_key_check` |
| `src/core/app_registry.rs` | profile creation with rollback, engine-change profiles, forced ownership |
| `src/core/lifecycle.rs` | `Error → Launching`, updated unit test |
| `src/models/profile.rs` | documented ownership/engine rules, `matches_engine` |
| `src/error.rs` | `NexusError::Profile` |
| `src/lib.rs` | expose `profiles` |
| `tests/database_tests.rs` | 4 migration/FK tests, profile helper for direct-repository tests |
| `tests/lifecycle_tests.rs` | 2 retry tests, updated transition table |
| `tests/profile_tests.rs` | **new** — 4 integration tests |
| `tests/registry_tests.rs` | profile directory assertion updated for v2 |
| `docs/ARCHITECTURE.md`, `docs/DATABASE.md`, `docs/LIFECYCLE.md`, root `docs/STATUS.md` | documentation of v2, profile ownership, retry |

Unchanged: `Cargo.toml`, `Cargo.lock`, all UI files, `src/config`, `src/database/connection.rs`,
`src/database/repositories.rs`, Phase 0 / 0.5 / 1.1 / 2A research (the Phase 2A
report remains untracked from the previous phase and was not edited).

---

## 9. Known limitations

1. **`BrowserEngine::Auto` remains unresolved.** It is stored and displayed as
   "not decided"; `ProfileLayout::engine_dir(Auto)` returns an error by design.
   Resolution belongs to a later stage.
2. **No profile deletion, backup or engine migration.** Only the retention rules
   that protect them exist (§5.3, §4.3).
3. **`owner.json` is written before the database commit.** If the process dies
   between the two, the directory exists with no row. That is recoverable: an
   empty directory is adoptable, and a subsequent create writes the owner file.
   The reverse order (commit then directory) was rejected because it can leave an
   application with no storage.
4. **Permissions are enforced on Unix only**; `set_mode` is a no-op elsewhere.
   The project targets Linux.
5. **Path canonicalisation is not performed.** The root is validated for
   traversal and the profile directory is rejected if it is a symlink, but the
   parent chain of the XDG directory is trusted, as it is for every other NEXUS
   file.
6. **Migration discipline is manual.** Any future migration that rebuilds a table
   referenced by cascade children must rely on the same FK-off window; the runner
   does this automatically, but the pre-commit check is what proves correctness,
   so migrations must not perform multi-step changes that leave temporary
   violations at commit time.
7. **The real-database verification used the Phase 1.1 harness database**, since
   no user-home database exists on this machine. Its WAL was checkpointed by the
   backup (mtime changed); schema version and rows are unchanged.
8. **Engine directories are not created.** That is deliberate: creating
   `webkit/` or `chromium/` before an engine exists would assert an
   initialisation that has not happened.

---

## 10. Scope compliance statement

Authorised in this phase: database migration, profile model, storage abstraction,
lifecycle edge, tests, documentation, report. Delivered exactly that.

Not done, as required:

- no `webkit6` dependency (Cargo.toml and Cargo.lock are byte-identical);
- no WebKitGTK code, settings, sessions or views;
- no Chromium process launch, argv builder or detection;
- no engine adapter or trait;
- no browser window, navigation or URL loading;
- no runtime supervisor, scheduler, resource monitor or memory policy;
- no profile deletion feature;
- no UI change (no `src/ui/*` file touched);
- no system package installation or configuration change;
- no Phase 0, 0.5, 1.1 or 2A research modification;
- no commit and no push;
- the live database was not migrated — the migration ran on a copy.

`git status` shows only the files listed in §8 plus the untracked Phase 2A report
from the previous phase.

---

## 11. Gate verdict

| Criterion | Result | Evidence |
|---|---|---|
| Safe migration with existing data preserved | **Pass** | v1→v2 test preserving app, profile UUID, preferences, history, index; real-copy run |
| Database-enforced profile ownership | **Pass** | FK present, unknown reference rejected, referenced profile deletion restricted |
| Correct profile path abstraction | **Pass** | deterministic UUID paths, traversal rejected, record verification, state machine |
| No implicit profile deletion | **Pass** | deletion tests, `discard_new` guard, FK `RESTRICT` |
| Correct explicit retry transition | **Pass** | table + two persistence tests |
| All required tests pass | **Pass** | 54/54, full gate output in §7.1 |
| No unrelated changes | **Pass** | §8 diff, no dependency/UI/browser changes |
| No browser integration | **Pass** | §10 |

**Verdict: PASS.**

Residual risk is confined to the limitations in §9, none of which can lose data:
they are unimplemented features (engine resolution, profile deletion, backup) or
environmental caveats (non-Unix permissions, trusted XDG root, harness database
used for the real-copy check).

Phase 2B.1 stops here. Phase 2B.2 — engine domain types and the Chromium argv
builder — has not been started.
