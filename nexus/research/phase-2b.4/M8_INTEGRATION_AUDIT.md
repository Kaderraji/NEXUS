# NEXUS Phase 2B.4 / M8 — Post-M7 End-to-End Architecture and Integration Audit

Date: 2026-12-11. Read-only audit. No source, test, schema, dependency, configuration
or existing report was modified. The only new repository file is this report.

---

## 1. Executive verdict

**CONDITIONAL.**

The lifecycle core is coherent. The coordinator is the only decision path, the
registry is the only writer, tokens are generation-bound, uncertainty does not
authorise work, and the Chromium ownership taxonomy matches the current source.
The M7 single-instance ordering and worker-recovery work is present and the
two-process regression tests are genuine.

Three **High** defects were found and reproduced in the integrated UI layer. All
three are the same class: a `RefCell` guard is held across a call that re-enters
the same cell, and the panic aborts the process because it unwinds through a GTK
signal trampoline (exit 134, `thread caused non-unwinding panic. aborting.`):

1. **M8-H1** — `WindowManager::close_all()` holds `windows.borrow_mut()` while
   `window.close()` fires the window's `close-request` handler, which borrows the
   same map. A normal shutdown that still has a WebKit window in the map aborts.
2. **M8-H2** — `ui::dialogs::confirm_delete` holds `registry.borrow_mut()` across
   `context.refresh_dashboard()`. Deleting an application from the dashboard (or
   from a WebKit window while the dashboard exists) aborts.
3. **M8-H3** — `ui::app_window::shutdown` holds `registry.borrow_mut()` across
   `note()`, which calls `refresh_dashboard()`. Closing a WebKit application
   window while the dashboard exists aborts.

Each was reproduced with a small out-of-tree harness that links the current
working tree (see §2.5 and §15.6). The underlying lifecycle rows for the affected
action are committed *before* the panic in H2 and H3, so this is a reliability and
availability defect, not data corruption. No profile data is deleted or moved.

Three Medium findings are recorded: a one-shot startup reconciliation that a
short-lived second Chrome process can defeat; an adopted live windowless runtime
that the 15 s startup timeout can turn into `Error` and unmonitor; and a
single-instance guarantee that is scoped to one session bus with no database-level
lock.

`cargo fmt --check` now fails (107 hunks in 9 files) because `rustfmt` is present
in `~/.cargo/bin`. `cargo clippy -- -D warnings` fails on the known
`assertions_on_constants` test assertion. Plain `make check` still passes because
it cannot see those tools on `PATH`.

Verdict rule applied: PASS is excluded by three unresolved High defects.
CONDITIONAL is chosen, not REJECT, because no core ownership, token, persistence
or duplicate-runtime invariant is broken; the defects are bounded, understood,
and fixable without redesign. **Do not start M9 before H1–H3 are fixed and
covered by regression tests.**

Counts: **Critical 0, High 3, Medium 3, Low 9, Informational 2.**

---

## 2. Scope and evidence limitations

### 2.1 What was audited

The integrated system after M7: GApplication ownership and startup, the
coordinator and persistence boundary, every `Presence` constructor, the Chromium
discovery/ownership/worker/monitor path, the WebKit runtime and window glue, both
engines against the shared contract, the schema and filesystem boundary, the test
code, the documentation, and the operational assumptions.

### 2.2 Method

Evidence classes used throughout:

- **VERIFIED** — established from current source, current tests, or a reproducible
  execution recorded here.
- **CONTRADICTED** — current implementation or evidence disproves a documented
  claim.
- **UNVERIFIED** — plausible or documented, but the evidence is insufficient.

Phase reports were read as claims, never as proof. Call paths were traced in
source. Test totals were not treated as architectural evidence.

### 2.3 Limitations of this audit

1. No native Wayland session, no GNOME session-bus ownership test, and no
   multi-user or `hidepid` `/proc` were exercised. X11 findings are host-specific.
2. The three High defects were reproduced through the library API, not by driving
   the installed application binary. The production call path is the same code,
   but the full process bootstrap (`app.run`, GApplication signal ordering) was
   not replayed end to end.
3. Release-mode graphical suites were not run. Release was validated headless.
4. The Chromium suite is timing-sensitive on this host. Every run is reported,
   including the failing one. No run was discarded.
5. Brave adoption/restart was not re-run for M8; Brave identity coverage comes from
   the existing graphical tests read in source and from the 3 full runs.
6. Memory and CPU measurements were not repeated. No performance claim is made.

### 2.4 Environment

Ubuntu 26.04, kernel host with GNOME Wayland and XWayland on `:0`, Rust 1.93.1,
Chrome 158.0.8127.107 at `/usr/bin/google-chrome`, Brave at
`/opt/brave.com/brave/brave` (both discoverable), WebKitGTK 2.52.6, `x11-utils`
present, system SQLite 3.46.1. `/` was 94 % full; `/tmp` is a 2 GB tmpfs and
filled once during the audit, so graphical tests use
`TMPDIR=<repo>/nexus/target/test-tmp`.

### 2.5 Out-of-tree reproduction harness (not a repository change)

Three small binaries under `/tmp/m8-closeall` depend on `nexus` by path and call
the current working tree's library. They build into
`nexus/target/m8repro` (ignored) and use `Paths::rooted_at` under
`target/test-tmp`, so no user data is touched. They are diagnostics only; they
are not part of the repository and are not proposed as tests.

---

## 3. Repository baseline and final state

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged | none |
| Unstaged | 15 tracked files (`docs/STATUS.md`, `nexus/docs/ARCHITECTURE.md`, `nexus/docs/LIFECYCLE.md`, `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md`, `nexus/src/application.rs`, `nexus/src/chromium/mod.rs`, `nexus/src/chromium/process.rs`, `nexus/src/core/app_registry.rs`, `nexus/src/core/mod.rs`, `nexus/src/database/repositories.rs`, `nexus/src/error.rs`, `nexus/src/ui/app_window.rs`, `nexus/tests/chromium_graphical.rs`, `nexus/tests/registry_tests.rs`, `nexus/tests/webkit_graphical.rs`) |
| Untracked | 19 files: M0–M7 reports plus `nexus/src/chromium/owner.rs`, `nexus/src/core/coordinator.rs` |
| Status entries at baseline | 34 |
| Stash | empty |
| Diff size | 15 files, +6206 / −697 |

Ownership of the uncommitted work: it is the M0–M7 Phase 2B.4 work described by
`M5_REMEDIATION_REPORT.md`, `M7_1_CLOSEOUT_REPORT.md` and
`M7_FINAL_VERIFICATION_REPORT.md`, plus the documentation amendments those
reports name. No file was attributed to M8.

Final state: same HEAD, **35** status entries. The only addition is
`?? nexus/research/phase-2b.4/M8_INTEGRATION_AUDIT.md`. No tracked file changed;
`git diff` is identical to the baseline. No commit, push, stage, stash, rebase or
reset was performed. The out-of-tree harness and its build output are outside git
tracking.

