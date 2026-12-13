# M7 Final Verification: Scan Shutdown and Delayed-Result Interleavings

Status: complete. This report closes the two verification gaps recorded in §9 of
`M7_1_CLOSEOUT_REPORT.md`. It does not modify `M7_REMEDIATION_REPORT.md` or
`M7_1_CLOSEOUT_REPORT.md`.

## 1. Verdict

**PASS, with the coverage limits in §9 and the finding in §6.4.**

Both interleavings were exercised with deterministic synchronization, not
sleeps:

1. A scan held in flight by a real worker thread while its host is shut down,
   and while its worker is terminated.
2. A delayed scan from a failed worker delivered after a replacement scan
   completed.

No reachable defect was found. The scan identity guard, the in-flight release on
worker loss, and the runtime-generation guard on scan observations all behaved
as designed. One bookkeeping observation (§6.4) is recorded instead of treated
as a defect: a superseded scan report still advances the deduplication episode
counter, and that report cannot reach a live channel in production.

No production behavior was changed. The only source addition is test-only code
guarded by `#[cfg(test)]`, which is not compiled into `cargo build` or into the
integration-test library.

## 2. Baseline

- Branch `feat/phase-1-foundation`, HEAD
  `263a7e8cd44f26f1ae7a1367f7ea69d518321545`, `git stash list` empty.
- Baseline `git status --short`: 33 entries (15 modified tracked files, 18
  untracked files, including the M7.1 closeout report).
- No commit, push, stash, rebase or reset was performed.

## 3. Synchronization design

The scan runs on the single `nexus-chromium` worker thread
(`src/chromium/mod.rs`, `run_worker`). To hold one scan at a known point, a
test-only pause point was added at the start of `scan()`:

- `ScanTestGate` (`src/chromium/mod.rs:506`) is a `Mutex<(entered, released)>`
  plus a `Condvar`. `enter()` marks arrival, notifies, then waits for release
  with a 30 s bound. `wait_until_entered()` and `release()` are the test side.
- A process-wide slot (`SCAN_TEST_GATE`, `arm_scan_gate` at line 566,
  `take_scan_gate` at line 572) holds one armed gate **for one exact scan
  identity**. `scan()` consumes it only when `request.scan_id` matches
  (`src/chromium/mod.rs:583-586`). Tests running in parallel therefore cannot
  pause each other; the two tests below use scan identities 101 and 201, and a
  first draft that shared identity 1 produced exactly that cross-test pause,
  which is why the gate is keyed.
- The gate is `#[cfg(test)]` only. It is absent from `cargo build` and from the
  library built for `tests/*.rs`, so it adds no production code path and cannot
  change graphical or integration behavior.

No test uses a sleep to order the interleaving. Bounded waits (condvar timeout,
`recv_timeout`, `is_finished` polling with a 10 s deadline) exist only to turn a
deadlock into a failed assertion instead of a hanging suite.

## 4. Shutdown during an in-flight scan

### 4.1 Graceful shutdown (host dropped)

Test: `a_shutdown_during_an_in_flight_scan_releases_it_and_a_new_host_can_scan`
(`src/chromium/mod.rs:2520`).

Setup: a real `ChromiumProfile` on disk is created through `ProfileStore` and one
`Runtime` (generation 1, phase `Running`) is inserted into the host. The worker
is started by `ensure_worker()`. The gate is armed for scan 101, and the worker
handle is taken so the test can observe the thread end.

Sequence and assertions:

1. `request_scan()` dispatches scan 101; `scan_in_flight == Some(101)`.
2. `gate.wait_until_entered()` proves the worker is inside `scan()`. This is the
   barrier; nothing is timed.
3. A second `request_scan()` while the scan is held does not overlap:
   `scan_in_flight` stays `Some(101)` and `next_scan_id` stays 101.
4. The host is dropped while the scan is in flight. The `Weak` handle proves the
   host is gone (`upgrade()` is `None`), so a completed result has no owner.
