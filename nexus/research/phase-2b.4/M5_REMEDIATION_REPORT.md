# NEXUS Phase 2B.4 / M5 — Runtime Recovery and Lifecycle Remediation

Date: 2026-12-11. Scope: bounded remediation of the M4 findings C1, C3, C4 and C2,
plus canonical documentation reconciliation. No commits, no pushes, no schema or
dependency changes.

---

## 1. Executive verdict

**PASS.** All four entry blockers are closed:

| Finding | M4 severity | Outcome | Regression evidence |
|---|---|---|---|
| C1 — adopted runtime never monitored after a restart | High | Fixed | `a_genuine_restart_adopts_and_monitors_a_clean_close`, `..._an_external_kill` |
| C3 — crash while NEXUS was offline recorded as clean `Unloaded` | Medium | Fixed | `a_crash_while_nexus_is_offline_is_recorded_as_crashed`, `a_clean_exit_while_nexus_is_offline_is_recorded_as_unloaded`, new `owner` fixtures |
| C4 — `Installed + LiveWindowless` tracked with no legal recovery | Medium | Fixed by refusing tracking | `core::coordinator` table tests |
| C2 — WebKit load failure while `Active` hid the live view behind an inert Retry | Medium | Fixed with a Reload banner on the same runtime | `a_main_frame_failure_on_a_live_runtime_keeps_the_view_and_recovers` |

The M3 guarantees were not weakened: the coordinator still owns every lifecycle
write, plans are committed atomically, tokens are generation-bound, `Uncertain`
still allocates/retires nothing, and no browser process is ever terminated by
NEXUS. The C1 regression uses two real OS processes, not a second `AppContext`
inside the original process, and proves that only the restarted process writes
the end state.

Validation: **191** headless debug tests and **190** release tests pass, **17**
Chromium graphical and **11** WebKit graphical tests pass, and
`cargo check --locked --all-targets`, `cargo build --locked`, `make check` all
succeed. `fmt` and `clippy` were not run because they are not installed.

---

## 2. Baseline Git state

Recorded before any edit:

- Branch: `feat/phase-1-foundation`
- HEAD: `263a7e8cd44f26f1ae7a1367f7ea69d518321545`
- Staged: none.
- Unstaged (pre-existing M0–M3.4): `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md`,
  `nexus/src/application.rs`, `nexus/src/chromium/mod.rs`,
  `nexus/src/chromium/process.rs`, `nexus/src/core/app_registry.rs`,
  `nexus/src/core/mod.rs`, `nexus/src/database/repositories.rs`,
  `nexus/src/error.rs`, `nexus/src/ui/app_window.rs`,
  `nexus/tests/chromium_graphical.rs`, `nexus/tests/registry_tests.rs`,
  `nexus/tests/webkit_graphical.rs`.
- Untracked (pre-existing): the M0–M4 reports, `nexus/src/chromium/owner.rs`,
  `nexus/src/core/coordinator.rs`.

No pre-existing change was reverted, overwritten or staged. The tree was not
clean before M5 and is not expected to be clean after it.

---

## 3. C1 — root cause and fix

### 3.1 Confirmed cause

The M4 analysis was verified in source before editing:

- `ChromiumHost::bind` inserted the runtime and started the monitor timer only
  (old `src/chromium/mod.rs:1243`, `:1293`). It never started the worker thread.
- The only worker startup was in `open` (`:704`), and `open` returns early for an
  application already present in `runtimes` (`:660-663`). A restart path never
  reaches it.
- `request_scan` called `send` (`:921`) every second and discarded the `Err` with
  `is_ok()` (`:1029-1055`). `in_flight` stayed false, so the monitor retried
  forever without ever doing work.

The runtime was therefore adopted correctly (identity, token, history) but never
observed again in that process.

### 3.2 Fix

`src/chromium/mod.rs`:

- `ensure_worker` (line 913) now returns `bool`; it is idempotent and reports a
  thread-creation failure instead of logging it invisibly.
- `bind` (line 1305) calls `ensure_worker()` after inserting the adopted runtime
  (line 1362). If the thread cannot start, the user gets an explicit
  “Monitoring unavailable” problem; the runtime is not silently presented as
  monitored.
- `send` (line 938) detaches a dead worker's channel and returns a specific
  `ChromiumError` (“the Chromium worker stopped; the request was not executed”)
  so the next `ensure_worker` can create a replacement.
