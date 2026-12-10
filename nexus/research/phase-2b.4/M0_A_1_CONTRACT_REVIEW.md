# NEXUS Phase 2B.4 / M0-A.1 — Coordinator Contract Final Clarification

**Date:** 2026-12-10
**Branch:** `feat/phase-1-foundation`
**HEAD:** `44482a0db8d44de06b00e6c7c1132705542d121b` (unchanged)
**Authorized writes:** `PHASE2B_4_ARCHITECTURE_AUDIT.md` (in place) and this
report. Nothing else.
**Verdict:** **READY FOR M0-B.** Both contradictions are resolved in the audit,
every affected statement now agrees, and the corrected concurrency test needs no
production change. Two items are carried into M0-B/M2 as explicit acceptance
conditions (§12), not as open design questions.

---

## 1. Executive summary

Two defects were found in the M0-A clarification. Both are fixed in
`PHASE2B_4_ARCHITECTURE_AUDIT.md`, with the superseded text retained and marked.

| # | Defect | Resolution | Audit location |
|---|---|---|---|
| A | The §8.13.6 "stale validation" test was **sequential**: `a.commit_plan` returned before `b.commit_plan` was called, so no lock was ever held across the competing attempt and the two writers never contended | Replaced with a two-thread, two-connection test whose ordering is *proven* by a barrier plus SQLite's own busy handler; no sleeps | §8.13.6, lines 1495–1750 |
| B | `decide` was declared pure (§8.13.2) but `Decision.action` carried a `RuntimeToken` (§8.13.3), while §8.6 gave generation ownership to the coordinator and called it "the host's monotonic counter" | Split the pure **obligation** (`Intent`) from the allocated **identity** (`Action { token }`); the coordinator allocates one generation *after* the commit succeeds, for `Spawn`/`Track` only | §8.13.3 (operative types), §8.13.10 (ownership) |

Nothing was implemented, staged, committed or pushed. The two files are the only
ones whose mtime moved (§10.3).

---

## 2. Baseline and method

Recorded before the first edit:

```
git rev-parse HEAD                 44482a0db8d44de06b00e6c7c1132705542d121b
git rev-parse --abbrev-ref HEAD    feat/phase-1-foundation
git diff --cached --stat           (empty)
git status --porcelain=v1          23 modified tracked files, 17 untracked entries
```

Method: read §8.2, §8.3, §8.4, §8.5, §8.6 and §8.13 of the audit; then read the
implementation the contract constrains — `src/core/app_registry.rs`,
`src/database/connection.rs`, `src/database/repositories.rs`,
`src/core/lifecycle.rs`, `src/models/app.rs`, `data/migrations/001_initial.sql`,
and the two host generation counters (`src/ui/app_window.rs`,
`src/chromium/mod.rs`). Claims below cite what was read, not what was assumed.
One external lookup was made: the rusqlite 0.43.0 API page for
`Connection::busy_handler`/`busy_timeout` (§6.3).

---

## 3. Correction A — what was wrong with the retired test

The M0-A sketch was:

```rust
assert_eq!(b.state(app.id)?, AppState::Active);        // b has read the old row
a.commit_plan(app.id, &[Unloading, Unloaded])?;        // a closes it
let error = b.commit_plan(app.id, &[Unloading, Unloaded]).unwrap_err();
```

It cannot fail for the reason it claims:

1. **No lock is held across B's attempt.** `a.commit_plan` runs to completion,
   transaction committed and released, *before* `b.commit_plan` is called. The
   two writers are sequential, so nothing is serialized and nothing contends.
2. **The asserted "old read" is not an input to anything.** `AppRegistry::state`
   (`app_registry.rs:188-192`) opens its own read; `commit_plan` performs its own
   read inside its transaction. The `assert_eq!` proves only that A had not yet
   committed.
3. **The stated failure ("accepted at the second `transition`") describes the
   legacy path.** It is true of `AppRegistry::transition`, which reads at
   `app_registry.rs:202` before opening the transaction at `:214`, but it is not a
   property of concurrent access and would not distinguish a `commit_plan` that
   re-reads without a lock.

The paragraph is retained in the audit and marked **Retired (M0-A.1)**, with the
reason stated there rather than deleted (audit line 1495).

---

## 4. Correction A — the corrected test

Audit §8.13.6, lines 1509–1637. Two independent connections to one temporary
**file** database (`open_in_memory` cannot back two connections). Writer A is an
independent connection; writer B is an `AppRegistry` under test.

