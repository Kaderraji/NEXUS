# NEXUS Phase 2B.4 / M7 — Single-Instance Ownership and Monitor Reliability

Date: 2026-12-11
Branch: `feat/phase-1-foundation`
Scope: remediation of M6-1 … M6-4 (no features, no schema, no dependency change)

## 1. Executive verdict

**PASS**, with the fault-injection limitations listed in §16.

- Primary-instance ownership is established before any runtime-owning work:
  `adw::Application::register()` and `is_remote()` run before
  `AppContext::build()`, database access and Chromium reconciliation
  (`src/application.rs:158-181`).
- A genuine two-OS-process regression proves exclusive ownership: the secondary
  opens no database, builds no context, reconciles nothing, starts no worker,
  writes no lifecycle row and creates no duplicate browser
  (`tests/chromium_graphical.rs:2077`).
- Chromium in-flight scans are bound to a monotonic scan id and every worker-loss
  path releases the in-flight state; a replacement worker starts idempotently
  (`src/chromium/mod.rs:928-1122`).
- WebKit failure presentation is generation-bound: a fresh runtime clears the
  previous banner before building its view, and an old callback cannot restore it
  (`src/ui/app_window.rs:408-466, 703-707`).
- Monitor problems are deduplicated per application, title and failure episode;
  a completed scan advances the episode, so the same failure after recovery is
  reported again (`src/chromium/mod.rs:1183-1203, 1874-1890`).
- All M3 invariants remain intact; no adapter bypasses the coordinator and no
  lifecycle write path changed.

## 2. Baseline Git state

Before M7:

- HEAD: `263a7e8cd44f26f1ae7a1367f7ea69d518321545`
  (`docs(research): audit the lifecycle and record the M0 checkpoint plan`)
- Branch: `feat/phase-1-foundation`
- Working tree: 30 entries (15 modified files, 15 untracked research/source
  files from M0–M6). No commits, resets or stashes were made during M7.
- Pre-existing M0–M6 work was preserved; this report separates M7 changes by
  subject below.

Final state: the same HEAD and branch; the tree additionally contains this
report and the M7 documentation edits. Nothing was committed or pushed.

## 3. Root cause and resolution of M6-1

**Root cause.** `run()` called `AppContext::build(paths)` before an
`adw::Application` existed. `AppContext::build` opens the database and calls
`ChromiumHost::reconcile()` (`src/application.rs:57-78`). A second process could
therefore open the database, reconcile rows and adopt a live browser in the
window before GApplication registration revealed that another process was
primary.

**Resolution.** `run()` now builds and registers the application, then checks
`is_remote()` (`src/application.rs:157-181`). Only after the process is known to
be primary does it call `AppContext::build`. A remote process logs the decision,
calls `run()` to forward activation and returns; it never constructs a context.

`adw::init()` still runs first, because GTK must be initialised before an
`adw::Application` can be created. That call reads no database and touches no
runtime state, so it does not weaken the boundary.

## 4. GApplication startup and ownership sequence

1. Resolve XDG paths, ensure directories, load settings, install logging
   (`src/application.rs:143-156`).
2. `adw::init()`.
3. Build `adw::Application` with `io.github.kaderraji.Nexus` and call
   `register()`.
4. Evaluate `is_remote()`.
   - Remote: log `another NEXUS instance is primary`, forward activation through
     `run()`, exit.
   - Primary: log `primary NEXUS instance acquired`.
5. Primary only: `AppContext::build` (database open, migrations, Chromium
   reconcile), theme, `activate` and `shutdown` handlers, `run()`.
6. On exit, the session-bus name is released; a later process can register as
   primary.

Ownership becomes authoritative the moment `register()` succeeds and
`is_remote()` is false. Database access, context construction and reconciliation
all start after that point. Repeated primary activation is handled by
`connect_activate`: an existing dashboard is presented, and no second context or
runtime is created (`src/application.rs:186-198`).

## 5. Genuine two-process regression

Test: `a_second_nexus_process_cannot_own_the_primary_runtime`
(`tests/chromium_graphical.rs:2077`).

Architecture:

- One temporary database, one temporary profile tree and one uniquely named
  Chromium application.
- A private Chrome process started by the test with the generated
  `--user-data-dir` and `--app` arguments; the test waits for an attributable
  window.