Reports read: `PHASE2B_4_ARCHITECTURE_AUDIT.md`, `M0_A_CHECKPOINT_AUDIT.md`,
`M0_A_1_CONTRACT_REVIEW.md`, `M0_B_EXECUTION_REPORT.md`, M1/M2 reports,
`M3_1_CONTRACT_AMENDMENT.md`, `M3_2`/`M3_3`/`M3_4` execution reports,
`M4_ARCHITECTURE_AUDIT.md`, `M5_REMEDIATION_REPORT.md`,
`M6_POST_REMEDIATION_AUDIT.md`, `M7_REMEDIATION_REPORT.md`,
`M7_1_CLOSEOUT_REPORT.md`, `M7_FINAL_VERIFICATION_REPORT.md`, plus
`docs/STATUS.md`, `docs/MEMORY.md`, `nexus/docs/ARCHITECTURE.md`,
`nexus/docs/LIFECYCLE.md`, `nexus/docs/DATABASE.md`.

---

## 4. Architecture and call-path map

### 4.1 Startup

```text
main() → nexus::run() [application.rs:180]
  Paths::discover → ensure
  Settings::load → logging::init
  adw::init
  adw::Application::builder(APP_ID).build
  app.register()                     ← ownership acquired
  if app.is_remote(): app.run(); return        (secondary)
  startup_test_gate()                (inert without NEXUS_TEST_*)
  AppContext::build(paths)
    database::open → PRAGMA foreign_keys/WAL/busy_timeout
    run_migrations (v1..v3)
    AppRegistry::new(connection, profiles_dir)
    ChromiumHost::new + attach(context)
    ChromiumHost::reconcile()        ← probes rows that claim a runtime
  apply_theme
  connect_activate  → build/reuse dashboard
  connect_shutdown  → windows.close_all()      ← M8-H1
  app.run()
```

Secondary processes never call `AppContext::build`, open the database, reconcile,
start a worker or write a row. VERIFIED from source and from the four genuine
two-process tests.

### 4.2 Chromium request path

```text
dashboard Open
  ui::launch::open → ChromiumHost::open
    registry.require_app / profile / state
    ChromiumProfile::prepare (validated profile root + 0700 engine dir)
    ensure_worker, ensure_monitor
    WorkRequest::Probe → worker
      discovery/verify → owner::inspect(/proc + x11 + SingletonLock)
  apply_probe
    coordinator::decide(state, Chromium, Trigger::Request{presence})
    registry.commit_plan(steps) → Committed (private receipt)
    coordinator.accept(receipt, decision) → Plan
    apply_plan: Spawn | Track | None | Refused
      Spawn → WorkRequest::Launch → apply_launch
      Track → bind (no process is started)
```

### 4.3 Chromium monitor path

```text
glib timeout 250 ms → tick
  reap_finished_worker
  drain_responses
    Probed/LaunchFailed/Scanned
  prune_deleted
  every 4th tick: request_scan → one ScanRequest{scan_id, targets}
  enforce_timeouts (25 s dispatch, 15 s first window)
scan response on main context
  scan_id matches? clear in_flight (otherwise keep newer)
  confirm_monitor_success (episode; not scan-id gated — §11)
  apply_scan → per target generation check → classify_scan
    record_observation → coordinator.observe → commit_plan → accept_for(token)
    terminal plan retires token; runtime entry released
```

### 4.4 WebKit path

```text
dashboard Open
  ui::launch::open → WindowManager::present → app_window::build
    request_runtime(Open)
      decide(Installed/…, WebKit, Request{NoRuntime})
      commit_plan → webkit_coordinator.accept → Spawn
      start_runtime → WebRuntime::open (session + view, load_uri)
WebEvent on the main context (generation + token guard)
  Loaded/LoadFailed/RuntimeEnded → observe → decide → commit → accept_for
window close-request → shutdown
  decide(WindowClosed) → commit_plan → accept_for → note
  runtime dropped (web process terminated)                     ← M8-H3
dashboard Delete → dialogs::confirm_delete
  registry.delete_app → refresh_dashboard → dashboard.reload   ← M8-H2
app shutdown → WindowManager::close_all → window.close()       ← M8-H1
```

---

## 5. Findings register

Severity: Critical / High / Medium / Low / Informational. Every High was
reproduced; Medium and Low are source-confirmed unless stated.

### 5.1 High

| ID | Finding | Evidence | Test covers? | Disposition |
|---|---|---|---|---|
| **M8-H1** | `close_all()` aborts on shutdown while a WebKit window is tracked | `window_manager.rs:56-60` holds `windows.borrow_mut().drain()` across `window.close()`; the handler at `window_manager.rs:40-44` calls `borrow_mut()` again. Repro exit 134, panic `window_manager.rs:41:33 RefCell already borrowed`. Called from `application.rs:236`. | No test calls `close_all`; no clean shutdown test exists. | Fix by collecting windows with the borrow dropped, then closing. Add a shutdown regression test. |
| **M8-H2** | Deleting an application aborts NEXUS | `dialogs.rs:153-158` holds `registry.borrow_mut()` for the whole `match`, and the `Ok(true)` arm calls `refresh_dashboard()` → `dashboard.rs:29` `registry.borrow()`. Repro exit 134, panic `dashboard.rs:29:48`. The row is deleted before the panic. | No test drives the delete dialog; graphical delete tests call `registry.delete_app` directly. | Bind the delete result before the arm; refresh after the guard drops. Add a dialog-level regression test. |
| **M8-H3** | Closing a WebKit application window aborts NEXUS | `app_window.rs:770-786` holds `registry.borrow_mut()` across `accept_for` and `note`; `note` (`:695-704`) calls `refresh_dashboard()` → `dashboard.rs:29`. Repro: state Active, `window.close()`, exit 134, panic `dashboard.rs:29:48`. `Unloading → Unloaded` is committed before the panic. | WebKit graphical tests close windows with `context.dashboard == None`, so `refresh_dashboard` returns early and the defect is invisible. | Drop the registry guard before `note`, as `request_runtime` already does. Add a test with a live dashboard. |

### 5.2 Medium

