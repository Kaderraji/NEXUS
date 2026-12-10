# NEXUS Phase 2B.1.1 — Profile Ownership Uniqueness Audit

**Phase:** 2B.1.1 (audit + migration 3)
**Branch:** `feat/phase-1-foundation` (uncommitted, as the phase requires)
**Date:** 2026-12-10
**Gate verdict:** PASS

---

## 1. Executive summary

The audit found a real gap: schema version 2 enforced *existence*
(`applications.profile_id → profiles(id)`) but **not uniqueness**. Two
applications could reference the same profile, and therefore share its cookies,
local storage, IndexedDB and service workers — a direct violation of the Phase 2A
isolation requirement. Application-level registry checks are not sufficient,
because the invariant must survive SQL issued outside the registry.

**Migration 3** adds `CREATE UNIQUE INDEX idx_applications_profile ON applications(profile_id)`.
It rebuilds nothing (the column and foreign key were already correct), it first
counts duplicate owners and aborts with a self-describing guard
(`duplicate_profile_owners = 0`) if any exist, and it is validated on copies of
the real version-2 database in both states:

- clean v2 → v3: index added, 1 application / 2 profiles / 1 preference / 0 events
  preserved, `integrity_check = ok`, shared-profile insert **rejected**,
  foreign key still enforced, second run idempotent;
- duplicate v2 → **migration refuses**: version stays 2, both applications intact,
  no index created, integrity ok.

**59 tests pass** (was 54), all gates green.

One boundary is documented rather than silently glossed: SQLite cannot know that
an *orphaned* profile once belonged to a deleted application, so a unique index
alone cannot forbid a brand-new application from adopting an orphan. That reuse is
refused by the two layers that can see ownership — the registry always allocates a
fresh UUID, and `owner.json` names the original application (§3.3).

---

## 2. Audit findings

### 2.1 What version 2 actually contained

```sql
profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE RESTRICT
```

No `UNIQUE`, no unique index. SQLite metadata on a migrated version-2 database
(`/tmp/nexus-2b1/live-copy.db`, produced by Phase 2B.1 and re-opened read-only):

```
user_version: 2
index_list:  [(0, 'idx_applications_name', 0, 'c', 0),
              (1, 'sqlite_autoindex_applications_1', 1, 'pk', 0)]
index_info idx_applications_name: [(0, 1, 'name')]
foreign_key_list: [(0, 0, 'profiles', 'profile_id', 'id', 'NO ACTION', 'RESTRICT', 'NONE')]
```

The only unique index is the primary key's automatic index. Nothing constrains
`profile_id`, so the following is accepted by version 2:

```sql
INSERT INTO applications (…, profile_id, …)
SELECT 'second', …, profile_id, … FROM applications LIMIT 1;   -- allowed at v2
```

### 2.2 Where registry checks were insufficient

`AppRegistry::create_app` always allocates a new UUID and `update_app` forces the
existing `profile_id`, so the *product* could not produce a duplicate. But the
invariant is a data invariant, not a calling convention: a restored backup, a
maintenance script, a future importer or a bug in a repository method could all
bypass those paths. The database is the only place the rule cannot be
circumvented.

---

## 3. Migration 3 design

### 3.1 Unique index, not a rebuild

The column, its `NOT NULL` and its foreign key were already correct; only
uniqueness was missing. A unique index expresses exactly that, in one statement,
without the cascade-sensitive `DROP TABLE` dance that migration 2 needed. It also
costs nothing to reverse and cannot lose rows on success.

### 3.2 Refusing duplicates with a named guard

```sql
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
```

The failing statement raises `SQLITE_CONSTRAINT` inside the migration
transaction, which `database::migrations::run` maps to
`NexusError::Data("migration 3 failed: CHECK constraint failed: duplicate_profile_owners = 0")`.
Because the failure happens before commit, nothing is changed: version stays 2,
every row stays, no index is created, and the runner still restores
`PRAGMA foreign_keys = ON` before returning.

The guard is deliberate rather than relying on the index's own error: "UNIQUE
constraint failed: applications.profile_id" does not tell an operator how many
applications are affected or that the refusal was intentional.