5. The gate is released. The worker's `send` fails because the response
   receiver went with the host, and the thread ends. `join_with_timeout` proves
   the worker finished within 10 s and did not panic.
6. A newly created host has no inherited marker (`scan_in_flight == None`),
   starts a worker, dispatches scan 1, drains the real report, and returns to
   `scan_in_flight == None`.

Result: **pass**. Shutdown while a scan is in flight cannot mutate a destroyed
host; the worker ends normally; the next host scans successfully.

### 4.2 Worker termination (result channel lost)

Test:
`a_worker_termination_during_an_in_flight_scan_clears_it_and_recovery_succeeds`
(`src/chromium/mod.rs:2577`).

Sequence and assertions:

1. Real profile and runtime (generation 1), gate armed for scan 201, worker
   started, scan 201 dispatched and held at the barrier.
2. The response receiver is removed and dropped: the worker's result can never
   reach the host. The gate is released and the worker ends
   (`wait_until_worker_finishes`, 10 s bound, no sleep used for ordering).
3. `reap_finished_worker()` runs the production recovery path. It joins the
   finished thread and calls `detach_worker`, which releases `scan_in_flight`.
   Assertions: `scan_in_flight == None` (the marker is not left bound to a dead
   worker), `requests == None`, `responses == None`, and the tracked runtime is
   still present (worker loss does not silently drop runtime state).
4. Recovery is bounded: `ensure_worker()` starts exactly one replacement, and
   `request_scan()` produces scan 202 — `scan_in_flight == Some(202)` and
   `next_scan_id == 202`, so termination did not permit an extra or overlapping
   dispatch. The replacement scan completes through the real worker
   (`drain_until_scan_completes`) and releases the marker.

Result: **pass**.

## 5. Delayed result after a replacement scan

Test: `a_delayed_scan_from_a_failed_worker_cannot_disturb_the_current_scan`
(`src/chromium/mod.rs:2629`).

The runtime is generation 5 with windows `[1]`, phase `Running`. Scan A is
dispatched as identity 1 and put in flight directly, because the worker is not
the subject of this test; its failure is the production detach path.

1. **A's worker fails** before A's result is delivered: `detach_worker` runs, and
   the test asserts `scan_in_flight == None`.
2. **Replacement scan B** gets identity 2 on a fresh response channel with a
   request channel the test controls. `scan_in_flight == Some(2)`.
3. **A's delayed report** (identity 1, runtime generation 4, windows `[7]`) is
   delivered on the current channel. Assertions: `scan_in_flight` is still
   `Some(2)` — A did not clear B's dispatch; the runtime token is still
   generation 5, windows are still `[1]`, phase is still `Running`. The stale
   generation is rejected before any window or main-process evidence is applied
   (`apply_scan_observation` generation check).
4. **B completes** (identity 2, generation 5, windows `[9]`): B clears its own
   dispatch (`None`) and records windows `[9]`.
5. The state after B is captured: `(generation 5, [9], Running)`.
6. **A is delivered again** after B's completion. Assertions: `scan_in_flight`
   stays `None` (no false in-flight marker), `next_scan_id` stays 2, exactly one
   runtime is tracked, and `(generation, windows, phase)` is byte-for-byte the
   captured state. A cannot overwrite B's result or mutate lifecycle/runtime
   state.
7. **A subsequent scan still works**: identity 3 with generation 5 and windows
   `[9]` is delivered, clears its own dispatch, and leaves windows `[9]`.

Result: **pass** for every assertion in requirement 2 except "report a false
recovery", which is discussed in §6.4.

## 6. Findings

### 6.1 The scan identity guard is bound to the exact dispatch

`drain_responses` clears `scan_in_flight` only when the report's identity equals
the current one (`src/chromium/mod.rs`, `Response::Scanned` arm). Step 3 of §5
proves an older identity cannot clear a newer dispatch.