| ID | Finding | Evidence | Test covers? | Disposition |
|---|---|---|---|---|
| **M8-M1** | Startup reconciliation is one-shot; a transient second main process defeats adoption | `chromium/mod.rs:836-947` probes once; `owner::inspect` returns `Uncertain{MultipleCandidates}` for two verified mains. Chrome briefly creates a second main process: diagnostic observed 2 mains at 2.54 s for one 50 ms sample. Run 2 failed `a_secondary_cannot_manage…` at `chromium_graphical.rs:2431` with log "several runtimes match this application"; no adoption within 45 s. | The failing run is the evidence; no retry or stability test exists. | Retry reconcile while `Uncertain`, or defer it until the evidence is stable. At minimum, retry the probe after a bounded delay. |
| **M8-M2** | An adopted live windowless runtime can be recorded as `Error` and unmonitored after 15 s | `decide_request(Crashed, LiveWindowless)` records `[Recovering]` with `Track`; `bind` (`chromium/mod.rs:1493-1501`) maps that to `Phase::Launching`; `enforce_timeouts` (`:1289-1338`) applies `STARTUP_TIMEOUT` (15 s) to `Phase::Launching`, calls `fail(alive=true)`, and `Recovering + LaunchFailed → Error` retires the token and releases the entry. The browser keeps running, unmonitored. | No test covers a live windowless runtime on a `Crashed` row. | Use `Phase::Idle` for an adopted windowless runtime regardless of the committed row, or exempt adopted runtimes from the startup timeout. |
| **M8-M3** | Single-instance ownership is per session bus; there is no database-level lock | `application.rs:203-224`: only the GApplication bus name serialises primaries. `database::connection` uses WAL + 5 s busy timeout, which serialises writes, not decisions. Two processes with different `DBUS_SESSION_BUS_ADDRESS` (e.g. `dbus-run-session`) are both primary: both reconcile, scan and write. No test. | No test; M7 only tests one bus. | Document the boundary. Consider an advisory `flock` on the data directory in a later phase, or a schema-level owner row. No schema change in M8. |

### 5.3 Low

| ID | Finding | Evidence |
|---|---|---|
| **M8-L1** | A WebKit failure banner is not cleared by a successful load on the same runtime | `app_window.rs` `WebEvent::Loaded` stops the spinner and observes but never calls `clear_banner`; clearing happens only in `start_runtime` and the banner button. A header-bar reload after a failed navigation leaves "Could not load the page" visible. No test. |
| **M8-L2** | The empty-poll debounce counts non-consecutive empty scans | `empty_polls` resets only when `EMPTY_POLL_LIMIT` is reached (`chromium/mod.rs:1744-1755`); a successful scan (`ScanEvent::Nothing`) does not reset it. Two empty enumerations separated by a successful one still produce `WindowGone`, so a transient `xprop` skip can bounce `Active → Idle → Active`. Docs claim "two empty scans (≈2 s)"; they need not be consecutive. |
| **M8-L3** | Formatting and lint gates fail when the already-installed tools are on `PATH` | `~/.cargo/bin` contains `rustfmt` 1.8.0 and `cargo-clippy` 0.1.93. `cargo fmt --check` reports 107 hunks in 9 files (41 `chromium_graphical.rs`, 22 `chromium/mod.rs`, 19 `coordinator.rs`, 8 `owner.rs`, 5 each `webkit_graphical.rs`, `app_window.rs`, `app_registry.rs`, 1 each `registry_tests.rs`, `process.rs`). `cargo clippy … -D warnings` fails at `app_registry.rs:785`. Plain `make check` skips both and passes. |
| **M8-L4** | Startup test hooks are compiled into the release binary | `application.rs:170-205`: `NEXUS_TEST_START_BARRIER` and `NEXUS_TEST_FAIL_BEFORE_CONTEXT` pause or fail primary startup when set. Inert otherwise; acknowledged by M7.1 §9.5. |
| **M8-L5** | A database newer than the code is accepted | `migrations.rs:56-90` returns the stored `user_version` without comparing it to the newest migration. A v4 database is logged as ready and used with an unknown schema. |
| **M8-L6** | The engine subdirectory is not symlink-checked | `profiles.rs` rejects a symlinked profile root, but `chromium/profile.rs:ensure_private_dir` and `webkit.rs:ensure_private_dir` use `create_dir_all` + `set_permissions`, which follow a symlinked engine directory. A same-user link inside the 0700 profile redirects the browser's data dir outside the profile. No privilege boundary is crossed. |
| **M8-L7** | Documentation is stale or contradictory | See §16: `docs/STATUS.md:138-139` (200/199 headless, 18 Chromium tests; actual 208/207, 22), `:189-191` ("the next open records Crashed → Recovering rather than reconciling at startup"; startup reconciliation exists), `empty_state.rs:10` and `dashboard.rs:83` ("Phase 1 … native placeholder window"), `DATABASE.md:85` ("append `003_*.sql`" when 003 exists). |
| **M8-L8** | Deleting an application leaves process-local coordinator and episode entries | `prune_deleted` (`chromium/mod.rs:1184-1210`) removes the runtime, probe, sample and report entries but not the coordinator's current/retained token or `monitor_episode`. App UUIDs are never reused, so the leak is bounded by the number of deleted applications in one process. Still open from M6-7. |
| **M8-L9** | Unused lifecycle/UI surface | `owner.rs:256 Inspection::transition_allowed`, `coordinator.rs:462 clear_retained`, `window_manager.rs:52 open_count` have no production caller. Not a defect; it weakens the claim that presence always passes one gate, because the gate is informational only. |

### 5.4 Informational

| ID | Finding |
|---|---|
| **M8-I1** | A secondary emits GLib's "does not implement g_application_activate()" warning because `run()` activates a handler-less remote application (`application.rs:210-215`). Behaviour is correct (activation is forwarded); the log is noisy. |
| **M8-I2** | The superseded-scan report advances the monitor episode counter, as M7 §6.4 documented. Re-verified as harmless and bounded: it cannot suppress a later genuine report, cannot touch lifecycle state, and is unreachable on a live production channel (§11). |

---

## 6. Single-instance ownership audit

VERIFIED:

- `register()` and `is_remote()` run before `AppContext::build`, database access,
  migration, reconciliation, worker creation and any lifecycle write
  (`application.rs:203-232`).
- A secondary logs "another NEXUS instance is primary" and returns through
  `app.run()`. It never reaches `AppContext::build`.
- A failure after ownership (`startup_test_gate`, database open, migration) returns
  `Err` from `run()`, drops the application and releases the bus name.
  `an_initialization_failure…` and `a_database_failure…` prove a later process can
  then become primary.
- A reconciliation failure is logged per application and non-fatal; ownership is
  kept, history is unchanged, and a later start reconciles normally.
- Activation forwarding works while the primary runs, including a repeated
  secondary; the primary's dashboard is presented and no second context, worker,
  browser or row appears.

The M7 genuine two-process tests start real binaries on one private D-Bus session
and one data directory. They cover the paused-primary window, failure injection,
database failure, reconciliation failure and ownership release. They do not cover
a clean primary shutdown (H1/H3), because they stop the primary with `SIGTERM`.

CONTRADICTED: none of the M7 ownership claims.

UNVERIFIED / boundary: ownership is the session-bus name only (M8-M3). A
different session bus produces two primaries. Nothing prevents that today.

---

## 7. Coordinator and persistence audit

VERIFIED:

