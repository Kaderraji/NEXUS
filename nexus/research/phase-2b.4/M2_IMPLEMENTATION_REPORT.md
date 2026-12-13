# NEXUS Phase 2B.4 / M2 — Atomic Lifecycle Persistence Boundary

**Status:** implementation complete. No runtime, UI, WebKit or Chromium adapter
integration. Nothing committed, amended, rebased, reset, stashed or pushed. M3
was not started.

**Verdict:** `PASS`. All hard gates are satisfied and every required check that
this host can run passed; `rustfmt` and `clippy` are not installed and are
reported as NOT RUN, never as PASS.

---

## 1. Baseline

Recorded before any edit, from `nexus/`:

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (M0-B C5) |
| Staged | none |
| Unstaged | `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md` (M1.2), `nexus/src/core/mod.rs` (M1: `+1` line `pub mod coordinator;`) |
| Untracked | `nexus/src/core/coordinator.rs` (M1, 1712 lines), `M0_B_EXECUTION_REPORT.md`, `M1_IMPLEMENTATION_REPORT.md`, `M1_1_CONTRACT_CLOSEOUT.md`, `M1_2_CONTRACT_AMENDMENT.md` |

The M1 work was preserved as found: `coordinator.rs` was not rewritten, and no
other phase report was touched.

**Path note.** The task names `src/db/registry.rs`; this tree has no such module.
The persistence API is `nexus/src/core/app_registry.rs` (the only writer) over
`nexus/src/database/repositories.rs`, with connections from
`nexus/src/database/connection.rs`. Those are the files M2 changed.

### 1.1 Contract/source mismatch found before implementation

Three, all closing gaps the M1.2 amendment predicted:

1. `AppRepository::require_rowcount` **did not exist**, and `touch` discarded its
   affected-row count (`repositories.rs:105`). Added.
2. `Committed` lived in `coordinator.rs` with a `pub(crate) fn new` and derived
   `Clone`; receipt/decision agreement was a `debug_assert_eq!`. Both removed.
3. The M0-A.1 `accept` pseudocode and the M1 implementation disagreed on the
   signature. The amended audit §8.13.3/§8.13.11 is normative; the implementation
   now matches it.

No genuine contradiction in the amended contract was found, so no stop-and-report
was required.

---

## 2. Files changed

| File | Purpose |
|---|---|
| `nexus/src/core/app_registry.rs` | `Committed` receipt (writer-private constructor), `commit_plan`, `transition` reimplemented as its one-step wrapper, `require_app_in`, 17 acceptance/receipt tests moved here from the coordinator |
| `nexus/src/core/coordinator.rs` (untracked) | local `Committed` deleted; imports the writer's type; `accept` is now `-> Result<Plan>` with release-safe binding checks; pure decision tests retained |
| `nexus/src/core/mod.rs` | `pub mod coordinator;` (M1) plus `pub use app_registry::{AppRegistry, Committed};` so callers can name the receipt but not construct it |
| `nexus/src/database/repositories.rs` | `AppRepository::require_rowcount` |
| `nexus/src/error.rs` | `NexusError::CommittedDecisionMismatch { app_id, reason }` |
| `nexus/tests/registry_tests.rs` | 8 integration tests: ordering, invalid first/later step, missing app, empty plan, rollback sentinel, two-writer serialization, held lock |

`tests/common/mod.rs` was left byte-identical to the baseline: the file-backed
helpers live in `registry_tests.rs` alone, so the other test binaries do not
compile dead code.

No schema or migration change was needed: `lifecycle_events` already has the
`(app_id, previous_state, next_state, event_time, details)` columns and the
cascade, and `applications.updated_at` already exists.

---

## 3. API and module boundary