### 6.2 Worker loss always releases the in-flight marker

`detach_worker` takes `scan_in_flight` before dropping the channels, and
`drain_responses` clears it on a disconnected receiver. Both are exercised: §4.2
through the reaping path, and the pre-existing
`a_disconnected_worker_releases_the_in_flight_scan`.

### 6.3 A replacement generation filters stale scan evidence

`apply_scan_observation` compares `runtime.token.generation` with the
observation's generation and drops a mismatch before touching windows, main
process, or the coordinator. §5 step 3 confirms this with a real older
generation.

### 6.4 The episode counter is not scan-identity gated

`confirm_monitor_success` runs for every delivered report, before the scan
identity comparison and independently of the generation filter. §5 asserts the
counter values: 1 after A's first delivery, 2 after B, 3 after A's replay. The
counter is used only by `report_monitor_failure` for duplicate-dialog
suppression; it cannot write a lifecycle row, and every lifecycle assertion in
§5 stayed unchanged.

This is recorded as a finding, not a defect, because a superseded report cannot
arrive on a live channel in production: each worker owns a private
request/response pair, `detach_worker` drops the receiver, and a worker that
sent a report for scan A cannot also be the worker that receives scan B. The
replay in §5 is possible only because the test installs the channel itself.

## 7. Regression preservation

All previously reported M7 evidence remains in place; no test was renamed,
weakened, removed or ignored.

- Two-process ownership and startup race:
  `a_secondary_cannot_manage_the_runtime_while_the_primary_startup_is_paused`
  (`tests/chromium_graphical.rs:2371`).
- Primary initialization and database failure/retry:
  `an_initialization_failure_after_ownership_releases_it_and_retry_is_safe`
  (2480), `a_database_failure_after_ownership_releases_it_and_retry_is_safe`
  (2543).
- Reconciliation failure recovery:
  `a_reconciliation_failure_after_ownership_keeps_ownership_and_writes_nothing`
  (2592).
- Repeated worker loss and bounded recovery:
  `repeated_worker_loss_and_replacement_is_bounded`,
  `a_later_scan_succeeds_after_worker_recovery`.
- Scan identity and worker loss: `a_scan_result_clears_only_its_own_dispatch`,
  `a_disconnected_worker_releases_the_in_flight_scan`,
  `a_result_delivered_before_disconnect_is_processed_then_released`,
  `a_dispatch_to_a_dead_worker_detaches_without_staying_in_flight`,
  `a_finished_worker_is_reaped_before_another_scan`,
  `a_second_scan_cannot_start_while_one_is_in_flight`.
- WebKit banner generation:
  `a_main_frame_failure_on_a_live_runtime_keeps_the_view_and_recovers`,
  `a_fresh_runtime_clears_the_previous_failure_banner`, plus the
  `callback_is_current` unit tests.
- Failure-episode deduplication:
  `the_same_problem_is_deduplicated_within_one_episode`,
  `a_confirmed_scan_advances_the_monitor_episode`,
  `repeated_failure_and_recovery_cycles_stay_bounded`,
  `different_problem_titles_do_not_collapse`.

## 8. Test and build results

Environment: `DISPLAY=:0`, `CARGO_NET_OFFLINE=true` (through `--locked`),
`TMPDIR=<project>/target/test-tmp` because the 2 GB `/tmp` tmpfs cannot hold
Chrome/WebKit profiles. `/` was 94 % full during these runs.

- Headless debug, `cargo test --locked`: **208 passed, 0 failed** (147 library
  tests + 61 integration tests). The graphical binaries report 0 tests without
  `--ignored`.
- Headless release, `cargo test --locked --release`: **207 passed, 0 failed**
  (146 library tests + 61 integration tests). One library test is
  debug-assertion only, as in M7.
- Chromium graphical, `cargo test --locked --test chromium_graphical --
  --ignored --test-threads=1`: **22 passed, 0 failed** on the final run.
  Flakiness was observed; see §9.1.