- `decide` is pure and total: no clock, registry, counter, filesystem or UI.
  Exhaustive unit tests cover every state × engine × request/presence and
  every observation combination, plus reconcile.
- All production lifecycle writes go through `AppRegistry::commit_plan`
  (`registry_tests` and the adapters). `transition` is a one-step wrapper over it.
  No direct SQL insert into `lifecycle_events` exists outside the repository.
- `commit_plan` takes `BEGIN IMMEDIATE` before reading the latest state, validates
  each step against the state produced by the previous one, inserts the ordered
  events, touches `updated_at`, checks the application row count, and commits.
  A failure rolls back every step and the timestamp. Tests cover invalid first and
  later steps, a competing writer, and a held write lock.
- An empty plan writes no event, no timestamp and no write transaction. It still
  requires the application row, so a normal receipt is never minted for a missing
  row.
- `Committed` has private fields and a private constructor, no `Clone`, and is
  test-constructible only under `#[cfg(test)]` in the same crate.
- `accept`/`accept_for` reject a receipt that differs in states or details, reject
  a `Spawn` that does not end in `Launching`/`Recovering`, and allocate a token
  only after both checks. A mismatch allocates and retires nothing.
- The `Spawn + problem` invariant fails safe in release (downgraded to a
  non-tracking refusal) and is a loud `debug_assert` in debug. The safety property
  is tested in both builds.
- Admission is generation-bound. A stale `origin` is rejected before any
  allocation, retirement or clear. A repeated terminal retirement of the same
  generation is an idempotent no-op; a stale terminal observation cannot retire a
  newer generation. Tested.
- A terminal plan retires only its own token and stores `LastKnownRuntime` with
  the adapter identity; a live plan clears the retained record. A new binding
  supersedes the previous token.
- A failed commit keeps the runtime entry and token in both adapters, so the next
  scan retries the same evidence; tests cover this in Chromium and in the WebKit
  documentation.

Residual, bounded issues:

- An empty plan checks `require_app` outside a transaction (M6-6). A competing
  writer could delete the row between the check and receipt mint. Unreachable in
  production (one primary) and harmless (no write; token for a deleted app).
- `commit_plan` and `transition` are `pub` (M6-5). The compile-time boundary
  against a future third writer is absent.
- `prune_deleted` does not clear coordinator state (M8-L8).

No discrepancy was found between persisted lifecycle state, token validity and
runtime identity for a single writer. Cross-process consistency is the M8-M3
boundary.

---

## 8. Presence and recovery audit

Every production constructor was traced.

| Presence | Constructed by | Evidence strength | VERIFIED |
|---|---|---|---|
| `NoRuntime` | `owner::inspect` only when the process list succeeded, exactly zero verified owners, zero unproven candidates, the window list was complete, and `SingletonLock` is absent, malformed-free and stale | Positive absence | Yes |
| `LiveWindow{windows}` | exactly one verified owner, complete window list, ≥1 NORMAL window of the brand attributed by `_NET_WM_PID` | Positive ownership | Yes |
| `LiveWindowless` | same, with an empty complete window list | Positive ownership | Yes |
| `Gone{clean: Some(false)}` | owner probe: lock owner verified dead (absent PID, changed start time from a verified sample, or a zombie with a readable start identity); scan: dead main, lock present or child failed | Abrupt end | Yes |
| `Gone{clean: Some(true)}` | scan only: dead main, lock absent, child not failed | Clean end | Yes; no owner-probe constructor |
| `Gone{clean: None}` | no constructor in either adapter | Unavailable evidence | Yes (grep + exhaustive tests) |
| `Uncertain{CandidateUnproven}` | ≥1 marker process whose executable cannot be read | No proof | Yes |
| `Uncertain{MultipleCandidates}` | >1 verified main | Refuse choice | Yes |
| `Uncertain{SingletonOwnerUnverified}` | live lock PID that is not a verified owner | Refuse | Yes |
| `Uncertain{EvidenceUnavailable}` | `/proc` listing failed, malformed/unreadable lock, failed X11 enumeration | Refuse | Yes |
| `Uncertain{AttributionUnavailable}` | `DISPLAY` absent | Refuse | Yes |
| `Uncertain{ConflictingIdentity}` | one PID reports two start times in one inspection, or a dead main's replacement owner appeared | Refuse | Yes |

Rules checked:

- Uncertainty never authorises spawn, adoption, token allocation or retirement.
  `uncertainty_never_records_spawns_adopts_or_allocates` and the exhaustive table
  tests cover every reason.
- Candidate selection examines all verified owners and refuses when more than one
  exists. It does not pick the lowest PID; the lower-PID preference exists only in
  `process::main_process`, which is used for diagnostics and relaunch checks, not
  for the adoption decision.
- PID reuse is handled by PID + start ticks everywhere. A recycled PID is `Dead` in
  `liveness` and cannot be adopted.
- Executable identity is `/proc/<pid>/exe` basename plus the exact
  `--user-data-dir` marker and no `--type=`. A wrapper shell is excluded; an
  unreadable executable carrying the marker is `CandidateUnproven`.
- A failed `/proc` listing and a failed window enumeration stay `Uncertain`.
  Individual unreadable `/proc` entries are skipped; the code assumes they cannot
  carry a readable marker. That is safe for same-user browser processes but is an
  assumption, not proof (LOW evidence-gap note, not a finding).
- Lock classification follows M3.1/M3.3: absent = no runtime; dead owner = abrupt
  end; reused owner = verified death; verified owner = live owner; live unverified
  = uncertain, never stale.
- Zombie handling requires a readable start identity for the lock-named PID; a
  zombie with an unreadable start time is not proof of ownership.
- Offline crash classification uses the lock as end evidence. A crash that removed
  the lock would look clean; this is the accepted M6-L1 limitation and is
  documented.
- `Gone{clean}` claims are no stronger than the evidence: `Some(true)` requires an
  absent lock and no failed child; `Some(false)` requires positive abrupt evidence;
  `None` is never constructed. VERIFIED.

Every state × presence combination is tested for validity and for the
spawn/adopt/retire prohibitions. No adapter can emit an observation its engine
cannot produce; both adapters filter locally and the coordinator filters again.
`decide_observed` is total and returns nothing for an unsupported pair.

---

## 9. Chromium and worker audit

VERIFIED from source and tests:

- Discovery checks `PATH` names then distribution paths, runs `--version` with a
  deadline, and rejects the wrong product. A recorded browser is re-verified and
  never silently replaced.
- Launch arguments are exactly the reviewed set: dedicated `--user-data-dir`, one
  `--app=<validated URL>`, `--ozone-platform=x11`, `--no-first-run`,
  `--no-default-browser-check`. No shell, no debug port, no sandbox relaxation.
- A startup probe precedes every lifecycle mutation. A second launch attempt
  probes; the worker re-checks for a profile owner immediately before spawning and
  refuses with `alive=true` instead of starting a duplicate.