- `request_scan` (line 1055) calls `ensure_worker()` before dispatch and matches
  the dispatch result. A failure is logged and reported once per failure episode
  (`report_monitor_failure`, line 1111), not discarded. A successful scan resets
  the suppression flag.
- The monitor timer is still the bounded recovery path: it retries every tick and
  succeeds once a worker exists.

No Tokio, no async runtime, no extra thread per runtime (one worker per host,
unchanged), no GTK access off the main context, and no browser termination.

### 3.3 Requirements check

1. Every bound runtime that needs monitoring has a worker before scans are issued
   — `bind` starts it; `request_scan` is the fallback.
2. Idempotent — `ensure_worker` returns early when `requests` is `Some`.
3. Failed startup is visible — reported, never counted as a successful scan.
4. Dispatch failures are not silent — logged and reported.
5. Bounded recovery — worker is re-created on the next tick after a dead channel.
6. Lifecycle — one worker belongs to the host; dropping the host drops the
   sender and ends the thread.
7–10. GLib ownership, no new runtime, no process termination, and
   profile/PID/start-time/singleton rules are unchanged.

---

## 4. Genuine process-restart test architecture and evidence

### 4.1 Why the old test could not detect C1

`Home::restart()` builds a second `AppContext` while the first is still alive
(`tests/chromium_graphical.rs:217`). The first host still owns a worker and its
monitor performs the scan that records `Unloaded`. Any test that keeps the
original context alive can pass with the C1 bug present.

### 4.2 Fixture

The custom test harness now recognizes `NEXUS_M5_HELPER` before its normal
`--ignored` handling (`tests/chromium_graphical.rs`, `main`). It runs one of two
roles in a **separate OS process**:

- `launch` (`m5_launch_host`): opens an isolated data directory, creates the
  application, records Chrome, calls `ChromiumHost::open`, waits for `Active`,
  writes the application id, browser PID, window id, helper PID and profile
  directory, then calls `exit(0)`. The browser is not signalled.
- `observe` (`m5_observe_host`): builds a fresh `AppContext` over the same data
  directory (which runs startup reconciliation in this new process), waits for
  adoption when requested, writes a `.ready` file, then pumps until the expected
  state and writes the result, history and token generation.

Coordination is by files in the isolated directory; the parent waits for A's exit
status, asserts `!pid_exists(A)`, then starts B and asserts `B.pid != A.pid`.

### 4.3 Scenarios

| Test | Sequence | Assertion |
|---|---|---|
| `a_genuine_restart_adopts_and_monitors_a_clean_close` | A launches, exits; B adopts (main PID preserved); parent sends `WM_DELETE_WINDOW` | B alone records `Unloaded`; one browser process throughout |
| `a_genuine_restart_adopts_and_monitors_an_external_kill` | Same, parent sends `SIGKILL` | B alone records `Crashed`; runtime released |
| `a_crash_while_nexus_is_offline_is_recorded_as_crashed` | A launches, exits; parent kills the browser; lock remains; B starts | B's startup reconciliation writes `Crashed` (C3) |
| `a_clean_exit_while_nexus_is_offline_is_recorded_as_unloaded` | A launches, exits; parent closes the window; browser exits and removes the lock; B starts | B writes `Unloaded`, no `Crashed` (C3) |

Because A has exited before the stimulus and B is the only NEXUS process, a state
change can only come from B's worker and monitor. The tests do not merely observe
that a timer exists.

The clean-close test fails on the pre-fix code: B adopts and writes `.ready`
(tracking exists), but after the close no scan runs, so the expected `Unloaded`
never arrives and the test times out. That is the original C1 failure.

Limitations of the fixture: it uses Chrome only (not Brave), one application, and
the test HTTP server lives in the parent process. Brave's wrapper identity is
already covered separately and is not part of C1.

---

## 5. C3 — clean close versus crash across a restart

### 5.1 Evidence precedence implemented

`src/chromium/owner.rs` now maps the singleton-lock classification into the
presence the coordinator receives when no owner process is verified:

