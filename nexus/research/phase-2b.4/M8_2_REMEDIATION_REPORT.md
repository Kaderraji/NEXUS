# NEXUS Phase 2B.4 / M8.2 — Startup Reconciliation, Adopted Runtime Recovery and Database Ownership

Date: 2026-12-12. Scope: the three Medium findings of
`M8_INTEGRATION_AUDIT.md` (M8-M1, M8-M2, M8-M3). No new dependency, schema,
migration or architecture. M8.1 fixes are preserved.

**Verdict: PASS**, with the evidence limitations in §9.

---

## 1. Baseline repository state

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged | none |
| Unstaged | 17 files: the M8.1 set plus `nexus/src/core/window_manager.rs` and `nexus/src/ui/dialogs.rs` |
| Untracked | 21: M0–M8.1 reports, `nexus/src/chromium/owner.rs`, `nexus/src/core/coordinator.rs` |
| Status entries | 38 |
| Stash | none |
| Toolchain | rustc/cargo 1.93.1; rustfmt 1.8.0 and clippy 0.1.93 in `~/.cargo/bin` |

This matches the final state recorded by M8.1. No user work was ambiguous or at
risk. The working tree was treated as authoritative.

---

## 2. M8.2-A — transient `MultipleCandidates` during startup reconciliation

### 2.1 Root cause

`ChromiumHost::reconcile` performed one synchronous `owner::inspect` per
eligible row and returned. When Chrome briefly exposed two verified main
processes, the inspection was `Uncertain { MultipleCandidates { count: 2 } }`.
The coordinator correctly refused to adopt, but nothing probed again. The row
stayed `Active` and unmonitored for that start.

`MultipleCandidates` is the right classification for that evidence. The defect
was the absence of a bounded, fresh-evidence retry, not candidate selection. No
code picks "the first" process.

### 2.2 Implementation (`src/chromium/mod.rs`)

- `reconcile` (`:916`) runs one pass and records ambiguous applications.
- `reconcile_app` (`:950`) is the previous pass, now returning
  `ReconcileOutcome::{ResolutionObserved, Uncertain, Skipped}`. Uncertainty is
  detected before the decision and still goes through `decide → commit_plan →
  accept`, so its problem is reported once (deduplicated) and nothing is written.
- Retry policy: `RECONCILE_RETRY_LIMIT = 12`, `RECONCILE_RETRY_DELAY = 500 ms`,
  `RECONCILE_RETRY_TICK = 250 ms` (`:243-245`).
- `schedule_reconcile_retry` (`:1059`), `arm_reconcile_timer` (`:1071`) and
  `run_reconcile_retries` (`:1094`) use one `glib::timeout_add_local` source and
  a `Weak<ChromiumHost>`. No async runtime, no new thread, no polling of `/proc`
  outside the main context.
- Each retry takes a **fresh** `owner::inspect`; a later complete observation can
  therefore establish one unique verified owner and adopt it.
- Noise control:
  - a retry is dropped if the application now has a tracked runtime or an
    in-flight probe (`run_reconcile_retries`), so an older observation cannot
    overwrite a newer result;
  - `reconcile_app` returns `Skipped` for an already tracked or probing
    application, so a repeated `reconcile()` cannot allocate a second
    generation (found by the new stale-pass test, fixed);
  - `open()` removes a pending retry (a user request is fresher);
  - `bind()` and `spawn()` remove a pending retry;
  - `prune_deleted` drops retries for deleted rows;
  - `Drop for ChromiumHost` (`:2208`) removes the timer source and clears the
    map.
- No ambiguous observation authorizes spawn, adoption, token allocation or
  retirement: the coordinator path is unchanged.
- A genuine competing owner remains `MultipleCandidates`; after the bounded
  budget the retry stops with a warning and nothing is adopted.

### 2.3 Tests

Unit (`src/chromium/mod.rs`):