- The singleton lock plus the verified main process is the per-profile guard.
  Attackable only by a same-user process that plants the exact profile marker.
- Window attribution uses `xwininfo`/`xprop`, requires `_NET_WM_PID`, NORMAL type
  and the brand class; helper windows are excluded. Native Wayland yields
  `AttributionUnavailable`; the launch is refused rather than guessed.
- `Active` requires an attributed window. `Idle` requires a live verified process
  with no window after the debounce. `Unloaded` requires a dead process with an
  absent lock and no failed child. `Crashed` requires a dead process with a
  present lock or a failed child. `Error` is used for a failed launch and for a
  timeout.
- Worker startup is idempotent and also happens on adoption and on the first scan.
  A finished thread is reaped, a closed channel detaches the worker, a failed
  dispatch detaches it, and all three clear the in-flight marker. The next tick
  starts a replacement.
- A scan is bound to one `scan_id`; only that id clears the slot. A second scan is
  refused while one is in flight. A response from a superseded dispatch cannot
  clear, overwrite or retire the current generation (tested by replay).
- Shutdown during an in-flight scan drops the host and joins the worker with a
  bound; a terminated worker is reaped and a later scan succeeds (the M7 tests use
  the test-only gate; it is `#[cfg(test)]` and absent from non-test builds).
- A delayed or superseded report is generation-filtered per target and
  scan-id-filtered for the in-flight marker.
- Browser exit and external termination are classified by liveness + lock +
  child status. No process is ever signalled by NEXUS.
- Restart adoption re-binds the verified runtime, allocates a fresh generation and
  starts the worker (the M4 defect that was fixed). No duplicate is created.
- Failure dedup is per application and title; monitor-dispatch failures also use
  an episode that a completed scan advances.

Not covered / not verifiable here:

- Brave adoption across a restart was not re-run in M8 (source path is shared).
- The scan covers at most 64 windows; a pathological tree beyond that is silently
  truncated (documented cap, M6 R2).
- A per-target scan for an adopted runtime with `main == None` performs a full owner
  inspection each second; acceptable cost, not measured in M8.

---

## 10. Chromium flakiness investigation

### 10.1 Evidence preserved

| Run | Command scope | Result |
|---|---|---|
| Full 1 | 22 tests, `--ignored --test-threads=1` | 22 passed, 0 failed, exit 0 |
| Full 2 | same | 21 passed, **1 failed**: `a_secondary_cannot_manage_the_runtime_while_the_primary_startup_is_paused` (assert at `chromium_graphical.rs:2431`: "the primary did not adopt the runtime exactly once") |
| Full 3 | same | 22 passed, 0 failed, exit 0 |
| Focus 1–3 | the four window-disappearance tests | 4/4 passed in each run |

Logs: `/tmp/m8_chromium_graphical_run{1,2,3}.log`,
`/tmp/m8_chromium_focus_run{1,2,3}.log` (not repository files).

### 10.2 The failing test

The test seeds one Chrome window, starts a primary paused between ownership and
context construction, proves a secondary cannot manage anything, releases the
primary and waits 45 s for "adopted an existing runtime".

The failing run's database log contains:

```text
INFO  primary NEXUS instance acquired
INFO  database ready schema_version=3
WARN  problem reported to the user
      title="several runtimes match this application"
      2 verified runtimes use this application's profile;
      NEXUS will not choose one, adopt it, or start a duplicate
```

No adoption occurred. `owner::inspect` had classified the profile as
`Uncertain{MultipleCandidates{count:2}}`, `decide_reconcile` wrote nothing, and
`reconcile` is a single startup pass. Nothing retries it.

### 10.3 Root cause of the transient evidence

A launch diagnostic (same launch arguments, a fresh profile) polled every 50 ms
for processes that carry the exact `--user-data-dir`, have `/proc/<pid>/exe`
basename `chrome`, and no `--type=`:

```text
MULTI 2.54 [(210901, 'chrome'), (211268, 'chrome')]
sets: {(210901,): 316, (210901, 211268): 1}
```

Chrome briefly owns two verified main processes during startup (the launched
process and a short-lived second one, consistent with the process-singleton
handshake). The window is already attributed by then, so the test reaches
reconciliation inside that window. `MultipleCandidates` is the correct
classification for what was observed; the defect is that startup reconciliation
has no retry or stability requirement.

### 10.4 Answers to the required questions

- **Exact affected tests and assertions.** M8 run 2: the M7.1 paused-primary
  adoption test, assertion `chromium_graphical.rs:2431`. M7 reported earlier
  failures in `two_applications_keep_their_storage_separate_across_restarts`,
  `a_restarted_nexus_adopts_the_running_window` and
  `a_windowless_browser_is_idle_and_a_later_kill_is_crashed`; those were
  20 s `Idle`/`Unloaded` waits. They did not recur in 3 full and 3 focused M8 runs.
- **Do the tests depend on polling, event ordering or X11 visibility?** Yes. The
  fixture polls the database every 10 ms; the production monitor scans about once
  per second; the close tests assume Chrome exits within a second of its last
  window (host-specific, documented in MEMORY); window visibility depends on
  XWayland. The paused test additionally depends on Chrome's startup transient
  being over before reconciliation.
- **Does the production monitor have the same race?** No for scanning: scans retry
  every second, and an uncertain scan produces no event. Yes for *startup
  reconciliation*: it probes once, so a transient `Uncertain` skips adoption until
  the user opens the application (M8-M1).
- **Harness timing or a lifecycle defect?** The observed failure is a harness
  timing interaction with a one-shot production startup pass. It is not a
  duplicate runtime, a false crash, or a token/lifecycle veto failure. It is still
  a real reliability gap because it leaves an otherwise healthy runtime
  unmonitored for that start.
- **Do the tests assert eventual state correctly?** Mostly. They poll to a
  deadline and report the actual state, so a wrong state is not a false pass.
  However, "close the last window ⇒ `Unloaded`" hard-codes host behaviour; a
  browser that stays alive after its last window correctly yields `Idle`, and the
  test would fail. The M7 answer ("flaky") is now explained, not dismissed.
- **Can the failure leave stale lifecycle state or identity?** No. The refusal
  writes nothing; the row stays `Active` (accurate for a live browser); no token
  is allocated; no identity is retained; the process is untouched. The user can
  open the application and adopt on that probe.

---

## 11. Superseded-report episode investigation

`confirm_monitor_success` (`chromium/mod.rs:1279-1288`) runs for every delivered
`Scanned` response, before the scan-id comparison and without the per-target
generation filter. It increments `monitor_episode[app_id]`. The counter is used
only by `report_monitor_failure`/`report_episode` for duplicate-dialog
suppression; ordinary problems use episode 0.

Traced consequences:

- **Suppress a later genuine failure?** No. A stored failure episode is never
  greater than the current episode, and suppression requires equality. An extra
  advance can only make a later report *different*, so the report is shown.
