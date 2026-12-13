# M7.1 Closeout: Single-Instance Ownership Failure and Startup-Race Verification

Status: complete. This report is separate from, and does not modify,
`M7_REMEDIATION_REPORT.md`.

## 1. Verdict

**PASS, with the coverage limits listed in §9.** No ownership defect was found.
The primary acquires GApplication ownership before any runtime-owning work. A
secondary process cannot build `AppContext`, reconcile, adopt, launch, start a
worker or write lifecycle history. Failures after ownership release the bus name
on process exit, and a later startup can retry safely.

No architectural change was made. No commit, push, stash, rebase or reset was
performed.

## 2. Ownership acquisition and startup sequence

Source: `nexus/src/application.rs`.

1. `Paths::discover()` and `paths.ensure()` (line 179-180): filesystem only.
2. `Settings::load(&paths.settings_file())` (line 185): reads the settings file;
   it does not open the database.
3. `logging::init` (line 186): opens the log file.
4. `adw::init()` (line 192): initialises GTK. This touches no database and no
   runtime state, but GTK must exist before `adw::Application`.
5. `adw::Application::builder().application_id(APP_ID).build()` (line 197).
6. `app.register(...)` (line 197-200): **ownership boundary**. The first process
   becomes the bus-name owner; a later process becomes remote.
7. `app.is_remote()` (line 199): when true, the process logs
   "another NEXUS instance is primary; forwarding activation and exiting" and
   calls `app.run()` (line 206), which forwards activation and returns. It
   returns before `startup_test_gate` and `AppContext::build`, so no database,
   context, worker, adoption or lifecycle write can occur.
8. Primary only: log "primary NEXUS instance acquired" (line 208-212), then
   `startup_test_gate()` (line 213; inert unless a test variable is set).
9. `AppContext::build(paths)` (line 215): settings load, database open,
   migrations, `AppRegistry`, `ChromiumHost::new`, `attach`, `reconcile`.
10. `connect_activate` (line 221) and `connect_shutdown` (line 235), then
    `app.run()` (line 240).

No `AppContext`, registry, database connection, Chromium worker, adoption or
lifecycle write exists before step 6. Reconciliation is the first runtime probe,
and it happens in step 9, after ownership.

A failure in step 9 returns from `run()` with `Err`; `main` prints
`nexus: fatal: ...` and exits with failure. The `adw::Application` value is
dropped as the process exits, which unregisters the bus name. No explicit
recovery policy was added. Normal shutdown closes windows through
`connect_shutdown`, `app.run()` returns, the context is dropped, and the process
releases ownership on exit.

## 3. Test-only startup hooks

Two environment-gated hooks were added at the ownership boundary
(`src/application.rs:150-176`, called at line 213):

- `NEXUS_TEST_START_BARRIER=<dir>`: writes `<dir>/ready`, then waits for
  `<dir>/release` (30 s bound). It iterates the default GLib main context while
  waiting so a secondary's D-Bus registration still succeeds.
- `NEXUS_TEST_FAIL_BEFORE_CONTEXT=1`: returns a configuration error immediately
  after the primary acquired ownership and after the barrier.

They are inert in a normal launch, use no feature flag and add no dependency.
They do remain compiled into the binary. This is the only production-source
change made for the closeout; it exists solely to make the boundary testable and
deterministic. The existing architecture was not changed.

## 4. Primary initialization failure tests

All tests use genuine OS processes of the real `nexus` binary on a private
`TestDBus`. They do not mock `run()` or `AppContext`.

### 4.1 Failure before `AppContext`

`an_initialization_failure_after_ownership_releases_it_and_retry_is_safe`
(`tests/chromium_graphical.rs:2480`).

Sequence: seed one application; start A with barrier + injected pre-context
failure; wait for `ready`; start B; confirm B exits successfully with
"another NEXUS instance is primary" and no "database ready"; release A; confirm
A exits nonzero with no database initialization; compare history; start C with
no hooks; confirm C becomes primary and opens the database.

Results: A exited with failure, B never built a context, history was byte-for-byte
the same, and C acquired ownership. This proves the bus name is released after a
failed primary and a retry is safe.

### 4.2 Real database failure after ownership

`a_database_failure_after_ownership_releases_it_and_retry_is_safe`
(`tests/chromium_graphical.rs:2543`).

The data directory is prepared normally, then `nexus.db` is created as a
directory, so `Connection::open` fails after ownership. A pauses at the barrier,
B runs as a secondary, then A is released and fails. After removing the
obstructing directory, C becomes primary and opens the database.

Results: A exited nonzero, B wrote nothing and built no context, and C succeeded.
This is a real database access failure, not an injected error.

### 4.3 Reconciliation failure after ownership