### 3.3 What the schema cannot decide: reuse of retained profiles

A profile row carries no former owner, so at SQL level an orphaned profile (from a
deleted application) is indistinguishable from a fresh one. A unique index permits
one application to reference it, and no CHECK constraint can see the difference.
Reuse is therefore refused where ownership is observable:

1. **Registry:** `create_app` always mints a new profile UUID; `update_app`
   discards a caller-supplied `profile_id`.
2. **Filesystem:** `ProfileStore::create` compares the requested `ProfileOwner`
   with `owner.json`; a profile owned by another application is an error and is
   never rewritten (`an_owned_profile_is_not_reassigned_to_another_application`).

Test `a_retained_profile_is_not_reused_by_a_new_application` covers the
end-to-end case: delete an application, create another, assert the new profile id
differs, the old directory survives, and its owner still names the deleted
application.

A database trigger that forbade `UPDATE applications SET profile_id = …` would
close the remaining reassignment hole, but it is a new mechanism with its own
failure modes and was not requested; it is listed as a limitation (§6).

---

## 4. Verification on copies of the real database

### 4.1 Clean version-2 copy → version 3

```
before: version=2 apps=1 profiles=2 prefs=1 events=0 fk_violations=0 integrity="ok"
after:  version=3 version=3 apps=1 profiles=2 prefs=1 events=0 fk_violations=0 integrity="ok"
index: idx_applications_profile unique=1
index: idx_applications_name unique=0
index: sqlite_autoindex_applications_1 unique=1
shared profile insert: rejected
unknown profile insert: rejected
delete referenced profile: restricted
second run: version=3 version=3 apps=1 profiles=2 prefs=1 events=0 fk_violations=0 integrity="ok"
```

(The duplicated `version=` is the verifier printing the version and then the count
summary; it is formatting, not a second migration.)

### 4.2 Version-2 copy with duplicate ownership → refused

The copy was given a second application sharing the existing profile (legal at
version 2):

```
apps|2
distinct profiles|1
before: version=2 apps=2 profiles=2 prefs=1 events=0 fk_violations=0 integrity="ok"
migration failed: data integrity error: migration 3 failed:
                  CHECK constraint failed: duplicate_profile_owners = 0
state:  version=2 apps=2 profiles=2 prefs=1 events=0 fk_violations=0 integrity="ok"
index present after failure: 0
```

### 4.3 Metadata after upgrade

```
index: idx_applications_profile unique=1   -- on (profile_id)
index: idx_applications_name     unique=0  -- unchanged
sqlite_autoindex_applications_1  unique=1  -- primary key
```

The live/harness database itself was not migrated. The only database on this
machine is the Phase 1.1 harness database; all migration runs used file copies.

---

## 5. Tests and results

`cargo test --locked`:

| Suite | Tests | Result |
|---|---|---|
| unit (`src/lib.rs`) | 22 | ok |
| `tests/database_tests.rs` | 17 | ok |
| `tests/lifecycle_tests.rs` | 8 | ok |
| `tests/profile_tests.rs` | 5 | ok |
| `tests/registry_tests.rs` | 7 | ok |
| **total** | **59** | **all pass** |

New in this phase:

| Required test | Test |
|---|---|
| 1. First application may reference a profile | `a_profile_cannot_be_owned_by_two_applications` (first insert succeeds) |
| 2. Second application cannot reference the same profile | same test (second insert rejected, row count stays 1) |
| 3. Two applications may reference different profiles | same test (third application, two rows) |
| 4. Deleting an application preserves its profile | `deleting_an_application_keeps_its_profile_directory` (from 2B.1, still passing) |
| 5. Retained profile is not silently reusable | `a_retained_profile_is_not_reused_by_a_new_application`, `an_owned_profile_is_not_reassigned_to_another_application` |
| 6. Migration preserves all existing records | `schema_v3_adds_a_unique_index_and_preserves_records`, `schema_upgrade_from_v1_preserves_every_existing_row` |
| 7. Duplicate ownership fails safely | `migration_refuses_duplicate_profile_ownership` |
| 8. Foreign key and integrity remain clean | assertions inside tests 6/7 plus the copy runs in §4 |