- **Reopen or advance an episode after recovery?** It advances the counter. There
  is no episode "state" to reopen; the effect is that a subsequent identical
  monitor-dispatch problem is reported rather than suppressed.
- **Duplicate or missing notifications?** At most one extra duplicate
  monitor-dispatch dialog. No notification can be lost.
- **Affect a newer scan or runtime generation?** No. The map is written after the
  report arrives and read only by the reporter. It does not touch tokens,
  runtimes, generation, lifecycle rows or timestamps.
- **Mutate anything outside dedup bookkeeping?** No. Only `monitor_episode` (and,
  through the reporter, the dialog path) is affected.

Conclusion: **VERIFIED as documented, harmless and bounded.** It cannot arrive on a
live production channel because each worker owns a private request/response pair
and `detach_worker` drops the receiver; the M7 replay is the only way to deliver
it. Severity Informational (M8-I2). Not fixed in M8.

---

## 12. WebKit audit

VERIFIED:

- One `NetworkSession` and one `WebView` per application; data, cache and cookie
  database live under the profile's `webkit/` directory with 0700 directories and
  explicit SQLite cookie persistence. Two-process restart and cross-profile
  isolation are covered by graphical tests (cookies, `localStorage`, IndexedDB,
  service worker).
- All GTK/WebKit objects are created and dropped on the GLib main context; no
  WebKit object crosses a thread.
- The runtime is created by `start_runtime` only after an accepted `Spawn`; it is
  dropped with the window. A failed synchronous build records `Error` through
  `RuntimeEnded{clean: None}` and retires the token.
- Generation and token guards (`callback_is_current`) drop callbacks from a
  replaced view or a retired token before the decision table.
- Lifecycle mapping matches the table: load success → `Active`; launch load
  failure → `Error`; live load failure → nothing (banner); web-process termination
  → `Crashed`; explicit close → `Unloading → Unloaded`; close during launch →
  `Error`.
- Recovery rebuilds the session/view and reuses the profile; Retry re-reads the
  application row, so an edited URL is honoured.
- A load failure while `Active` keeps the live view and shows the Reload banner;
  no second WebView or session is created.
- The stale-generation banner test proves a rebuilt runtime starts without the
  previous banner.
- Shutdown drops the runtime and terminates its web process.

Defects and gaps:

- **M8-H3** above: a normal window close aborts when the dashboard exists.
- **M8-L1**: a successful load does not clear the failure banner.
- The graphical suite never builds a dashboard, so every path that calls
  `refresh_dashboard` from a window callback is untested. This is why H3 survived
  the suite.
- `WebRuntime::open` is called while an immutable `registry` borrow is held in
  `start_runtime`. The code relies on WebKit delivering load signals
  asynchronously; the repro did not panic, and the unit comment documents the
  assumption. A synchronous load signal would panic. Low residual risk, recorded
  here rather than as a finding because it was not observed.

Chromium process semantics have not leaked into the WebKit model: no external
process is launched or probed, `Presence` is always `NoRuntime` for a WebKit
request, `WindowGone` is Chromium-only, and `WindowClosed` is the explicit
destroy signal. VERIFIED.

---

## 13. Cross-engine consistency

| Contract point | WebKit | Chromium | Consistent? |
|---|---|---|---|
| Decision path | `decide` → `commit_plan` → `accept`/`accept_for` | same | Yes |
| Token space | `AppContext::webkit_coordinator` | per-host coordinator | Equivalent while one engine per app; see below |
| Terminal retirement | `accept_for` with view identity | `accept_for` with PID/ticks | Yes |
| Failure evidence | `LoadFailed`, `RuntimeEnded{None}` | `LaunchFailed{alive}`, scan end | Different by capability, documented |
| Window end | `WindowClosed` → `Unloaded` | window gone but process alive → `Idle` | Different by design, documented |
| Uncertainty | `NoRuntime` only | full taxonomy | Different by capability, documented |
| Startup | window is created by user request | external runtime probed/reconciled | Different, documented |
| Shutdown | window close writes the end | NEXUS never terminates the browser | Yes |
| Error/retirement on failed commit | keeps token/runtime | keeps token/runtime | Yes |

Gaps:

- An engine change through `AppRegistry::update_app` allocates a new profile and
  leaves the old one, but does not close a live WebKit window or retire its token.
  If the engine is changed while a WebKit window is open and the application is
  then opened as Chromium, two runtimes and two coordinators can write lifecycle
  rows for one application. There is no UI path to change an existing engine
  today, so this is a registry-level architectural gap, not a reachable defect.
  Recorded for a later phase; no schema change is proposed.
- The application window is not registered with the GApplication (`app_window`
  builds without `.application(app)`), while the dashboard is. This asymmetry is
  the reason closing the dashboard can reach shutdown with tracked WebKit windows
  (M8-H1) and is itself a cross-component consistency issue.
- Chromium and WebKit use separate token spaces; the comment in `app_window`
  argues this is safe because an application has one engine. That argument holds
  only if the engine never changes under a running window.

---

## 14. Database and filesystem audit

VERIFIED:

- Schema v3: `applications.profile_id` has a foreign key (`ON DELETE RESTRICT`)
  and a unique index; `app_preferences` and `lifecycle_events` cascade on
  application delete; `profiles` is never deleted implicitly. Engine values are
  constrained in both tables.
- Migrations run one per transaction with the version bump; foreign keys are
  switched off only around the rebuild, restored even on failure, and
  `pragma_foreign_key_check` runs inside the transaction. Guards refuse orphaned
  applications (002) and duplicate profile owners (003) before changing anything.
- The v1→v3 upgrade preserves rows and history (tests).
- `commit_plan` validates and writes under `BEGIN IMMEDIATE`, checks row counts,
  and rolls back on any invalid step. Empty plans write nothing.
- Profile roots are 0700, `owner.json` and `browser.json` are 0600, written via a
  temporary file plus rename. A foreign, corrupt, reassigned or symlinked root is
  refused. `storage_path` must equal the derived path; relative, `.`/`..` and
  other-directory paths are rejected.
- Deleting an application removes its rows/history, keeps the profile directory
  and row, and keeps the Chromium browser running. Engine changes allocate a new
  profile and keep the old one.
- WAL, foreign keys per connection, 5 s busy timeout; a held write lock returns
  busy and writes nothing (test).
- No source path issues a schema-changing statement; migrations are append-only
  and embedded.

Recommendations (not changes):

- Refuse a database whose `user_version` is newer than the newest known migration
  (M8-L5).
- Check the engine subdirectory for a symlink before `create_dir_all`
  (M8-L6).
- Consider a data-directory advisory lock for the M8-M3 boundary.
- The data directory itself is created with the default umask (typically 0755),
  so database and log metadata (URLs, names) are readable by other local users.
  The profile data is protected. LOW; note only.