| Lock state | Presence | Meaning |
|---|---|---|
| `Absent` | `NoRuntime` | established absence; a normal Chromium exit removed the lock |
| `DeadOwner { pid }` (PID absent) | `Gone { clean: Some(false) }` | the runtime ended and left its lock behind: abrupt |
| `ReusedOwner { pid }` (start time differs from the verified sample) | `Gone { clean: Some(false) }` | original owner verified dead; PID reused |
| `Malformed` / `Unreadable` / `UnverifiedOwner` | `Uncertain` | no launch, adoption, token or retirement |
| zombie with readable start time | `DeadOwner` | owns nothing; dead only with a verifiable identity link |
| zombie without readable start time | `Unreadable` | not proof of prior ownership |

Only a missing lock is a clean end. `Inspection::launch_allowed`
(`owner.rs:242`) accepts `NoRuntime` or an abrupt `Gone` with a stale lock, so
legitimate relaunch after a crash is unchanged; it is a helper used by tests, not
a production decision path.

The zombie arm (`owner.rs:435`) now compares a recorded sample when one exists: a
different start time on the same PID is `ReusedOwner`, not `DeadOwner`. If the
start time cannot be read, the zombie is `Unreadable`, which the probe reports as
`Uncertain`. This keeps the M3.3 rule that an unverified zombie is not proof of
prior ownership while preserving the real SIGKILL case (same PID and start time).

### 5.2 Coordinator consequence

The table already had `Gone { clean: Some(false) }` rows; they are now reachable
from production:

- `Active + Gone(false)` → `Crashed` (`UNEXPECTED_END`), no launch.
- `Idle + Gone(false)` → `Crashed → Recovering`.
- Startup reconciliation truncates the spawn tail, so the offline crash records
  `Crashed` and does not start a browser.
- `Gone { clean: None }` remains a coordinator-only value; malformed evidence is
  `Uncertain`, not “unknown end”, and reconciliation writes nothing.

The mission's distinction is preserved: clean shutdown (`Absent`), verified
unexpected termination (`DeadOwner`/`ReusedOwner`), verified absence with no
adequate history (`NoRuntime`; the durable row supplies the claim), and uncertain
evidence (`Uncertain`).

### 5.3 Fixtures added

`src/chromium/owner.rs` tests:

- `fixture_1_absent_lock_owner_is_verified_dead_and_launch_is_allowed` — now
  expects `Gone(false)`.
- `fixture_3_dead_owner_with_a_recorded_sample_stays_stale` — `Gone(false)`.
- `a_zombie_lock_owner_is_verified_dead_and_never_blocks_recovery` — `Gone(false)`.
- `a_zombie_without_a_readable_start_time_is_not_proof_of_ownership` — new:
  `Unreadable`/`Uncertain`.
- `a_zombie_linked_to_a_verified_sample_is_verified_death` — new.
- `fixture_4_pid_reuse_after_a_verified_sample_is_verified_death` — `Gone(false)`.
- `fixture_7_pid_reused_by_another_executable_never_adopts_it` — `Gone(false)`.
- `fixture_8_inaccessible_proc_evidence_is_uncertain` — unchanged.
- `fixture_10_malformed_lock_evidence_refuses_every_action` — unchanged.

### 5.4 Limitation

Process identity (PID + start ticks) is not persisted across restarts, so a
restarted NEXUS cannot compare the lock owner against a previously persisted
identity. The lock inside the application's dedicated profile plus the durable row
that claims a runtime is the available end evidence. A crash that also removed the
lock would be indistinguishable from a clean exit; Chromium does not normally do
that. No schema change was made or needed.

---

## 6. C4 — `Installed + LiveWindowless` policy

Decision: **do not track**. `Installed` means NEXUS has made no lifecycle claim
for the runtime. Because the table also refuses `Installed + LiveWindow`
(`RUNTIME_NOT_ADOPTED`), a token allocated for the windowless process could never
be used once its window appeared; the row would stay `Installed` for the life of
the browser. Refusing is the only outcome that does not leave an unusable
generation.

Implementation: `src/core/coordinator.rs:631` changes the `Installed` +
`LiveWindowless` arm from `refused_tracking(Vec::new(), ...)` to `refused(...)`.
The problem is reported once; the process is left untouched and is not duplicated.
`Unloaded`/`Error` + `LiveWindowless` still track and re-bind through §5.5, which
is the path that has a legal transition when the window appears.

Coordinator tests assert both halves: windowless is `Intent::None` with
`WINDOWLESS_RUNTIME`, and the subsequently visible window is `Intent::None` with
`RUNTIME_NOT_ADOPTED`. This matches WebKit semantics, where there is no external
runtime to track at all. The additive amendment in
`PHASE2B_4_ARCHITECTURE_AUDIT.md` (Addendum M5 §A) records the change; the
historical M3.1/M3.3 reports are not rewritten.