```rust
// src/core/app_registry.rs
pub struct Committed {                      // fields private
    app_id: Uuid,
    steps: Vec<(AppState, Option<String>)>, // exact committed plan, in order
}

impl Committed {
    fn new(app_id: Uuid, steps: Vec<(AppState, Option<String>)>) -> Self; // no `pub`
    pub fn app_id(&self) -> Uuid;
    pub fn steps(&self) -> &[(AppState, Option<String>)];
    pub fn into_states(self) -> Vec<AppState>;
}

impl AppRegistry {
    pub fn commit_plan(
        &mut self,
        app_id: Uuid,
        steps: &[(AppState, Option<&str>)],
    ) -> Result<Committed>;
}

// src/core/coordinator.rs
pub fn accept(&mut self, committed: Committed, decision: Decision) -> Result<Plan>;
```

Why the receipt lives in the writer's module and not in `coordinator.rs`:

* a constructor private to `core::app_registry` is visible to that module and
  its descendants only, so `coordinator` and `coordinator::tests` can name
  `Committed` but cannot build one;
* `Committed` does **not** derive `Clone`, and `accept` takes it by value, so one
  receipt authorises exactly one acceptance;
* `committed::steps()` carries states **and** `details`, which is what the writer
  persists, so binding is to the immutable plan rather than to a caller belief.

**Consequence, accepted deliberately:** the M1 acceptance tests lived in
`coordinator::tests` and called `Committed::new`. They moved to
`app_registry::tests`, where the writer's constructor is legitimately visible.
No visibility was widened and no `#[cfg(test)]` constructor was added.

The privacy guarantee is structural and is verified by inspection; see §11.

---

## 4. Transaction ordering and atomicity

```rust
if steps.is_empty() {                       // §8.13.11.5, see §5
    self.require_app(app_id)?;
    return Ok(Committed::new(app_id, Vec::new()));
}

let now = timestamp_now();
let transaction = self.connection
    .transaction_with_behavior(TransactionBehavior::Immediate)?;  // lock first

Self::require_app_in(&transaction, app_id)?;                      // NotFound → rollback
let mut previous = LifecycleRepository::new(&transaction)
    .latest_state(app_id)?.unwrap_or(AppState::Installed);        // read under the lock

for (next, details) in steps {
    previous.check_transition(*next)?;                            // Err → rollback
    LifecycleRepository::new(&transaction).insert(&event(...))?;
    previous = *next;
    committed.push((*next, details.map(str::to_string)));
}

AppRepository::new(&transaction).touch(app_id, &now)?;            // non-empty only
AppRepository::new(&transaction).require_rowcount(app_id, 1)?;    // deleted → rollback
transaction.commit()?;
```

* `TransactionBehavior::Immediate` takes the `RESERVED` file lock **before** the
  state read, so validation cannot run against a stale WAL snapshot.
* Every step is validated against the state the previous step produced.
* Any `?` drops the `Transaction`, whose default drop behaviour is rollback:
  no event, no `updated_at` change, no partial plan.
* `transition(id, next, details)` now calls
  `commit_plan(id, &[(next, details)])`, so every lifecycle write in the crate
  has one implementation. Its signature and return value are unchanged, and the
  existing UI/Chromium call sites were not modified (out of scope).

`require_rowcount` is a `SELECT COUNT(*)` after the touch. It exists because
`touch` ignores its affected-row count: an `UPDATE ... WHERE id = ?1` against a
deleted row succeeds with zero rows. Inside the `IMMEDIATE` transaction the row
cannot disappear, so this is an explicit assertion of the guarantee rather than
the only thing enforcing it.

---

## 5. Empty-plan behavior and evidence

`commit_plan(app_id, &[])`:

| Rule | Implementation | Test |
|---|---|---|
| 1. Verify the row exists | `self.require_app(app_id)?` | `a_plan_for_a_missing_application_reports_not_found`, `an_empty_plan_is_a_no_write_success` |
| 2. Successful receipt for the exact empty plan | `Committed::new(app_id, Vec::new())` | `an_empty_plan_is_a_no_write_success` |
| 3. Zero lifecycle events | early return before any insert | history length asserted unchanged |
| 4. `updated_at` untouched | no `touch` call | sentinel `1999-01-01T00:00:00Z` survives exactly |
| 5. No write transaction opened | read-only `require_app` | implied by 3 + 4; no `BEGIN` on this path |
| 6. Missing row ⇒ normative error | `NexusError::NotFound` | `a_plan_for_a_missing_application_reports_not_found` |
| 7. No token allocated | allocation is coordinator-side | `nothing_consumes_no_generation`; empty receipt accepted with Δgen 0 |