- One private D-Bus session (`gtk::gio::TestDBus`). `TestDBus::up()` unsets
  `DISPLAY`; the test captures `DISPLAY` first and passes it explicitly to each
  child (`tests/chromium_graphical.rs:2018-2035`).
- Two real `CARGO_BIN_EXE_nexus` binaries (`m7_spawn`), sharing the same
  `XDG_*` directories and D-Bus address.

The test establishes:

1. Process A becomes primary (`primary NEXUS instance acquired` appears once).
2. A builds one context (`database ready` appears once).
3. A adopts the isolated browser (`adopted an existing runtime` appears once).
4. Process B starts against the same database.
5. B logs `another NEXUS instance is primary` and exits with success.
6. B never logs `database ready`, never reconciles and never adopts.
7. B's activation reaches A (`activation presented the existing dashboard`).
8. A second B run forwards activation again; the database-ready and
   adoption counts stay at one.
9. Application state stays `Active`, lifecycle history is byte-for-byte
   unchanged, and exactly one browser process exists with the original PID.
10. B's exit does not stop A.
11. `SIGTERM` to A ends it.
12. A new process C then becomes primary, proving ownership release.
13. Cleanup kills only the browser the test started.

## 6. Secondary-instance behaviour

A secondary instance performs only: path discovery, settings load, logging,
GTK init, application construction, `register()`, the remote branch and `run()`
for activation forwarding. It cannot open the database, build `AppContext`,
reconcile, adopt, spawn a worker, allocate/retire a token or write history. The
test asserts all observable consequences of that restriction.

## 7. Root cause and resolution of M6-2

**Root cause.** `in_flight` was a bare flag cleared only when a scan result was
delivered. If the worker thread ended during a dispatch, the result never
arrived and the flag stayed set; later scans were refused forever.

**Resolution.** `scan_in_flight` holds the scan id, and only a matching result
clears it (`drain_responses`, `src/chromium/mod.rs:1041-1095`). Worker loss is
handled on three independent paths:

- a finished thread is joined and detached before a new scan
  (`reap_finished_worker`, `src/chromium/mod.rs:969-988`);
- a closed response channel releases the in-flight id and detaches the worker
  (`src/chromium/mod.rs:1084-1094`);
- a failed dispatch detaches the channels and releases the scan
  (`send`, `src/chromium/mod.rs:991-1011`).

`request_scan` refuses a second scan while one is in flight and calls
`ensure_worker`, which creates a replacement only when no request channel exists
(`src/chromium/mod.rs:928-953, 1126-1181`). A dispatch failure is reported; it is
never silently dropped.

## 8. Worker/in-flight scan recovery design

- Scan identity: `next_scan_id` increments per dispatch and is stored with the
  in-flight state. A superseded result is logged and does not clear the current
  id; its observations are still classified, but they cannot mutate a runtime
  whose generation no longer matches (existing M3 generation checks).
- Bounded completion: worker death releases the scan immediately; no arbitrary
  timeout is used to declare a slow scan dead.
- Idempotent replacement: `ensure_worker` is a no-op while a request channel
  exists; a finished thread is reaped first.
- Identity preservation: recovery replaces only the channel/thread; the tracked
  runtime's PID, profile and token are untouched.
- Shutdown: once no runtime and no probe remains, the monitor timer breaks
  (`is_idle`), so it cannot keep dispatching into a dead worker.
- Persistence failure is unrelated to scan completion: a failed commit keeps the
  existing token and runtime entry (M3 contract, unchanged).

Regression tests in `src/chromium/mod.rs`:

- `a_scan_result_clears_only_its_own_dispatch` (2185)
- `a_disconnected_worker_releases_the_in_flight_scan` (2203)
- `a_result_delivered_before_disconnect_is_processed_then_released` (2215)
- `a_dispatch_to_a_dead_worker_detaches_without_staying_in_flight` (2227)
- `a_finished_worker_is_reaped_before_another_scan` (2245)
- `a_second_scan_cannot_start_while_one_is_in_flight` (2260)

## 9. Root cause and resolution of M6-3

**Root cause.** The failure banner is a window-level widget. A new runtime reused
the same surface and never hid the banner left by the previous runtime, so the
old failure stayed visible over a fresh view.