- Do not add a schema table for this in M9 without a design decision; none is
  required for the defects above.

---

## 15. Test-quality and validation results

### 15.1 Commands executed (M8)

All from `nexus/` unless shown, with
`CARGO_HOME=/home/derka/freebuff4/.cargo`, `CARGO_NET_OFFLINE=true`, and
`TMPDIR=<repo>/nexus/target/test-tmp` for tests.

| Command | Result |
|---|---|
| `cargo check --locked --all-targets` | exit 0 |
| `cargo build --locked` | exit 0 |
| `cargo test --locked` (debug) | **208 passed, 0 failed** (147 lib, 61 integration; graphical binaries skip) |
| `cargo test --release --locked` | **207 passed, 0 failed** (146 lib, 61 integration) |
| `cargo test --locked --test chromium_graphical -- --ignored --test-threads=1 --nocapture` ×3 | 22/22, 21/22 (one failure), 22/22 |
| Focused 4-test Chromium selection ×3 | 4/4 each |
| `DISPLAY=:0 WEBKIT_DISABLE_DMABUF_RENDERER=1 cargo test --locked --test webkit_graphical -- --ignored --test-threads=1 --nocapture` | 12 tests passed, exit 0, no panic |
| `make check` (default `PATH`) | exit 0; app + harness build/test pass; `fmt: SKIPPED`, `clippy: SKIPPED`; script syntax OK |
| `make check` with `~/.cargo/bin` on `PATH` | exit 2 at `app-fmt` (107 rustfmt hunks) |
| `cargo fmt --check` with `~/.cargo/bin` | exit 1; 107 hunks in 9 files |
| `cargo clippy --locked --all-targets --all-features -- -D warnings` | exit 101; one error, `assertions_on_constants`, `src/core/app_registry.rs:785` |
| Out-of-tree repro H1/H2/H3 | exit 134 for each, `RefCell already borrowed` |

No tool was installed. `rustfmt` 1.8.0 and `cargo-clippy` 0.1.93 already existed in
`~/.cargo/bin`; they are not on the default `PATH`, which is why plain `make check`
reports them as missing. The Makefile's message says "not installed" when it means
"not on `PATH`".

### 15.2 Why the graphical suite did not catch H1–H3

The WebKit graphical harness calls `app_window::build` and `WindowManager`
directly, but it never builds the dashboard, so `context.dashboard` is `None` and
`refresh_dashboard()` returns before borrowing the registry. The Chromium suite
never opens a WebKit window and deletes applications through the registry, not the
dialog. `close_all` has no caller in any test. There is no test of shutdown,
dashboard delete, or an application-window close with a live dashboard.

### 15.3 Test quality, by area

- **M7 two-process tests.** Genuine: separate OS processes, one private bus, real
  database, real browser, log-based assertions. They prove no secondary context,
  no row, no duplicate and ownership release. Weaknesses: assertions depend on
  log substrings; the paused-primary adoption test is timing-sensitive (M8-M1);
  there is no clean-shutdown case, which would have exposed H1/H3; a failing test
  leaves its root directory and child processes (M6-8).
- **Primary failure/retry.** Good: three failure points, ownership release, a
  subsequent primary, history unchanged.
- **Slow-start secondary.** Good, but the activation-during-pause is not asserted
  to be presented (M7.1 §9.1 correctly discloses this).
- **Chromium genuine restart.** The M5 two-process close/kill tests are strong.
  The in-process `Home::restart()` tests are weaker: the first `AppContext` stays
  alive with its own timer and worker, so two hosts can write the same rows. They
  can pass because the old host wrote the observed transition, not the new one.
  The genuine two-process tests mitigate this, but the in-process ones should not
  be cited as proof of the restarted host's behaviour.
- **Worker loss and stale result.** The unit tests are deterministic and use the
  test-only gate; good. The gate is `#[cfg(test)]`, absent from the integration
  binary and production.
- **Chromium window disappearance.** The tests use `SIGSTOP`/`XKillClient` and
  `close_and_freeze` with retries; they are instrumentation-heavy and host
  dependent. 3 focused cycles passed. The M7 failures remain a warning about the
  environment, now partly explained by M8-M1.
- **WebKit persistence/isolation/generation.** Strong: two-process restart,
  cross-profile isolation, stale-generation banner, crashed-process recovery,
  token retirement, Retry with a changed URL.
- **Coordinator transaction/receipt tests.** Strong: exhaustive tables, receipt
  mismatch, stale-token admission, idempotent retirement, failed commit, empty
  plan, held lock, competing writer.
- **Debug/release.** Headless differ by one debug-only assertion test; otherwise
  identical. Graphical suites are debug-only.
- **Test-only hooks.** `ScanTestGate` is correctly test-only. The two startup
  environment hooks are compiled into production binaries (M8-L4).

### 15.4 Missing negative tests

1. Dashboard + WebKit window close (H3), dashboard delete (H2), app shutdown with
   a tracked window (H1).
2. A WebKit load failure followed by a successful reload on the same runtime
   (M8-L1).
3. A live windowless runtime on a `Crashed` row (M8-M2).
4. Startup reconciliation with transient `MultipleCandidates` (M8-M1).
5. A newer database schema (M8-L5).
6. A symlinked engine directory (M8-L6).
7. A second primary on a different session bus (M8-M3; may be out of scope for a
   unit test).

### 15.5 Weak assertions found

- The in-process restart tests do not prove that *the restarted host* produced the
  observed transition.
- `m7_count` can count a substring written by a secondary's activation line, but
  the assertions distinguish the phrases well enough.
- `two_applications_keep_their_storage_separate_across_restarts` asserts
  `Unloaded` after a window close; on a host where Chrome stays alive this
  correctly becomes `Idle`, so the assertion encodes a host assumption.

### 15.6 Reproductions (not repository tests)

The three binaries were built against the working tree and run with
`DISPLAY=:0`, `GTK_A11Y=none`, a temp XDG tree and, for H3, WebKit dmabuf
disabled.

- **H1:** `open_count=1`; `close_all()`; panic
  `src/core/window_manager.rs:41:33 RefCell already borrowed`, then
  `thread caused non-unwinding panic. aborting.`, exit 134.
- **H2:** dashboard built; the exact response-handler body deletes the row; panic
  `src/ui/dashboard.rs:29:48 RefCell already borrowed` during
  `refresh_dashboard`, exit 134. The delete is committed before the panic.
- **H3:** a real local page reaches `Active`; `window.close()`; panic
  `src/ui/dashboard.rs:29:48 RefCell already borrowed` via `shutdown` → `note`,
  exit 134. `Unloading → Unloaded` is committed before the panic.

These are diagnostics; the fix and regression tests are M8.1 work.

---

## 16. Documentation discrepancies