Sentinel evidence is deliberate: `timestamp_now()` is second-granular, so an
equality check against a same-second clock read could pass accidentally. A value
the clock cannot produce makes "did not touch" exact.

---

## 6. Receipt binding and release-safe mismatch

`accept` performs, in order:

1. build `planned: Vec<(AppState, Option<String>)>` from `decision.transitions`;
2. compare it with `committed.steps()` — states **and** `details`;
3. require `Intent::Spawn` to end in `Launching` or `Recovering`;
4. only then match on the intent and call `allocate`.

A failure returns `Err(NexusError::CommittedDecisionMismatch { app_id, reason })`
before any token or `current` mutation. It is an `if`, not `debug_assert!`.

| Case | Result | Test |
|---|---|---|
| Different states | `Err`, Δgen 0 | `a_receipt_for_a_different_plan_is_rejected_without_allocating` |
| Same states, different `details` | `Err`, Δgen 0 | `a_receipt_with_different_details_is_rejected` |
| `Spawn` with an empty receipt | `Err`, Δgen 0 | `a_spawn_without_a_launch_transition_is_rejected` |
| `Spawn` with a non-empty receipt not ending in the launch | `Err`, Δgen 0 | same test |
| Exact receipt | `Ok(Plan)` | `an_exact_receipt_is_accepted` |

**Release evidence:** `cargo test --release --locked --lib core::app_registry::tests`
→ **16 passed, 0 failed**. The release build exercises the same `if` path, which
is the point of not using a debug assertion.

The `Spawn` guard is slightly stronger than "at least one transition" in
§8.13.11.4: it requires the plan to *end* in the launch row. That is exactly what
the decision table produces (asserted exhaustively by
`every_request_combination_is_valid`) and it closes the same hole for a forged
`Spawn` whose plan ends somewhere else. It is a strict narrowing of an invalid
input, not new policy.

**Single use.** `Committed` is not `Clone`; `accept` consumes it. Replaying an
acceptance is therefore a compile error rather than a runtime check.

---

## 7. Token allocation ordering and evidence

| Path | Δ generation | Test |
|---|---|---|
| `commit_plan` returns `Err` | 0 (no receipt, `accept` not called) | `a_failed_plan_leaves_history_and_timestamp_untouched`, `a_plan_for_a_missing_application_reports_not_found` |
| Receipt/decision mismatch | 0 | see §6 |
| `Spawn` without a launch row | 0 | see §6 |
| `Nothing` | 0 | `nothing_consumes_no_generation` |
| Non-tracking `Refused` | 0 | `a_non_tracking_refusal_consumes_no_generation` |
| `Act { Spawn }` | exactly 1 | `a_spawn_allocates_exactly_one_generation` |
| `Act { Track }` | exactly 1 | `a_track_plan_allocates_exactly_one_generation` |
| `Refused { track: Some }` | exactly 1 | `a_tracking_refusal_allocates_one_generation_and_starts_nothing` |
| Replacement runtime | fresh, strictly greater | `replacement_tokens_are_strictly_newer_and_invalidate_the_previous_one` |
| Across applications | strictly increasing | `generation_values_strictly_increase_across_applications` |
| Reconciliation | never `Spawn` | `reconciliation_never_spawns_and_records_no_launch` |

The counter is one `u64` on the coordinator, process-local, never persisted and
never derived from a clock.

---

## 8. Concurrency

`a_competing_writer_validates_against_the_latest_committed_state` uses a
temporary **file** database (in-memory cannot back two connections), two
independent connections, a `Barrier`, two `mpsc` channels and a `busy_handler`
on writer B. No sleeps.

Ordering, forced rather than hoped for:

1. A opens its own connection and `BEGIN IMMEDIATE`, taking the write lock.
2. A reads the latest state **under the lock** (`active`) and validates B's plan
   (`active → unloading → unloaded`).