**Resolution.** `open_runtime` calls `clear_banner(surface)` after reading the
application row and before replacing the runtime or building the view
(`src/ui/app_window.rs:408-416`). The banner is hidden even if the new build then
fails, because that failure has its own terminal status page. Runtime callbacks
already carry the surface generation and token; a callback from a replaced view
is dropped before `handle_event`, so it cannot reveal the banner over a newer
runtime (`src/ui/app_window.rs:437-450`). The banner is not hidden on an
ordinary navigation failure of the current live runtime, so Reload remains
available, and terminal Error presentation is separate.

## 10. WebKit generation-bound failure presentation

- `surface.generation` increments once per fresh runtime.
- `open_runtime` clears the banner before incrementing and building.
- Each event callback checks `surface.generation == generation` and
  `surface.token == Some(token)`.
- A live main-frame failure while `Active` records nothing and offers the
  non-blocking Reload banner.
- A terminal launch/recovery failure uses the status page, not the banner.

Graphical test: `a_fresh_runtime_clears_the_previous_failure_banner`
(`tests/webkit_graphical.rs:1234`). Existing failure, recovery, persistence and
isolation tests remain green.

## 11. Root cause and resolution of M6-4

**Root cause.** Problem suppression compared only application id and title and
stored the result permanently, so once a monitor problem had been reported it
could never be reported again after a recovery.

**Resolution.** Suppression is keyed by application, title and failure **episode**
(`report_episode`, `src/chromium/mod.rs:1874-1890`). Monitor failures read the
application's current episode (`report_monitor_failure`, 1183-1187). A completed
scan that contains the application advances its episode
(`confirm_monitor_success`, 1189-1203). Ordinary problems use episode 0. The map
is bounded by tracked applications and is cleared for an application when it is
  no longer tracked (`clear_reported`, 1893-1898).

## 12. Failure-episode deduplication behaviour

- Repeated identical failures in one episode: one report.
- Confirmed recovery: episode advances.
- Same failure after recovery: reported again.
- Different titles: separate keys, never collapsed.
- Old callbacks cannot reopen a retired episode: the token/generation gate
  rejects them before reporting.
- No permanent per-error storage, no unbounded history.

Regression tests:

- `the_same_problem_is_deduplicated_within_one_episode` (2273)
- `a_confirmed_scan_advances_the_monitor_episode` (2286)
- `different_problem_titles_do_not_collapse` (2316)

## 13. M3 invariant preservation

- The coordinator remains the only production decision authority; the M7 code
  changes dispatch, monitoring and presentation, not the decision table.
- `AppRegistry::commit_plan` remains the transactional write path; no adapter
  writes lifecycle rows.
- Token allocation still follows a successful commit and receipt validation.
  Worker recovery reuses the existing runtime token; it neither allocates nor
  retires.
- Scan ids are independent of runtime generations. An old scan result cannot
  clear a newer scan, and the existing generation check still prevents an old
  observation from mutating a newer runtime.
- No secondary process can reach `AppContext`, so the "no secondary manages the
  primary's runtime" invariant is now enforced by construction, not convention.
- No schema, dependency or engine change was made.

## 14. Tests and validation

Environment: Ubuntu 26.04, live XWayland `DISPLAY=:0`, debug and release
profiles, `CARGO_NET_OFFLINE=true`.

| Check | Result |
|---|---|
| `cargo test --locked` (debug) | **200 passed, 0 failed**: 139 lib + 61 integration (8 chromium, 17 database, 8 lifecycle, 5 profile, 15 registry, 8 webkit) |
| `cargo test --locked --release` | **199 passed, 0 failed**: 138 lib + 61 integration. The debug-only assertion test `core::app_registry::tests::a_spawn_with_a_problem_is_a_programming_error` is excluded in release. |
| `cargo test --test chromium_graphical -- --ignored --test-threads=1 --nocapture` | **18 passed, 0 failed** |
| `cargo test --test webkit_graphical -- --ignored --test-threads=1 --nocapture` | **12 passed, 0 failed** |
| `cargo check --locked --all-targets` | pass |
| `cargo build --locked` | pass |
| `make check` | pass (tests + Python/Bash syntax); `fmt`/`clippy` are still **skipped by the Makefile** as "not installed" |
| `cargo fmt --check` | not run: rustfmt is not installed |
| `cargo clippy --locked --all-targets` | runs (clippy 0.1.93 is installed in `$HOME/.cargo/bin`); one warning remains: `assertions_on_constants` at `src/core/app_registry.rs:785`, a pre-existing debug/release assertion. The M7 `unneeded_return` warning at `src/chromium/mod.rs:1673` was fixed. |