`a_reconciliation_failure_after_ownership_keeps_ownership_and_writes_nothing`
(`tests/chromium_graphical.rs:2592`).

A seeded `Active` Chromium application has a running isolated browser. Its
`owner.json` is made invalid, so `ChromiumProfile::prepare` fails. A starts and
reconciles: the failure is logged as "cannot prepare the profile for
reconciliation", A stays alive, and it adopts nothing. B then runs as a
secondary; history and the browser PID stay unchanged. After A is stopped and
`owner.json` is restored, C starts, becomes primary, and adopts the same browser
exactly once.

Results: reconciliation failure is non-fatal by design. Ownership stays held
while A lives, nothing is written, no duplicate browser is created, and the next
primary reconciles normally. This is the current behavior, not a new policy.

## 5. Slow-start secondary arrival

`a_secondary_cannot_manage_the_runtime_while_the_primary_startup_is_paused`
(`tests/chromium_graphical.rs:2371`).

1. A running browser and an `Active` row are seeded.
2. A acquires ownership and stops at the barrier before `AppContext::build`.
   The log proves "primary NEXUS instance acquired" and no "database ready".
3. B starts while A is paused. B exits successfully, logs "another NEXUS
   instance is primary", and logs no database initialization.
4. History equals the pre-A history, the browser PID is unchanged, and exactly
   one browser process exists.
5. The barrier is released. A logs "database ready" exactly once and adopts the
   runtime exactly once.