3. The barrier releases B only after A holds the lock. B's busy handler fires
   inside its `BEGIN IMMEDIATE`, signals `blocked`, and blocks until `release`.
   The signal proves B reached lock acquisition **before reading anything**.
4. A inserts its two events and the `updated_at` sentinel, commits, and releases B.
5. B retries, acquires the lock, reads `unloaded`, and rejects
   `unloaded → unloading` with `InvalidTransition`.
6. Assertions: `Err(InvalidTransition)`, history length exactly 4 (A wrote two,
   B none), state `unloaded`, sentinel intact.

`a_held_write_lock_returns_busy_and_writes_nothing` is the opposite question: B
uses a 50 ms busy timeout while A holds the lock. It asserts a SQLite busy error
(not a state verdict), unchanged history, unchanged state, unchanged sentinel,
then rolls the holder back and proves the same plan succeeds — nothing was
consumed by the failed attempt.

Both tests were run 10 consecutive times with `--test-threads=1`: 15/15 passed
on every run.

---

## 9. Rollback evidence

`a_failed_plan_leaves_history_and_timestamp_untouched` commits
`[Launching, Idle]` from `Installed`. `Installed → Launching` is valid and is
written inside the transaction; `Launching → Idle` is not, so `?` drops the
transaction. Assertions after the call:

* `Err(InvalidTransition)`;
* `history().is_empty()` — the valid first step was rolled back;
* `state() == Installed`;
* `updated_at` is still the sentinel.

`an_invalid_later_step_rolls_back_earlier_steps` asserts the same from an
in-memory registry with exact before/after timestamp equality.

---

## 10. Validation results

All commands were run with `CARGO_HOME=/home/derka/freebuff4/.cargo
CARGO_NET_OFFLINE=true`; the default cargo home cannot resolve `chrono` offline.

| Command | Result | Detail |
|---|---|---|
| `cargo test --locked` | **PASS** | lib 88, chromium_tests 8, database_tests 17, lifecycle_tests 8, profile_tests 5, registry_tests 15, webkit_tests 8; 0 failed |
| `cargo test --locked --lib core::app_registry` | **PASS** | 17 passed |
| `cargo test --locked --lib core::coordinator` | **PASS** | 7 passed |
| `cargo test --locked --test registry_tests` | **PASS** | 15 passed; repeated 10×, stable |
| `cargo test --release --locked --lib core::app_registry::tests` | **PASS** | 16 passed, 0 failed (release-safe mismatch path) |
| `cargo check --locked --all-targets` | **PASS** | 0 errors, 0 warnings |
| `cargo build --locked` | **PASS** | finished cleanly |
| `make check` (repo root) | **PASS** | exit 0; harness build/test + app build/test + lint |
| `cargo fmt --check` | **NOT RUN** | `cargo-fmt` not installed; `make check` prints `fmt: SKIPPED` |
| `cargo clippy --locked --all-targets -- -D warnings` | **NOT RUN** | `cargo-clippy` not installed; `make check` prints `clippy: SKIPPED` |
| Graphical suites | **SKIPPED** | 10 Chromium + 8 WebKit graphical tests are skipped by design; M2 changes no runtime, display, GTK or adapter path, so they cannot exercise this change |

Totals: **149 headless tests passed, 0 failed, 0 ignored** (88 lib + 61
integration). The 18 graphical tests were not run and are not claimed.

No test was added to weaken a check; the one new `cfg` is explained in §11.

---

## 11. Deviations, limitations and unresolved questions

### 11.1 Deviations

1. **`Spawn` guard is stronger than "non-empty".** It requires the committed plan
   to end in `Launching`/`Recovering`. This matches the exhaustive table
   invariant and the task's wording ("contains no required launch transition").
   It rejects only decisions the planner can never produce.