---

## 7. C2 — WebKit main-frame failure while `Active`

Policy: a navigation failure is not runtime destruction.

- `ui/app_window.rs:463` still routes every `LoadFailed` through the coordinator.
  The table records nothing for `Active + LoadFailed`, so the row stays `Active`
  and the token stays current.
- If the runtime is still live (`surface.token` is `Some`, line 515), the UI does
  **not** switch to the status page. It reveals an `adw::Banner` above the
  existing view (line 125/518) with a `Reload` button. The view is never hidden.
- The banner action (line 234) re-reads the registered URL and calls
  `WebRuntime::load` on the **same** runtime. It does not build a `WebView`, a
  session or a generation.
- The status page with Retry remains for failures that retired the token: the
  initial `Launching → Error` path (`a_network_failure...` still passes).
- Generation and token checks before `handle_event` are unchanged, so a stale
  callback cannot mutate a newer runtime.

The hidden banner is only cleared by the Reload action. WebKit emits a
load-finished for its own failure page after `LoadFailed`, so hiding on
`LoadStarted`/`Loaded` would drop the notice immediately; this was observed while
implementing the test and is documented in a source comment.

Graphical coverage (`tests/webkit_graphical.rs:1144`) loads a good page, waits
for `Active`, navigates the main frame to `http://nexus.invalid/`, then asserts:

- the banner is revealed and the stack still shows `browser`;
- the row is still `Active`, the token generation is unchanged, and there is
  exactly one `WebView`;
- clicking Reload returns to the registered page on the same token;
- history contains no `crashed` or `error`.

---

## 8. Invariant preservation review

| Invariant | Status | Evidence |
|---|---|---|
| Coordinator owns lifecycle decisions | Preserved | No new `AppRegistry::transition` call in production; all changes route through `decide`/`commit_plan`/`accept` |
| Atomic plans; reads under the transaction lock | Preserved | `commit_plan` untouched; C4 changes only the pure table |
| Failed commit allocates/retires nothing | Preserved | `record_observation` still returns on commit error |
| Empty plans read-only | Preserved | No change to `steps_of`/`Persist` |
| Spawn/Track allocate one generation after commit + receipt | Preserved | `bind` still receives the accepted token; no allocation added |
| Non-tracking refusal allocates no generation | Strengthened | `Installed + LiveWindowless` is now a non-tracking refusal |
| Uncertain allocates/retires nothing | Preserved | `Uncertain` arms untouched; zombie/read failures still `Uncertain` |
| Idle does not retire | Preserved | No `Idle` decision changed |
| Terminal retirement bound to origin generation | Preserved | `accept_for`/`observe` generation checks untouched |
| Stale generation cannot mutate newer | Preserved | Generation checks in `apply_scan_observation`, `apply_launch`, WebKit callbacks unchanged |
| Terminal Error retains `LastKnownRuntime` | Preserved | No change to `fail`/`accept_for` |
| Persistence failure retains token/entry | Preserved | Commit-error branches unchanged |
| Incomplete probe never `NoRuntime` | Preserved | `/proc` failure, unproven candidate, failed X11 and malformed lock still `Uncertain`; only a completed probe with no owner and an absent lock is `NoRuntime` |
| No uncertain owner treated as stale lock | Preserved | `UnverifiedOwner` → `Uncertain` |
| Arbitrary zombie never authorizes stale recovery | Strengthened | Unreadable-start-time zombie → `Unreadable` |
| X11 failure not an empty enumeration | Preserved | `window_evidence`/`classify_scan` untouched |
| Foreign processes never adopted | Preserved | Profile marker + executable + PID/start-time rules untouched |
| PID reuse ruled out | Preserved | Start ticks still compared; new `ReusedOwner` end evidence |
| Engine separation | Preserved | Engine filter and `observation_is_supported` untouched |
| M3.1 WebKit embedded-window contract | Preserved | No change to presence/token model; only UI presentation on a non-transition |

No browser process is signalled anywhere in production code. The test fixture uses
`kill` only as external stimulus.

---

## 9. Test and validation results

Environment: `CARGO_HOME=/home/derka/freebuff4/.cargo`,
`CARGO_NET_OFFLINE=true`; commands from `nexus/` unless noted. Display `:0`
(XWayland), WebKitGTK 2.52.6, Chrome 158.0.8127.107.