`migration_refuses_duplicate_profile_ownership` asserts the error message names
`duplicate_profile_owners`, that the version is still 2, both applications remain,
`idx_applications_profile` does not exist, and `PRAGMA foreign_keys` is back on.

### 5.1 Gate output

```
cargo fmt --check                                         → fmt: OK
cargo clippy --locked --all-targets --all-features -- -D warnings → clippy: OK
cargo check --locked --all-targets                        → Finished
cargo test --locked                                       → 59 passed, 0 failed
cargo build --locked                                      → Finished
make check (repo root)                                    → fmt: OK, clippy: OK,
                                                             build/tests/lint OK
```

---

## 6. Files changed

| Path | Change |
|---|---|
| `data/migrations/003_profile_uniqueness.sql` | **new** — duplicate guard + unique index |
| `src/database/migrations.rs` | migration 3 registered |
| `tests/database_tests.rs` | v2 fixture + 3 new tests (upgrade, duplicate refusal, shared-profile rejection); v1/v2 expectations now 3 |
| `tests/profile_tests.rs` | retained-profile reuse test |
| `src/profiles.rs` | unit test: an owned profile is not reassigned to another application |
| `docs/DATABASE.md` | schema v3, uniqueness section, migration 3 notes |
| `docs/ARCHITECTURE.md` | ownership enforced by the database, not only the registry |
| `research/phase-2b.1.1/PHASE2B_1_1_REPORT.md` | this report |

Unchanged: `Cargo.toml`, `Cargo.lock`, all UI files, engine code (none exists),
Phase 0 / 0.5 / 1.1 / 2A / 2B.1 research, and the Phase 2B.1 report.

### Known limitations

1. **Reassignment at raw SQL level is not blocked by a trigger.** A direct
   `UPDATE applications SET profile_id = <orphan>` passes the unique index; the
   registry prevents it and the filesystem owner check would reject the
   directory, but the database alone does not. Closing this needs a trigger,
   which is a separate decision.
2. **Orphan reuse is refused in application code, not by the schema** (§3.3).
3. **The guard's only signal is a constraint failure.** The message names the
   invariant; it does not enumerate the offending profile ids. An operator can
   run the same `GROUP BY` query from the report.
4. **No profile-deletion, backup or engine-migration feature** exists; the
   uniqueness rule only protects retention.
5. **`BrowserEngine::Auto` remains unresolved** and has no engine directory.

---

## 7. Scope compliance

Authorised: audit, migration if missing, tests, verification on copies, report.
Delivered exactly that. No WebKitGTK, Chromium, engine abstraction, UI change,
profile deletion, unrelated schema change, dependency change, package install,
commit, push, or edit to earlier research.

`git status` shows only the files above (plus the untracked Phase 2B.1 artifacts
from the previous phase, untouched).

---

## 8. Gate verdict

| Criterion | Result | Evidence |
|---|---|---|
| Uniqueness enforced by the database | **Pass** | `idx_applications_profile` UNIQUE on `profile_id`; shared-profile insert rejected |
| SQL outside the registry rejected | **Pass** | `a_profile_cannot_be_owned_by_two_applications` uses repositories/SQL directly |
| Existing records preserved | **Pass** | v1→v3 and v2→v3 tests; real-copy run with identical counts and UUIDs |
| Duplicate ownership detected before constraint | **Pass** | named guard, error message, version stays 2, no index |
| Migration idempotent | **Pass** | second `run` returns 3, counts unchanged |
| Rollback on failure | **Pass** | transaction aborted, no partial index, FK pragma restored |
| Orphan retention and non-reuse | **Pass** | deletion test, reuse tests at registry and filesystem level |
| Foreign-key and integrity checks clean | **Pass** | `pragma_foreign_key_check` 0, `integrity_check` ok |
| No unrelated changes | **Pass** | §6 diff |

**Verdict: PASS.**

The one residual gap — a raw `UPDATE` can reassign a profile to an existing
application without changing its uniqueness — is documented, not hidden, and is
not reachable through NEXUS code. Phase 2B.2 has not been started.