Graphical suites are ignored by default and were run separately on the live
display. No stray browser processes were left behind; the suite's stray cleanup
ran after each test.

## 15. Documentation changes

- `nexus/docs/LIFECYCLE.md`
  - new "Single NEXUS instance" section with the authoritative startup sequence
    and secondary behaviour;
  - `commit_plan` named as the lifecycle persistence path;
  - `Gone` evidence table qualified: production constructs
    `Presence::Gone { clean: Some(false) }`; `Some(true)` comes from the Chromium
    scan; `clean: None` is not a `Presence` any adapter builds (WebKit uses the
    equivalent `RuntimeEnded { clean: None }` observation);
  - new "Worker and scan recovery" and "Monitor failure episodes" sections;
  - WebKit failure-banner generation behaviour.
- `nexus/docs/ARCHITECTURE.md`
  - new "Startup and single-instance ownership" section and a pointer to the
    two-process regression.
- `docs/STATUS.md`
  - M7 recorded as done, with exact counts and the uncommitted state.
- `docs/MEMORY.md`
  - durable M7 decisions and the `TestDBus`/`DISPLAY` gotcha.

Historical reports were not edited.

## 16. Deviations and unverified behaviour

- **GTK init precedes ownership.** `adw::init()` must run before an
  `adw::Application` exists. The call opens no database and touches no runtime
  state, so the M7 gate starts at `register()`.
- **`TestDBus` side effect.** `gio::TestDBus::up()` unsets `DISPLAY`; the test
  captures it and restores it for each child. Without this, GTK init fails in the
  child (`Failed to initialize GTK`).
- **Heterogeneous failure cases.** The deterministic regression covers: primary
  exits before a later process starts (C becomes primary), repeated secondary
  activation, and the normal primary/secondary path. It does **not** deterministically
  inject: a secondary arriving during a slow primary initialisation, a primary
  crash between ownership and context construction, a primary failure during
  reconciliation, or an inaccessible database after ownership. These paths are
  argued from the ordering (ownership precedes all of them) but were not forced
  in a test.
- **Primary worker activity.** The two-process test proves A adopts exactly once
  and does not re-reconcile after B activates. It does not directly assert a
  scan tick; worker and scan recovery are proved by the six unit tests in §14.
- **Browser is adopted, not launched by A.** The test starts the browser first so
  that the adoption path is the one exercised. The launch path is covered by the
  existing graphical Chromium tests.

## 17. Remaining findings and risks

- Silent conflicting-identity scans, the narrow launch lock race and public
  registry write helpers remain from M4/M5; M7 did not change them.
- A primary that dies between `register()` and `AppContext::build()` leaves no
  automatic recovery; the next process becomes primary and starts cleanly, which
  is the intended boundary but was not fault-injected.
- The monitor episode map is in memory only. It resets on process restart, which
  can re-report one problem after a restart; this is bounded and preferable to
  permanent suppression.
- Chromium monitoring still depends on `/proc` and `x11-utils`, as before.

## 18. Final Git state

- Branch and HEAD unchanged: `feat/phase-1-foundation` at `263a7e8`.
- No commits, pushes, amends, rebases, resets or stashes.
- M7 changes are mixed into the existing uncommitted phase-2B.4 tree:
  `nexus/src/application.rs`, `nexus/src/chromium/mod.rs`,
  `nexus/tests/chromium_graphical.rs`, `nexus/tests/webkit_graphical.rs`
  (M7.3 test), `nexus/docs/LIFECYCLE.md`, `nexus/docs/ARCHITECTURE.md`,
  `docs/STATUS.md`, `docs/MEMORY.md`, this report, plus the earlier M0–M6 work.
- No historical report was overwritten.

## 19. Recommendation for M8

Before M8, review and commit M0–M7 in small atomic commits (the phase rules
forbade committing during implementation). For M8, address the still-open
items in `docs/STATUS.md`: reopening an `Idle` Chromium window, close/focus
actions, WebKit permission/download/popup hardening, and the remaining low
severity findings from M4/M5. Do not start a new engine or Wayland feature
without a new measured decision.