| Check | Result |
|---|---|
| `cargo test --locked` (debug) | **PASS** — **191** tests: 130 lib + 61 integration (8 chromium, 17 database, 8 lifecycle, 5 profile, 15 registry, 8 webkit) + 0 doc |
| `cargo test --locked --release` | **PASS** — **190** tests: 129 lib + 61 integration + 0 doc |
| `cargo check --locked --all-targets` | **PASS**, no warnings |
| `cargo build --locked` | **PASS** |
| `make check` (repo root) | **PASS**, exit 0; `fmt: SKIPPED (rustfmt is not installed)`, `clippy: SKIPPED`, `lint: python and bash syntax OK`; Phase 0.5 harness build/tests also ran |
| Chromium graphical (`--ignored --test-threads=1`) | **PASS** — **17/17**, including the four new restart/offline tests |
| WebKit graphical (`--ignored --test-threads=1`) | **PASS** — **11/11**, including the new live-load-failure test |

New tests added: 2 `owner` unit tests (128 → 130 lib tests), 4 process-restart
tests, 1 WebKit graphical test. The counts above are the observed totals, not
estimates.

`fmt`/`clippy` could not be run because the tools are not installed; the mission
forbids installing them. Formatting was kept consistent by hand.

After the suites, no `/tmp/nexus-2b*`, test Chromium or `WebKitWebProcess` process
was left running (checked with `ps`).

---

## 10. Deviations, limitations and unverified behavior

1. **UI addition for C2.** One `adw::Banner` was added to the WebKit window. This
   is the smallest non-blocking feedback mechanism available; hiding the live
   view was the defect. No redesign, no new dependency.
2. **Banner dismissal.** The banner is cleared by its Reload action, not by an
   arbitrary successful navigation. WebKit emits a load-finished for its own
   failure page, so event-based clearing removed the notice immediately
   (observed). A successful later navigation leaves the banner until Reload; this
   is a minor UX limitation, not a lifecycle issue.
3. **C3 historical identity.** Process identity is not persisted across restarts.
   A crash that also deleted the singleton lock would look clean. This is stated
   in the docs and is the reason no more precise claim is made.
4. **C1 recovery of a dead worker thread.** The monitor retries `ensure_worker`
   every tick and reports the failure once. It does not re-dispatch a request that
   was lost while the worker was dead; the next scheduled scan covers that. Probe
   and launch requests return their error to the caller.
5. **Restart fixture scope.** The genuine-restart tests use Chrome, one app and
   the parent's HTTP server. Brave adoption, multi-app restart and release-mode
   graphical runs were not exercised.
6. **`launch_allowed` semantics.** The test-only helper now treats
   `Gone { clean: Some(false) }` with a stale lock as launchable, matching the
   coordinator's relaunch behavior. Production launch permission is decided by the
   table, as before.