- WebKit graphical, same flags: **12 tests, exit 0, no panic**. This harness
  exits through its own runner and prints no libtest summary line, so the count
  is the 12 `test ...` lines and the zero exit status.
- `cargo check --locked --all-targets`: pass.
- `cargo build --locked`: pass.
- `cargo clippy --locked --all-targets`: one warning, the pre-existing
  `assertions_on_constants` at `src/core/app_registry.rs:785`. No new warning.
- `cargo fmt --check` **did not run**: rustfmt is not on `PATH`
  (`rustfmt: command not found`). Formatting is therefore unverified; the code
  follows the file's existing style by hand. This is the same limitation as
  M7.1.

Three new tests were added, all unit tests in `src/chromium/mod.rs`. The library
count moved from 144 to 147 in debug and from 143 to 146 in release.

## 9. Limitations

1. **The Chromium graphical suite is flaky in this environment.** Three full
   runs produced: 1 failure (`two_applications_keep_their_storage_separate_across_restarts`),
   then 2 failures (`a_restarted_nexus_adopts_the_running_window`,
   `a_windowless_browser_is_idle_and_a_later_kill_is_crashed`), then 0 failures.
   Every failing test passed when run alone. All three failures are
   window-disappearance detections (`Active` never became `Idle`/`Unloaded`
   within 20 s) in tests this change does not touch; the additions here are
   `#[cfg(test)]` unit code that is not linked into the integration binary. The
   root cause was not established; the degraded environment (94 % full `/`)
   is a plausible contributor, but this was not proven.
2. **The two new shutdown tests use a test-only pause point.** The pause is
   inside `scan()`, so a scan can be held at its start but not halfway through
   one target. The in-flight bookkeeping and the shutdown paths are the same at
   both points; the difference is not exercised.
3. **Graceful shutdown is modelled by dropping the host and joining the
   worker.** That is the production path when `AppContext` is dropped (the
   response receiver goes with it), but a real process exit also terminates the
   thread without unwinding. The latter cannot be observed from inside the
   process and is not tested.
4. **The delayed result is replayed onto a test-controlled channel.** In
   production a superseded report cannot reach a live channel (§6.4), so the
   replay covers the guard, not a reachable history.
5. **The episode counter is not gated by scan identity** (§6.4). A deferred
   report advances deduplication for its application. Not fixed, because it is
   unreachable and fixing it would exceed a verification task.
6. **No release-mode graphical run.** Graphical suites ran in debug; release was
   validated with the headless suites.
7. **`cargo fmt --check` is unavailable** (§8), so formatting is unverified.

## 10. Git state

- Baseline: HEAD `263a7e8cd44f26f1ae7a1367f7ea69d518321545`, 33 status entries
  (15 modified tracked files, 18 untracked files), empty stash.
- Final: same HEAD, **34** status entries. The only addition is this report
  (`?? nexus/research/phase-2b.4/M7_FINAL_VERIFICATION_REPORT.md`).
- Modified by this task: `nexus/src/chromium/mod.rs` only (test-only gate and
  three tests). That file was already part of the uncommitted M7 work.
- No commit, push, stash, rebase or reset. `git stash list` is empty.

## 11. Invariant check

- A scan bound to a dead or terminated worker cannot keep the host blocked from
  scanning again: §4.2 shows exactly one replacement scan.
- A shutdown cannot leave a marker that a new host inherits: §4.1.
- A retired dispatch cannot clear a newer dispatch: §5 step 3.
- A retired dispatch cannot overwrite the current generation's evidence or
  lifecycle state: §5 step 6.
- Stale worker and stale scan results cannot start, adopt or unload a runtime:
  unchanged; the generation guard and coordinator token check remain the only
  paths, and the new tests confirm the guard rejects an older generation.
- No schema, dependency, worker-architecture or ownership change was made.