6. B2 activates again. It is forwarded to the running primary ("activation
   presented the existing dashboard"), the database is still initialized once,
   adoption is still once, history is unchanged, and the browser count is one.

The repeated activation does not cause a second context, reconciliation,
worker, adoption or lifecycle write.

## 6. Secondary evidence

For every secondary process in these tests:

- exit status is success;
- the log says "another NEXUS instance is primary; forwarding activation and
  exiting";
- "database ready" count does not increase;
- "primary NEXUS instance acquired" count does not increase;
- application history is unchanged;
- browser process count is unchanged;
- no adoption line is added.

The remote branch returns before `startup_test_gate` and `AppContext::build`, so
this is enforced by the call sequence, not by convention or SQLite locking.

## 7. M7.2–M7.4 coverage cross-reference

New tests added by this closeout:

- `src/chromium/mod.rs:2260` `a_later_scan_succeeds_after_worker_recovery`
- `src/chromium/mod.rs:2277` `repeated_worker_loss_and_replacement_is_bounded`
- `src/chromium/mod.rs:2347` `repeated_failure_and_recovery_cycles_stay_bounded`
- `src/ui/app_window.rs` `callback_is_current` unit tests
  (`a_callback_from_a_replaced_generation_is_not_current`,
  `a_callback_from_a_retired_token_is_not_current`)

M7.2 required cases:

| Case | Evidence |
| --- | --- |
| Worker exits before receiving | `a_dispatch_to_a_dead_worker_detaches_without_staying_in_flight` |
| Worker exits during scan | `a_disconnected_worker_releases_the_in_flight_scan` |
| Result produced before delivery | `a_result_delivered_before_disconnect_is_processed_then_released` |
| Old result after replacement | `a_scan_result_clears_only_its_own_dispatch` |
| Repeated loss/recovery | `repeated_worker_loss_and_replacement_is_bounded` (new) |
| Two requests while one in flight | `a_second_scan_cannot_start_while_one_is_in_flight` |
| Later scan after recovery | `a_later_scan_succeeds_after_worker_recovery` (new) |
| Shutdown during scan | Inspection only: `is_idle` (`src/chromium/mod.rs:1026`) stops the monitor when no runtime/probe remains; the host and its in-flight state are then dropped. No direct test exists. |

M7.3 required cases:

| Case | Evidence |
| --- | --- |
| Live navigation failure shows banner | `a_main_frame_failure_on_a_live_runtime_keeps_the_view_and_recovers` |
| Reload reuses generation | Same test: the runtime token is unchanged after Reload |
| Fresh runtime clears old banner | `a_fresh_runtime_clears_the_previous_failure_banner` |
| Stale callback cannot restore it | `callback_is_current` tests (new); the graphical fresh-runtime test confirms the banner stays hidden |
| Terminal Error stays a status page | `a_network_failure_is_recorded_and_retry_recovers_after_the_url_is_fixed` |
| Existing persistence/isolation | Existing WebKit suites remain green |

M7.4 required cases:

| Case | Evidence |
| --- | --- |
| Same error in one episode | `the_same_problem_is_deduplicated_within_one_episode` |
| Recovery advances episode | `a_confirmed_scan_advances_the_monitor_episode` |
| Same error after recovery reports again | `a_confirmed_scan_advances_the_monitor_episode` |
| Different titles do not collapse | `different_problem_titles_do_not_collapse` |
| Repeated cycles stay bounded | `repeated_failure_and_recovery_cycles_stay_bounded` (new) |
| Old callbacks cannot reopen episode | Same generation/token predicate tests as M7.3 |

Aggregate counts are not used as proof. The named cases above are the evidence.

## 8. Test and build results

Environment: `DISPLAY=:0`, `CARGO_NET_OFFLINE=true`, branch
`feat/phase-1-foundation`, HEAD `263a7e8cd44f26f1ae7a1367f7ea69d518321545`.

Graphical tests were run with
`TMPDIR=<project>/target/test-tmp` because the 2 GB `/tmp` tmpfs filled with
Chrome/WebKit profiles. The test roots are still created through
`std::env::temp_dir()`, so only the location changed.

- Chromium graphical: **22 passed, 0 failed** (18 existing + 4 new). Command:
  `cargo test --locked --test chromium_graphical -- --ignored --test-threads=1 --nocapture`.
- WebKit graphical: **12 passed, 0 failed**. Command:
  `cargo test --locked --test webkit_graphical -- --ignored --test-threads=1 --nocapture`.
- Headless debug, full `cargo test --locked`: **205 passed, 0 failed**
  (144 library tests + 61 integration tests; graphical binaries skip without
  `--ignored`).
- Headless release, full `cargo test --locked --release`: **204 passed, 0 failed**
  (143 library tests + 61 integration tests). The difference is a debug-only
  assertion test, as in M7.
- `cargo check --locked --all-targets`: pass.
- `cargo build --locked`: pass.
- `cargo clippy --locked --all-targets`: no new warning. The one warning is the
  pre-existing `assertions_on_constants` at `src/core/app_registry.rs:785`.
- `cargo fmt --check` could not run: rustfmt is not on `PATH` in this
  environment (the same condition that makes `make check` print `fmt: SKIPPED`).

No test was weakened, removed or ignored to obtain these results. The new tests
are additive.

## 9. Limitations and deviations

1. A secondary activation attempted while the primary is paused before
   `connect_activate` is forwarded at the D-Bus level but may not produce the
   "activation presented" log at that moment; the primary has not connected the
   handler yet. The test therefore asserts activation forwarding through B's
   clean exit and proves presentation through a later B2 after A is running.
   This does not affect ownership or runtime management.
2. Shutdown during an in-flight scan is verified by code inspection only. The
   monitor stops when no runtime and no probe remain, and the host state is
   dropped with the process. There is no direct unit test for that ordering.
3. A stale WebKit callback is tested through the `callback_is_current`
   predicate and through the graphical fresh-runtime banner test. A forced
   interleaving of a delayed old callback with a new runtime is not simulated.
4. Reconciliation failure is deliberately non-fatal in the current design. This
   closeout verifies the current behavior; it does not add a retry policy.
5. The test hooks are compiled into the release binary. They are inert without
   their environment variables, but they are production-source test support,
   not a runtime feature. No schema, dependency or engine change was made.
6. Graphical suites were run in debug only. Release builds were validated with
   the headless suite; the graphical commands were not repeated in release.
7. The full graphical suites require a working X11 display and a writable,
   sufficiently large temporary directory. They are not hermetic on a small
   tmpfs.

## 10. Git state

Baseline, before this closeout: same HEAD, 32 status entries (15 modified
tracked files, 17 untracked files), no stash.

Final: same HEAD `263a7e8`, **33** status entries. The only added entry is this
report (`?? nexus/research/phase-2b.4/M7_1_CLOSEOUT_REPORT.md`). The other 32
entries are the pre-existing M0–M7 work. This closeout modified
`nexus/src/application.rs`, `nexus/src/chromium/mod.rs`,
`nexus/src/ui/app_window.rs` and `nexus/tests/chromium_graphical.rs`, all already
part of the uncommitted M7 work.

No commit, push, stash, rebase or reset was performed. `git stash list` is empty.
The historical `M7_REMEDIATION_REPORT.md` was not modified.

## 11. Invariant check

- No runtime-owning `AppContext` exists before primary ownership: enforced by the
  call order and exercised by the paused-primary test.
- A secondary never manages a runtime or lifecycle state: exercised by four
  genuine two-process tests.
- No duplicate launch or adoption: adoption count and browser PID are asserted.
- SQLite is not used as the ownership mechanism: ownership is the GApplication
  bus name, acquired before the database is opened.
- The coordinator remains the only lifecycle decision/writing path: unchanged by
  this closeout.
- Commit-before-token and generation-bound retirement: unchanged.
- Uncertain evidence never authorizes spawn/adoption, and stale worker/callback
  results cannot mutate newer state: unchanged and additionally covered by the
  new scan and callback tests.