| Requirement | Mechanism in the test |
|---|---|
| 1. Two independent connections, same temp file | `file_db(label)` creates the temp root, opens, migrates once; A uses `Connection::open(&path)`, B uses `database::open(&path)` inside `AppRegistry::new` |
| 2. A acquires `BEGIN IMMEDIATE` | `writer_a.transaction_with_behavior(TransactionBehavior::Immediate)` |
| 3. A reads and validates | `SELECT next_state ... ORDER BY id DESC LIMIT 1`, then `AppState::parse(..).check_transition(..)` for both steps, inside A's transaction |
| 4. B attempts while A holds the lock | `Barrier::new(2)`: B cannot reach `commit_plan` before A holds it; B's **busy handler** then proves B is blocked on that lock |
| 5. A commits a sequence that invalidates B | raw inserts `active→unloading`, `unloading→unloaded` plus a sentinel `updated_at`, then `tx.commit()` |
| 6. B resumes after A commits | the busy handler blocks on `release_rx`; A commits, then sends `release`; SQLite retries `BEGIN IMMEDIATE` |
| 7. B reads latest → `InvalidTransition` | `assert!(matches!(outcome, Err(NexusError::InvalidTransition { .. })))` |
| 8. No partial events, no `updated_at` change | `history == 4` (A's two only), `state == Unloaded`, `updated_at == "1999-01-01T00:00:00Z"` |

**Why the synchronization is deterministic.** The busy handler is the hinge. It
is installed by the *test* on B's connection, which is possible because
`database::open` hands back the `Connection` before `AppRegistry::new` takes
ownership (`app_registry.rs:29-31`). It fires only when B's `BEGIN IMMEDIATE` is
refused, i.e. only while A holds the lock, and it blocks until A has committed.
So:

* requirement 4 is *proven* (the handler fired), not assumed from a delay;
* requirement 6 is *ordered* (the handler returns only after A's commit);
* no `sleep` appears anywhere; the two `recv_timeout(10 s)` calls are deadlock
  detectors and no assertion depends on elapsed time.

**Why the sentinel `updated_at`.** `timestamp_now()` is
`Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)`
(`models/app.rs:124-126`), so a B write in the same second as A's would be
indistinguishable by timestamp alone. A writes a value the clock cannot produce,
which makes "B touched nothing" an exact check; the event count is the second,
independent witness (`lifecycle_events.id` is `INTEGER PRIMARY KEY AUTOINCREMENT`,
`001_initial.sql:37`, and `history` orders by `id ASC`, `repositories.rs:229-233`).

**Kept: the held-lock timeout/rollback test** (audit lines 1661–1725). It now
uses a 50 ms `busy_timeout` on B's connection (`busy_timeout` takes `&self`,
`connection.rs:34`), asserts the failure is a SQLite busy error via
`is_busy()`, asserts history length, state and `updated_at` are unchanged, then
drops the lock and proves the *same* plan succeeds — i.e. nothing was consumed by
the failed attempt.

---

## 5. Correction A — why it fails on the deferred read-then-write order

Under the original order (`latest_state` read, `check_transition`, then a DEFERRED
`transaction()`), B's execution is:

1. `SELECT ... ORDER BY id DESC LIMIT 1` → `active`. A WAL reader does not wait
   for A's `RESERVED` lock, so the read succeeds and is **stale**.
2. `active → unloading → unloaded` validates in memory.
3. `BEGIN DEFERRED` succeeds; a deferred BEGIN takes no lock.
4. The first `INSERT` needs the write lock, is refused, and the busy handler
   fires. That handler firing is the test's evidence that B reached its write
   attempt while A held the lock — and therefore that B's read preceded A's
   commit. The ordering the old implementation depends on is now *proven*, not
   hoped for.
5. A commits and releases. B's retry holds a read snapshot older than the WAL
   end, so the upgrade fails with `SQLITE_BUSY_SNAPSHOT`, a distinct extended
   result code that SQLite does **not** hand to a busy handler.

The assertion is `Err(NexusError::InvalidTransition { .. })`. The old order
returns `Err(NexusError::Database(..))` with a snapshot/busy failure, so the test
fails at its first assertion. The alternative outcomes are caught too:

* if the upgrade succeeded instead (non-WAL or shared cache), B would append a
  second `unloading` whose `previous_state` is `active`, so `history == 4` fails;
* if B had waited for the lock before reading, the handler could not have fired
  at step 4, so the test would fail at the rendezvous rather than pass silently.

This is the difference between the retired sketch — which the old code fails for
an incidental reason — and the corrected test, which the old code fails for the
reason the contract is about.

---

## 6. Correction A — capability, and the limitation question

### 6.1 No implementation change is needed

The instruction was to document a limitation only if the architecture cannot
support the test. It can, so no limitation is claimed:

* `database::open(&path) -> Result<Connection>` (`connection.rs:15-23`) returns
  the connection to the test, which installs the busy handler before
  `AppRegistry::new(connection, root)` consumes it (`app_registry.rs:30-35`);
* `Connection::busy_handler` takes `&mut self` (rusqlite 0.43.0), so install-then-
  move works; `busy_timeout` takes `&self`, so the held-lock variant needs no
  ownership trick;
* the threads and channels are `std`;
* no crate thread, no dependency, no retry loop, no new API surface.

What *is* required is test scaffolding, listed as such: `file_db`,
`file_registry`, `insert_event`, `updated_at` (the existing helper
`tests/common/mod.rs:18-23` is in-memory).

### 6.2 What cannot be asserted

The test proves the *behaviour* (latest committed state wins, nothing partial
written). It does not attempt to prove the absence of a stale read on an
implementation that has one; it detects it through the failure mode above. No
claim beyond that is made.

### 6.3 One API detail flagged for M2, not asserted

The docs.rs page for rusqlite 0.43.0 shows
`busy_handler<F>(&mut self, Option<F>) where F: FnMut(i32) -> bool` and truncates
the remaining bounds. A capturing closure (`mpsc::Receiver` is `Send`) is
expected to compile; if the actual bound is stricter, the fallback is a plain
`fn` handler plus a `static` channel relay, which changes nothing about the
synchronization. This is recorded in the audit (lines 1745–1749) as a
pin-at-M2 item rather than asserted as fact.

---

## 7. Correction B — contradiction and chosen design

### 7.1 The three statements that could not all hold

| Source | Statement | Why it breaks |
|---|---|---|
| §8.13.2 | `decide` is pure: no I/O, no clock, no registry | a monotonic counter is mutable state |
| §8.13.3 (M0-A) | `Decision.action = Spawn { token }` / `Track { token }` | producing a `Decision` requires minting |
| §8.6 | "the coordinator mints … the host's monotonic counter" | there are two hosts, each counter is per `Surface`/`ChromiumHost` instance and starts at 0 per build (`app_window.rs:323-324`, `chromium/mod.rs:610-611`) |

A host counter also cannot survive the reconcile that adopts a Chrome process
started by a previous NEXUS run (§8.13.7), so "the host's counter" cannot be the
token authority even if purity were ignored.

### 7.2 The chosen separation

The preferred design from the authorization, adopted without deviation:

| # | Rule | Owner |
|---|---|---|
| 1 | The decision names the required action as `Intent { None, Spawn, Track }` — no token, no counter, no clock | `decide` — a **free function**, so purity is structural |
| 2 | The transitions are committed in one `BEGIN IMMEDIATE` transaction | `AppRegistry::commit_plan` |
| 3 | A generation is allocated **only after** the commit returned `Ok`, and only for `Spawn`/`Track` | `LifecycleCoordinator::allocate` |
| 4 | The executable plan receives the token; the adapter stores it with its runtime | `accept`, adapter |
| 5 | An observation whose token is not the app's current token is rejected **before** persistence | `observe` |
| 6 | `Nothing`, a non-tracking `Refused` and an `Err` mint nothing | `accept` |

Consequences, each now stated once in the audit:

* `Decision` has no field that could carry a token (`intent` is three unit
  variants), so the purity claim is checkable, not aspirational.
* A token is consumed exactly when a token is returned; the counter cannot drift
  on rejected plans.
* `Refused { track: Some(..) }` is still possible and still means "start
  nothing, keep observing" — the token is *identity*, not an action.
* An invalid plan returns `Err(InvalidTransition)` with no rows and no
  allocation.
* Tokens are process-local and never persisted: no runtime binding survives the
  process, and a surviving Chromium process is re-bound with a fresh token by
  reconcile. A persisted counter would be a second writer path with no payoff.
* Adapters stop being allocators: they store `token.generation` and keep their
  existing compare-and-drop, so the WebKit and Chromium mechanisms are unchanged
  in behaviour (engine differences preserved, no runtime trait).

Rejected alternatives (`&mut u64` into `decide`, placeholder tokens, adapters
minting, persisting the counter, a `static AtomicU64`) are tabulated with reasons
in §8.13.10.

---

## 8. Consistency sweep — every amended statement

| Location | Before | Now |
|---|---|---|
| §8 notice | one correction (M0-A) | plus a second-correction notice naming both M0-A.1 defects |
| §8.4 request table | `Adopt (token minted)` | annotated: content only, `Adopt` = `Track`, the parenthetical is superseded |
| §8.5 method | `transition_plan` | annotated: the operative name is `commit_plan`; signature kept as written |
| §8.6 | "the coordinator mints … the host's monotonic counter" | annotated, pointing to §8.13.10 |
| §8.13.2 | pure `decide(state, engine, trigger, evidence)` | `decide(state, engine, trigger)`: no token, evidence carried by `Trigger`, free function by construction |
| §8.13.3 | `Decision.action` carried the token | M0-A block retained and marked superseded; operative `Intent`/`Decision`/`Action` + `accept`/`allocate` + total mapping table added |
| §8.13.4 | token "optional, for tracking only" | "only when `track` is `Some`"; new invariants on generation consumption and on `Refused.track` not being an action |
| §8.13.5 | "may never produce `Action::Spawn`" | "may never return `Intent::Spawn`", with the no-allocation consequence |
| §8.13.6 | sequential test | retired marker + corrected test + failure analysis + capability check + kept held-lock test |
| §8.13.7 | "fresh token" | "fresh token (allocated on acceptance, §8.13.10)" |
| §8.13.8 | cite §8.6 | cite §8.6 "as amended by §8.13.10" |
| §8.13.9 | 5 obligations | 6: non-consumption in (1), both tests in (4), token purity/monotonicity in (6) |
| §9.1.4 | stale token | plus: re-allocation invalidates the previous token |
| §10 M1 | type list without `Intent`/`Decision` | includes them plus `accept`/`allocate`, gated on the purity test |
| §10 M2 | `transition_plan`, "two new two-connection tests" | `commit_plan`, "competing-writer and held-lock tests" |

A mechanical sweep of §8 for `mint`, `Adopt`, "host's monotonic counter",
`transition_plan` and `sleep` returns only (a) retained-original text, (b) text
immediately followed by a superseded/amended marker, or (c) the new operative
text that says the opposite. There is no unmarked contradictory statement left in
§8.13. The only surviving "two-connection" phrase is §8.5's note, which is
accurate for the corrected test.

**Carry-forward, not edited under this authorization:** `M0_A_CHECKPOINT_AUDIT.md`
§9 item 5 summarises the retired sketch as a "deterministic concurrency proof".
That file is outside this task's write authorization and stays as written; the
audit's §8.13.6 is operative.

---

## 9. Preserved history

Nothing was deleted. Each superseded passage is retained verbatim and marked:

1. §8.13.3, the M0-A `Decision`/`Action` block — **Superseded by M0-A.1**.
2. §8.13.6, the two-test sketch and its "fails today at the second transition"
   paragraph — **Retired (M0-A.1)**.
3. §8.4's `Adopt (token minted)` row — **Amended by §8.13.3 and §8.13.10**.
4. §8.6's "host's monotonic counter" bullet — **Amended by §8.13.10**.

The original §8.1–§8.12 findings, the defect list, the scenario traces and §12's
verdict are untouched.

---

## 10. Validation

### 10.1 Structural checks (no tooling installed)

Run with the interpreter already present (`python3`), on the audit file:

```
lines: 2133
fence markers: 38, even: True
headings: 82, depth jumps: []
tables: 19, column mismatches: []
completion markers / placeholders: none
trailing whitespace lines: 0
```

The same check was re-run on both reports after this file was written; both
pass with the same criteria.

### 10.2 Content checks

* Every `Plan` variant in §8.13.4 is reachable from exactly one row of the
  mapping table in §8.13.3, and the `Spawn`+problem row is the only invariant
  violation (`debug_assert`, non-minting, never starts).
* Test 7 of the corrected test (`InvalidTransition`) is achievable only if
  `commit_plan` reads after taking the lock; test 8 (`history == 4`) is
  achievable only if B's transaction rolled back completely.
* The held-lock test's `is_busy` matches `DatabaseBusy | DatabaseLocked` only;
  a state error cannot be mistaken for lock contention.
* `Active → Unloading`, `Unloading → Unloaded` and `Active → Crashed` are all in
  `AppState::allowed_next` (`lifecycle.rs:94-107`), so every step the tests use is
  legal from the state they assume.
* State strings written by the raw-SQL writer A are lowercase, matching
  `AppState::as_str`/`parse` (`lifecycle.rs:46-88`); the test does not fabricate a
  state the registry cannot parse.

### 10.3 Scope

Files newer than the M0-A report (`2026-12-10T15:59:30`), repo-wide, excluding
`target/` and `.git/`:

```
./research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md
```

(the new report is written after this check and is the second such file). No
source, test, migration, dependency, UI, configuration or other report was
touched. No formatter ran; the edit tool wrote the file directly.

### 10.4 Git state

```
$ git rev-parse HEAD
44482a0db8d44de06b00e6c7c1132705542d121b
$ git rev-parse --abbrev-ref HEAD
feat/phase-1-foundation
$ git diff --cached --stat
(empty)
$ git stash list
(empty)
```

The full working-tree status, unchanged from the baseline in §2 — 23 modified
tracked files and 17 untracked entries, identical to before this task. The two
reports live inside the untracked `nexus/research/phase-2b.4/` entry:

```text
 M docs/STATUS.md
 M nexus/Cargo.lock
 M nexus/Cargo.toml
 M nexus/README.md
 M nexus/docs/ARCHITECTURE.md
 M nexus/docs/DATABASE.md
 M nexus/docs/LIFECYCLE.md
 M nexus/src/application.rs
 M nexus/src/core/app_registry.rs
 M nexus/src/core/lifecycle.rs
 M nexus/src/database/migrations.rs
 M nexus/src/error.rs
 M nexus/src/lib.rs
 M nexus/src/models/app.rs
 M nexus/src/models/profile.rs
 M nexus/src/ui/app_window.rs
 M nexus/src/ui/components/app_list.rs
 M nexus/src/ui/dashboard.rs
 M nexus/src/ui/dialogs.rs
 M nexus/src/ui/mod.rs
 M nexus/tests/database_tests.rs
 M nexus/tests/lifecycle_tests.rs
 M nexus/tests/registry_tests.rs
?? nexus/data/migrations/002_profile_integrity.sql
?? nexus/data/migrations/003_profile_uniqueness.sql
?? nexus/research/phase-2a/
?? nexus/research/phase-2b.1.1/
?? nexus/research/phase-2b.1/
?? nexus/research/phase-2b.2/
?? nexus/research/phase-2b.3/
?? nexus/research/phase-2b.4/
?? nexus/src/chromium/
?? nexus/src/profiles.rs
?? nexus/src/ui/launch.rs
?? nexus/src/webkit.rs
?? nexus/tests/chromium_graphical.rs
?? nexus/tests/chromium_tests.rs
?? nexus/tests/profile_tests.rs
?? nexus/tests/webkit_graphical.rs
?? nexus/tests/webkit_tests.rs
```

---

## 11. Scope compliance

| Action | Path | Authorized |
|---|---|---|
| modified | `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md` | yes |
| created | `nexus/research/phase-2b.4/M0_A_1_CONTRACT_REVIEW.md` | yes |

Not done, as instructed: no staging, commit, amend, reset, rebase, stash, clean,
checkout or push; no package installation; no source, test, migration,
dependency, UI or Git-configuration change; no edit to `M0_A_CHECKPOINT_AUDIT.md`
or any earlier phase report.

The audit grew from 1,632 to 2,133 lines (+501). Additions are the operative
types, the allocation rules and mapping table, the corrected tests, the failure
analysis, the capability check, §8.13.10 and the consistency annotations. Five
small consistency edits were required (§8.4, §8.5, §8.13.2, §8.13.5, §8.13.9.3)
and are visible in §8 above.

---

## 12. Verdict

**READY FOR M0-B.**

Rationale: both contradictions are closed inside the single operative contract;
the corrected test is deterministic by construction and fails on the deferred
ordering for the intended reason; token ownership now has one allocator and one
moment of allocation; and no implementation change is required to adopt either
correction.

Acceptance conditions carried into M0-B/M2 (not open questions):

1. **M2** implements `commit_plan` as `BEGIN IMMEDIATE` *before* the state read
   and adopts both tests from §8.13.6 verbatim; the file-backed test helpers are
   part of M2.
2. **M2** pins the `Connection::busy_handler` closure bounds against the locked
   rusqlite 0.43.0; if a capturing closure is rejected, use the documented
   `static` relay fallback without changing the assertions.
3. **M3/M4** take `token.generation` as the only generation source and delete the
   two host-local `+1` allocators; the compare-and-drop stays.
4. Unchanged from M0-A and still open at the commit boundary: the
   `docs/MEMORY.md` / `.gitignore` decision and the `docs/STATUS.md:101-103`
   "Nothing is mid-change" line, which C4 falsifies.