2. **One acceptance test is gated on `debug_assertions`.** `Spawn` + a problem is
   a planner invariant enforced by `debug_assert!` and failing safe in release
   (no spawn, no token). The M1 test asserted the debug panic, so an ungated
   `cargo test --release` fails by design.    `#[cfg(debug_assertions)]` encodes the invariant's actual scope; it does not
   hide a behavioural failure. M2.1 added an ungated companion,
   `a_spawn_with_a_problem_never_spawns_or_allocates_in_any_build`, which proves
   the safety property in both builds; see `M2_1_RELEASE_SAFETY_REPORT.md`.
3. **Acceptance tests moved modules.** Required by the receipt's private
   constructor; the pure decision tests stay in `coordinator.rs`.
4. **`Committed` is re-exported by name** from `core`. This does not widen
   construction: `fn new` is private to `app_registry`, and the fields are
   private.
5. **Empty-plan existence check is read-only**, not serialized under
   `BEGIN IMMEDIATE`. This is the trade-off recorded in §8.13.11.5: the receipt
   authorises no write, and a later observation of a deleted row fails closed on
   the `lifecycle_events.app_id` foreign key. Taking the write lock to prove a
   negative would serialize every adoption for no state change.

### 11.2 Limitations

* **Privacy is structural, not runtime-tested.** `Committed::new` has no `pub`,
  the fields are private and `Clone` is absent; that is verified by reading the
  code. A compile-fail test would require a new dev-dependency (`trybuild`),
  which the scope forbids. No test claims to prove it.
* **No instrumentation proves `transition` routes through `commit_plan`.** It is
  a direct two-line delegation; there is no second INSERT into
  `lifecycle_events` in the crate (the only other writer is the migration SQL).
* **Release validation covered the receipt tests only.** Full-suite and
  integration release runs were not needed for the release-safe requirement and
  were not run.
* **Clippy/rustfmt unknown.** Not installed, so style/lint conformance is not
  claimed beyond `cargo check` producing no warnings.

### 11.3 Unresolved (out of M2 scope, unchanged)

* Token retirement on terminal plans (M1.2 Q2) is still M3's decision;
  `accept` does not drop `current[app_id]` when a plan ends `Unloaded`/`Error`.
* `Presence` still cannot represent a candidate whose ownership is unproven
  (M1.2 Q1); M3 owns the adapter rule.
* WebKit-only observations are not engine-filtered in `decide_observed` (M1.2
  Q4); M3/M4 own the adapter side.

---

## 12. Final Git state

```
$ git status --porcelain
 M nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md
 M nexus/src/core/app_registry.rs
 M nexus/src/core/mod.rs
 M nexus/src/database/repositories.rs
 M nexus/src/error.rs
 M nexus/tests/registry_tests.rs
?? nexus/research/phase-2b.4/M0_B_EXECUTION_REPORT.md
?? nexus/research/phase-2b.4/M1_1_CONTRACT_CLOSEOUT.md
?? nexus/research/phase-2b.4/M1_2_CONTRACT_AMENDMENT.md
?? nexus/research/phase-2b.4/M1_IMPLEMENTATION_REPORT.md
?? nexus/research/phase-2b.4/M2_IMPLEMENTATION_REPORT.md
?? nexus/src/core/coordinator.rs
```

Staged: empty. HEAD unchanged at `263a7e8cd44f26f1ae7a1367f7ea69d518321545`.
The audit modification is the M1.2 amendment, not an M2 edit; this task did not
change the contract to fit the implementation.

`git diff --numstat` (tracked files): `app_registry.rs +621/-24`,
`registry_tests.rs +387/-0`, `repositories.rs +18/-0`, `error.rs +7/-0`,
`core/mod.rs +2/-1`, and the M1.2 audit `+242/-20`. `coordinator.rs` remains
untracked at 1303 lines.

---

## 13. Scope confirmation

* No runtime spawning, process management, WebKit/Chromium adapter integration,
  GTK/UI/dashboard change or startup reconciliation was made.
* No new lifecycle state or transition policy; `lifecycle.rs` is untouched.
* No schema migration, dependency, manifest or lockfile change; no package or
  tool installation.
* No unrelated refactor or cleanup.
* No commit, amend, rebase, reset, stash or push.
* M3 was not started.

**Final verdict: `PASS`.**