7. **Historical reports.** M3.1 and M3.3 were not edited. Their outdated claims
   are superseded by the Addendum M5 in
   `PHASE2B_4_ARCHITECTURE_AUDIT.md` and by this report (M4's DOC-8).

---

## 11. Documentation changes

| File | Change |
|---|---|
| `nexus/docs/LIFECYCLE.md` | Corrected the Active/Idle reopen row; added coordinator/evidence section (`Uncertain`, `Gone` clean/abrupt/unknown, zombie and lock precedence, generation-bound retirement, `LastKnownRuntime`); corrected startup-recovery text; documented adoption monitoring, the `Installed + LiveWindowless` refusal and the WebKit `Active` load-failure banner; removed the false “no `Idle`” sentence |
| `docs/STATUS.md` | Added the Phase 2B.4 M0–M5 entry with M5 changes and current test counts; updated “In progress” and “Next steps” |
| `docs/MEMORY.md` | Replaced “the UI maps them to lifecycle rows” with the coordinator boundary; added the Phase 2B.4 token/evidence/adoption rules |
| `nexus/docs/ARCHITECTURE.md` | `app_window` now presents evidence to the coordinator; documented the `Active` load-failure banner and `commit_plan` boundary |
| `nexus/src/core/coordinator.rs` | Removed the stale “Nothing in the application calls this module yet” module comment |
| `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md` | Appended **Addendum M5** (additive): the amended `Installed + LiveWindowless` row, Chromium end-evidence mapping, adoption worker rule, WebKit `Active` failure policy, and a restatement of coordinator authority. No prior text was rewritten |
| `nexus/research/phase-2b.4/M5_REMEDIATION_REPORT.md` | This report (new) |

`docs/LIFECYCLE.md` now describes Chromium `Idle`, genuine startup adoption,
`Uncertain`, `Gone` and end evidence, generation-bound terminal retirement,
`LastKnownRuntime`, engine filtering, WebKit's embedded-window/`WindowClosed`
model, coordinator ownership and the `Installed + LiveWindowless` policy.

---

## 12. Remaining findings and risks

Carried from M4, not fixed in M5 (none is a C1–C4 regression):

| ID | Sev. | Finding | Status |
|---|---|---|---|
| C5 | Low | A tracked runtime whose identity died while a different verified owner holds the profile is `Uncertain { ConflictingIdentity }` and stays `Active` with only a debug log | Open; should surface once per reason |
| C6 | Low | `launch()` re-checks profile candidates but not the singleton lock before spawning | Open; Chromium's singleton normally absorbs the race |
| W2 | Low | Deleting a WebKit app while its window is open leaves the current token until process exit | Open; needs a deletion hook |
| W3 | Low | `Surface.profile` is stale if an app's engine/profile is edited while open | Open |
| W4 | Low | A DB failure exactly on WebKit window close can leave `Active` with no runtime | Open; next open repairs |
| A1 | Medium | `AppRegistry::commit_plan`/`transition` are public and could be called by a future adapter | Open; type-system boundary deferred |
| A2 | Low | No advisory lock prevents two NEXUS processes on one data directory | Open; relies on GApplication single-instance |
| A3–A5 | Low | Empty-plan delete race, post-commit `accept` failure, retained terminal tokens | Open, bounded |
| R1/R2 | Medium/Low | Full X11 tree walk per scan; 64-window cap | Unchanged; no measurement |
| R4 | Medium | The old wasted monitor work on an unmonitored adoption is gone with C1 | Resolved by C1 |

Verification gaps remaining: release-mode graphical suites, Brave adoption across
restart, native Wayland refusal (fixture-only), multi-process NEXUS, and
`fmt`/`clippy`. The process-restart fixtures are debug builds.

---

## 13. Final Git state

Same branch and HEAD as §2: `feat/phase-1-foundation`,
`263a7e8cd44f26f1ae7a1367f7ea69d518321545`. Nothing staged; no commit, amend,
rebase, reset, stash, push or branch change.

| Kind | Files |
|---|---|
| New (M5) | `nexus/research/phase-2b.4/M5_REMEDIATION_REPORT.md` |
| Modified by M5 | `nexus/src/chromium/mod.rs`, `nexus/src/chromium/owner.rs` (untracked file, edited), `nexus/src/core/coordinator.rs` (untracked file, edited), `nexus/src/ui/app_window.rs`, `nexus/tests/chromium_graphical.rs`, `nexus/tests/webkit_graphical.rs`, `nexus/docs/LIFECYCLE.md`, `nexus/docs/ARCHITECTURE.md`, `docs/STATUS.md`, `docs/MEMORY.md`, `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md` |
| Pre-existing unstaged/untracked | All M0–M3.4 source and report changes listed in §2 |

`nexus/src/chromium/owner.rs` and `nexus/src/core/coordinator.rs` were already
untracked before M5; they remain untracked and are part of the M0–M3.4 work plus
the M5 edits.

---

## 14. Recommendation for the next phase

M5 is complete and stops here: no M6 implementation, no commits, no pushes.

Recommended next work, in order:

1. Review and commit Phase 2B.4 in small atomic commits (the phase rule forbade
   committing during the work); keep the M5 report and the Addendum M5 with the
   code changes.
2. Run the graphical suites in release mode once, to close the remaining
   validation gap.
3. Before any new capability, decide the low-severity follow-ups that affect
   observability and the writer boundary: C5 (report conflicting-identity scans),
   C6 (re-probe the lock in the launch worker), A1 (restrict the public registry
   write helpers) and a deletion hook for W2/A5.
4. Only then consider M6 capabilities. Scheduler/automatic unload, resource
   policy, native-Wayland Chromium, permission/download UI, profile
   deletion/backup/migration and cross-engine data transfer remain explicitly out
   of scope until separately authorised.