- `ambiguous_startup_evidence_is_retried_and_a_unique_owner_is_adopted`
  (`:2297`): `MultipleCandidates` produces no transition, no intent and a
  problem, twelve times in a row; a later `LiveWindowless` produces `Track` and
  `[Idle]`.
- `the_startup_retry_budget_is_bounded_and_only_claims_runtime_rows` (`:2344`):
  `next_reconcile_attempt` stops exactly at the limit and never restarts;
  only `Launching|Recovering|Active|Idle|Unloading` are eligible.
- `dropping_the_host_cancels_a_pending_reconcile_timer` (`:2417`): arming works
  and dropping the host is safe.

Graphical (`tests/chromium_graphical.rs`):

- `startup_reconciliation_adopts_a_unique_owner_once` (`:3099`): a real Chrome
  window is adopted by `AppContext::build`; a second `reconcile()` leaves one
  tracked runtime, the same token, one process and unchanged history. This test
  failed before the tracked/probing guard, with generation 2 replacing the
  adopted generation 1.

Not reproduced end to end: the real short-lived second main. It is a timing
window in Chrome, not a controllable fixture. The decision and retry policy are
tested deterministically; the unique-owner adoption and the stale-pass guard are
tested against a real browser. This is recorded in §9.

---

## 3. M8.2-B — adopted live-windowless runtime and the startup timeout

### 3.1 Root cause

`bind` chose `Phase::Launching` whenever the committed row after adoption was
`Launching` or `Recovering` and no window was attributed. `enforce_timeouts`
treated every `Launching` runtime as a spawn in progress and applied
`STARTUP_TIMEOUT` (15 s). Adoption from a `Crashed` row commits `Recovering`, so
a live browser with no window became `Error`, the token was retired and the
runtime was released. The browser kept running, unmonitored.

### 3.2 Implementation (`src/chromium/mod.rs`)

- `RuntimeOrigin { Spawned, Adopted }` (`:295`) is stored on every `Runtime`.
- `spawn()` sets `Spawned` (`:1786`); `bind()` sets `Adopted` (`:1735`).
- `phase_after_bind` (`:280`): a window means `Running`, otherwise `Idle`. An
  adopted windowless runtime is no longer put in `Launching`.
- `startup_deadline_applies` (`:289`) requires `Spawned && Launching`.
  `enforce_timeouts` (`:1505`) uses it for the 15 s deadline; the 25 s pending
  request timeout and all spawn failure semantics are unchanged.
- Scans keep running for `Idle`; a later attributed window moves the row to
  `Active` through `Observation::WindowAttributed`. A genuinely dead process is
  classified from `main` + liveness + lock evidence and still ends in `Error` or
  `Crashed` for a `Recovering` row.

### 3.3 Tests

Unit (`src/chromium/mod.rs`):

- `an_adopted_windowless_runtime_is_idle_and_has_no_startup_deadline` (`:2375`):
  phase mapping; the deadline applies only to `Spawned + Launching`; an `Idle`
  runtime with a newly attributed window records `Active`.

Graphical (`tests/chromium_graphical.rs`):

- `an_adopted_windowless_runtime_is_not_failed_by_the_startup_timeout` (`:3156`):
  seeds a `Crashed` row, starts a real headless Chrome main with the production
  profile marker (no X11 window), and calls `open()`. It asserts adoption
  (`Recovering`, token), pumps past 17 s with the runtime still `Recovering`,
  tracked, same token and process alive, then kills the process and asserts a
  terminal state and zero tracked runtimes.

Pre-fix evidence: with both the old `bind` phase rule and the old timeout
condition restored temporarily, this test failed with
`left: Error, right: Recovering` at the 17 s assertion. The fix was restored
immediately; the failure log is `/tmp/m82_windowless_prefix.log`.

---

## 4. M8.2-C — process-held database ownership

### 4.1 Design

New module `src/core/instance_lock.rs`:

- Advisory lock on `<canonical data dir>/nexus.owner.lock`, held through one open
  `File`.