| ID | Location | Claim | Actual |
|---|---|---|---|
| D1 | `docs/STATUS.md:138-139` | 200 headless (139 lib) debug, 199 release; 18 Chromium graphical tests | 208 (147 lib) debug, 207 release; 22 Chromium tests |
| D2 | `docs/STATUS.md:189-191` | "Hard-killing NEXUS leaves a row saying Active; the next open records Crashed → Recovering rather than reconciling at startup"; an Idle row "is reconciled on open" | Startup reconciliation exists (`AppContext::build` → `ChromiumHost::reconcile`) and handles both claims; the M5/M7 reports describe it. The blocker text is stale. |
| D3 | `empty_state.rs:10`, `dashboard.rs:83` | "Phase 1 stores the entry and opens a native placeholder window" | The entry opens a real WebKit or Chromium runtime. User-facing stale text. |
| D4 | `DATABASE.md:85` | "append `003_*.sql` and a new entry" | 003 exists; the next is 004. |
| D5 | `MEMORY.md` "Two empty scans (≈2 s) are required before Idle" | implies consecutive empty scans | A successful scan does not reset the counter, so they need only be two of the last scans (M8-L2). |
| D6 | `LIFECYCLE.md` monitor/worker and startup claims | consistent with source | VERIFIED, except that it does not state the one-shot reconcile exposure (M8-M1) or the adopted-windowless timeout (M8-M2). |
| D7 | `ARCHITECTURE.md` "one process, one GLib main loop, one SQLite file" | true for one primary | Does not state the per-session-bus boundary (M8-M3). |
| D8 | `M7_FINAL_VERIFICATION_REPORT.md` §8 | "`cargo fmt --check` did not run: rustfmt is not on PATH" | Correct at the time; rustfmt exists in `~/.cargo/bin`, so formatting was never verified and now fails (M8-L3). The M8 report supersedes this evidence, not the M7 facts. |

No existing document was edited. Recommended corrections are listed above; do
them in a docs-only change after M8.1.

---

## 17. Operational limitations

**Architecture vs host.** Attributable Chromium windows require X11/XWayland;
native Wayland has no `DISPLAY` and is refused (`AttributionUnavailable`) rather
than guessed. This is a host capability, not a lifecycle guarantee. On a native
Wayland session Chromium applications cannot run through NEXUS.

**Chrome/Brave.** Both are installed here. Brave is not in `PATH`; its wrapper
(`/usr/bin/brave-browser`) stays alive and is excluded by `/proc/<pid>/exe`.
Brave's wrapper masks child exit status, so lock evidence is the primary end
signal. Chrome on this host exits about one second after its last window, which is
why the idle tests freeze it.

**WebKitGTK.** 2.52.6. GlobalProcessSingleton names appear on shutdown
(`GLib-GIO-WARNING: Error releasing name ... connection is closed`); harmless.
No DMA-BUF issues when `WEBKIT_DISABLE_DMABUF_RENDERER=1` is set for tests. A
secondary GApplication warns about a missing activate handler (M8-I1).

**Resource use.** There is no RAM-saving guarantee. Phase 0.5 remains REDESIGN and
the Phase 2B numbers are not a comparison. No measurement was repeated in M8.

**Process ownership when NEXUS is not running.** An external browser outlives
NEXUS. On the next start the lock and `/proc` evidence decide adopt / Unloaded /
Crashed. A clean exit that removed the lock is indistinguishable from a removed
lock after a crash (accepted M6-L1). Embedded WebKit runtimes never outlive the
process.

**Multi-instance.** One primary per session bus. Different buses produce
independent primaries with no shared lock (M8-M3). The database is not the
ownership mechanism.

**Test environment vs production.** Graphical tests build `AppContext` directly,
never the dashboard, and use private buses and temp XDG trees. They therefore
miss the UI re-entrancy defects H1–H3 and the shutdown path. A `/tmp` tmpfs of
2 GB is too small for Chrome/WebKit profiles; test `TMPDIR` must be on the project
filesystem.

**Host state.** `/` was 94 % full during this audit. Chrome profiles, test roots
and build output all compete for that space. One `/tmp` exhaustion occurred and
was resolved by removing the audit's own build directory, not user files.

---

## 18. Recommended remediation order

1. **M8-H3 (window close).** Bind the `commit_plan` result before matching, so the
   registry guard is dropped before `note()`/`refresh_dashboard()`. Add a WebKit
   graphical test that closes an `Active` window while a dashboard exists.
2. **M8-H2 (delete).** Bind `delete_app`'s result before the match, or defer the
   refresh to the next main-context iteration. Add a test that drives the dialog's
   delete response with a dashboard present. Fix the same pattern anywhere else a
   `borrow_mut()` match arm re-enters the registry.
3. **M8-H1 (shutdown).** Drain the window map into a `Vec` first, drop the guard,
   then close each window. Add a shutdown test with a tracked WebKit window.
4. **Regression structure.** The three tests must not rely on `catch_unwind`
   around a GTK callback: a panic there aborts. Assert the observable result
   (window closes, row recorded, process still alive) instead.
5. **M8-M1.** Retry or stabilise startup reconciliation while the probe is
   `Uncertain`, and make the paused-primary test assert adoption within a stable
   window. Re-run the Chromium suite at least three times and record every run.
6. **M8-M2.** Use `Phase::Idle` for an adopted windowless runtime, or exempt
   adopted runtimes from `STARTUP_TIMEOUT`; add a unit test for
   `Crashed + LiveWindowless` plus the 15 s policy.
7. **Docs and gates (after code).** Correct D1–D5, run `cargo fmt` as a separate
   formatting-only change, resolve or allow the clippy constant assertion, and
   make `make check` report "not on PATH" rather than "not installed". Do not mix
   these with the defect fixes.
8. **Design decisions, not code now.** Decide the single-instance boundary
   (document or add a data-directory lock), the newer-schema refusal, the
   engine-change-with-open-window rule, and whether the profile engine subdirectory
   should be symlink-checked. No schema change is required for H1–H3.

---

## 19. Explicit recommendation for the next phase

Do **not** start M9 capability work.

Run a short **M8.1 remediation phase** for M8-H1, M8-H2 and M8-H3, with the three
regression tests above, then repeat the debug/release headless suites, both
graphical suites (at least three Chromium runs, all recorded), `cargo check`,
`cargo build`, and a formatting/lint decision. Treat M8-M1 and M8-M2 as part of
that phase if its scope allows, because both can leave a live runtime unmonitored;
if they are deferred, document the workaround (open the application again) and the
15 s behaviour explicitly.

After M8.1, re-audit the integrated system at the same depth, especially the UI
callback paths that this audit could only reach through an out-of-tree harness.
Then decide between M9 capability work and a smaller reliability phase for the
Medium items.

The lifecycle core does not need redesign. The defects are narrow, local, and
share one cause: no borrow-discipline rule for callbacks that commit a plan and
then refresh the dashboard. Fixing that class, not each symptom in isolation, is
the right next step.