- Primitive: `std::fs::File::try_lock` / `TryLockError` (stable since Rust 1.89;
  this crate requires 1.92). This is an operating-system lock tied to the open
  file description: released on normal close and on process death, including
  `SIGKILL`. **No dependency, no schema change, no PID file.**
- The file is never deleted and never reclaimed by PID or timestamp. A stale file
  is harmless.
- The data directory is canonicalised before the path is built, so a symlinked
  XDG path resolves to the same lock file.
- A per-process registry of `Weak<InstanceLock>` lets a second `AppContext` in
  the *same* process share the already-held claim. `try_lock` on a second
  descriptor in one process would otherwise be denied by that process's own
  lock. Ownership is process-held by design; this preserves the in-process
  restart fixtures without weakening the cross-process rule.
- Errors are distinct: `Contention` ("another NEXUS process owns this
  database") and `Io` (path + OS error), so permission and I/O failures are not
  reported as contention.

### 4.2 Acquisition order (`src/application.rs`)

```text
GApplication register → is_remote? (secondary exits) →
InstanceLock::acquire(paths.data_dir()) →
startup_test_gate (test hook) →
AppContext::build_with_ownership → settings → database open → migrations →
registry → ChromiumHost + reconcile → activation/shutdown wiring → app.run
```

- `acquire_ownership` (`:199`) maps contention to
  `NexusError::DatabaseOwned`; I/O and permission failures stay ordinary errors.
- `run` (`:246`) exits before any context is built on contention: it logs
  "this NEXUS instance will not manage runtimes" and returns
  `glib::ExitCode::SUCCESS`. No database, reconcile, worker, timer or lifecycle
  write happens.
- `AppContext::build` always acquires; the lock-taking constructor used by `run`
  is private. There is no runtime-owning context without ownership.
- The lock is stored in `AppContext.ownership` and lives until the context drops
  (or process exit). A normal shutdown closes windows and exits; the descriptor
  closes with the process.

Cross-session activation forwarding does not exist and was not invented. A
contended instance reports the condition and exits.

### 4.3 Tests (genuine processes, separate buses)

Helpers (`tests/chromium_graphical.rs`): `m82_bus` (`:2708`) starts a private
`dbus-daemon` per instance and sets `DBUS_SESSION_BUS_ADDRESS` for that child
only. Each test uses the real NEXUS binary and the real Chrome.

1. `a_separate_dbus_session_cannot_own_the_same_database` (`:2752`)
   - A is primary on bus 1, acquires ownership, pauses at the startup barrier.
   - B is primary on bus 2, reports contention, exits successfully; it opens no
     database, writes no history, starts no probe, adopts nothing, and the
     browser PID/count are unchanged.
   - A resumes, adopts the runtime once.
   - A exits; C on bus 2 acquires ownership (log count 2) and reaches the
     injected failure after ownership.
2. `a_database_owner_crash_releases_the_lock_and_a_race_has_one_winner` (`:2868`)
   - A is `SIGKILL`ed while holding the lock; B acquires it without deleting the
     stale file.
   - Two processes on separate buses race with the same barrier: exactly one
     acquires (count 3) and exactly one reports contention (count 1); the loser
     stays alive at the barrier and holds the claim.
3. `a_symlinked_data_path_cannot_bypass_database_ownership` (`:2974`)
   - A uses the real data path; B uses a symlink as `XDG_DATA_HOME`. B reports
     contention, acquires nothing, opens no database.

Unit (`src/core/instance_lock.rs`):

- `a_second_acquisition_in_one_process_shares_the_held_lock` (`:163`).
- `the_lock_path_is_canonical_for_a_symlinked_data_directory` (`:182`).

---

## 5. Coordinator, token and lifecycle invariants

Preserved and re-exercised:

- `decide` remains the only decision path; ambiguity never becomes adoption.
- All writes still use `commit_plan`; the new code adds no writer.
- Receipts are unchanged, private and single-use; tokens are allocated only
  after commit.
- Generation-bound retirement, LastKnownRuntime and stale-token rejection are
  untouched.
- `reconcile` can never spawn (`debug_assert_ne!(Intent::Spawn)` remains).
- Adoption still requires `adoption_allowed()` and starts no process.
- No browser is terminated.
- M8.1 borrow discipline remains: `close_all` drains first; delete refreshes
  after its guard; window shutdown notifies after the commit/accept guards.
  The new retry callback releases every registry/coordinator guard before
  `apply_plan` refreshes the dashboard (same pattern as the old reconcile).

One pre-existing latent shape remains (not a reproduced defect): `observe` and
`reconcile_app` call `apply_plan` while the coordinator `RefMut` from the
`accept` match scrutinee is alive. The callback path re-enters the registry, not
the coordinator. Out of scope for M8.2 and unchanged.

---

## 6. Validation

From `nexus/` unless shown; `CARGO_HOME=/home/derka/freebuff4/.cargo`,
`CARGO_NET_OFFLINE=true`, `TMPDIR=$PWD/target/test-tmp`, and for graphical runs
`DISPLAY=:0` (`WEBKIT_DISABLE_DMABUF_RENDERER=1` for WebKit).

| Command | Result |
|---|---|
| `cargo test --locked --lib` (final) | **153 passed**, 0 failed |
| `cargo test --locked` (debug) | **214 passed** (153 lib + 61 integration), 0 failed |
| `cargo test --release --locked` | **213 passed** (152 lib + 61), 0 failed |
| WebKit graphical, full | **15 passed**, exit 0 |
| Chromium graphical, full run 1 | **27/27**, exit 0 |
| Chromium graphical, full run 2 | **27/27**, exit 0 |
| Chromium graphical, full run 3 | **27/27**, exit 0 |
| Focused C tests after the final source edit | 3/3 passed |
| `cargo check --locked --all-targets` | exit 0 |
| `cargo build --locked` | exit 0 |
| `make check` (project root, default `PATH`) | exit 0; fmt/clippy skipped; lint OK; app and harness tests pass |
| `cargo clippy --locked --all-targets --all-features -- -D warnings` | exit 101; only the pre-existing `assertions_on_constants` at `src/core/app_registry.rs:785:23` |
| `cargo fmt --check` | exit 1; **105** hunks (was 107). No new hunk in any M8.2 file; two pre-existing `chromium/mod.rs` hunks disappeared with the rewritten block |

Clippy initially flagged `create(true)` without a truncate decision in the new
lock file. Fixed with `.truncate(false)` (the lock file must not be truncated);
the lock/C tests were then re-run on the final binary. No tool was installed.

---

## 7. Failed, flaky and investigated runs

- **C race test, first attempt**: failed because the test polled only one racer
  for exit and missed the other's loss. A test-logic bug, fixed by polling both;
  no product change.
- **C race, second attempt**: expectation for the contention count was wrong
  (expected 2; the sequence has one contention). Fixed.
- **B test, first form**: used an `Active` row, which the old code also mapped
  to `Idle`; it did not exercise M8-M2. Reworked to the real path (`Crashed` row
  plus `open()`), then proven to fail with the pre-fix rules (`Error` at 17 s).
- **Chromium full runs**: all three passed 27/27. The M8 run-2 transient
  (`MultipleCandidates`) was not reproduced in these runs. No failure is hidden.

---

## 8. Additional findings from the work

- A second `reconcile()` on an already tracked runtime used to allocate a new
  generation. Now skipped. This is a small robustness improvement required by
  the stale-pass requirement; the test is the evidence.
- The WebKit restart fixture held a parent `AppContext` while spawning the
  restart child. With process ownership that child would be refused, so the
  fixture now drops the parent context before spawning (`run_child` takes the
  directory). This is test-only and does not weaken the two-process test.
- `InstanceLock` is `Arc`-held only so the static per-process registry can store
  a `Weak`; the context itself is still single-threaded. No GTK object crosses a
  thread.

---

## 9. Deviations, limitations and unverified cases

1. **A's real transient is not deterministically reproduced.** Chrome's
   short-lived second main is timing-dependent. The retry policy, the ambiguity
   decisions and the stale-pass guard are tested; a controlled injection of two
   verified mains followed by one would need a new production test seam and was
   not added. Fresh-evidence retry is inferred from the code path and the
   unique-owner adoption test.
2. **Retries run on the main thread.** They re-use the existing synchronous
   `owner::inspect` rather than adding a worker protocol. A retry can therefore
   take the same short X11/`/proc` time as the original startup pass; it cannot
   block indefinitely (no waits) and is bounded to 12 attempts.
3. **In-process sharing.** Two `AppContext`s in one process share the claim.
   That is deliberate for the restart fixtures and consistent with
   process-held ownership, but the lock does not stop two in-process writers.
   Production has one context.
4. **Advisory cooperation.** The lock prevents a second NEXUS, not an unrelated
   program that ignores the file. That is the intended boundary.
5. **B's "window appears after the threshold" is unit-tested** through the
   observation table (`Idle + WindowAttributed → Active`); the graphical fixture
   is headless and cannot produce a later window on the same runtime.
6. **Persistence-failure during an adopted windowless runtime** is not re-driven
   through the UI (no injection point); the commit-failure path is unchanged and
   covered by the registry/coordinator tests.
7. **Cross-session tests need `dbus-daemon`** (1.16.2 here) and a display. They
   use real processes and separate buses; they are not two objects in one
   process.
8. Lock acquisition happens after `Paths::ensure` and after the GApplication
   primary check, so a permission error is a normal startup error, not
   contention.

---

## 10. Final Git state

- Branch and HEAD unchanged: `feat/phase-1-foundation`,
  `263a7e8cd44f26f1ae7a1367f7ea69d518321545`.
- No stage, commit, push, stash, rebase or reset.
- Changed by M8.2: `nexus/src/application.rs`, `nexus/src/chromium/mod.rs`,
  `nexus/src/error.rs`, `nexus/src/core/mod.rs` (all already modified at
  baseline), `nexus/src/core/instance_lock.rs` (new), and the two graphical
  test files (already modified at baseline).
- New report: `nexus/research/phase-2b.4/M8_2_REMEDIATION_REPORT.md`.
- Final measured status: **40 entries** — the 38 baseline entries, the new
  `instance_lock.rs`, and this report. No other file changed; M0–M8.1 reports
  were not modified.

---

## 11. Verdict

**PASS.**

- Transient ambiguity no longer ends reconciliation: a bounded fresh-evidence
  retry can adopt a later unique verified owner, never from an ambiguous
  observation, never twice.
- A positively adopted live-windowless runtime is `Idle`, stays monitored past
  the old 15 s threshold, and a real death is still classified.
- A second NEXUS on another D-Bus session cannot reach the database or any
  runtime path: the process-held OS lock fails closed, is released on exit and
  on `SIGKILL`, and a symlinked path cannot bypass it.
- Coordinator, token, generation, LastKnownRuntime and M8.1 borrow invariants
  are intact.
- Debug 214, release 213, WebKit 15, Chromium 27/27 three times, check, build
  and `make check` pass. Clippy has only the pre-existing failure; formatting
  has no new hunk.
- No dependency, schema, migration, async runtime or browser termination was
  added.

---

## 12. Recommendation for the next phase

Do not start M9 capability work before a short M8.3 review of the two evidence
gaps above. The most useful M8.3 item is a deterministic, production-shaped
integration test for transient `MultipleCandidates` → one unique owner (for
example a controlled inspection seam used only by tests), plus a check that a
retry cannot delay UI input noticeably. If the project accepts the current
evidence, M9 may proceed with these gaps documented; no redesign or new lock
primitive is needed.
