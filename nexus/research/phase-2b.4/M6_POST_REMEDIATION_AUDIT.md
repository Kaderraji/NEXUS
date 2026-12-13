# NEXUS Phase 2B.4 / M6 — Post-Remediation Integration Audit

Date: 2026-12-11. Read-only audit. No production, test, schema, dependency or
documentation change was made; the only new file is this report.

---

## 1. Executive verdict

**CONDITIONAL.** The four M5 remediations are implemented as reported and the
regression tests genuinely exercise the original failure. No ownership,
token-identity or data-loss defect was introduced.

One bounded cross-component defect prevents an unconditional PASS: NEXUS builds
its application context (and runs Chromium startup reconciliation) **before** the
GApplication single-instance registration in `app.run()`
(`src/application.rs:160`, `:163`, `:186`). A second NEXUS process can therefore
open the same database, reconcile and monitor the same browser, and write
lifecycle rows before it discovers the primary instance and exits. SQLite
serializes the writes but does not provide runtime ownership across processes.
This is a pre-existing gap (M4 A2), made more active by M5's adoption monitoring;
it is bounded but should be fixed before new capability work.

Two lower-severity issues were also confirmed by source: an in-flight worker
death leaves `in_flight` permanently set (the monitor then never retries), and the
new WebKit failure banner is not cleared when a crashed runtime is rebuilt.
Neither is a lifecycle-authority failure.

The M5 verdict stands for its own scope: C1, C3, C4 and C2 are closed. The M6
condition is about cross-process startup ordering and two bounded robustness
issues, not about the correctness of the four remediations.

---

## 2. Baseline Git state

Recorded before inspection:

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged | none |
| Unstaged | `docs/STATUS.md`, `nexus/docs/ARCHITECTURE.md`, `nexus/docs/LIFECYCLE.md`, `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md`, `nexus/src/application.rs`, `nexus/src/chromium/mod.rs`, `nexus/src/chromium/process.rs`, `nexus/src/core/app_registry.rs`, `nexus/src/core/mod.rs`, `nexus/src/database/repositories.rs`, `nexus/src/error.rs`, `nexus/src/ui/app_window.rs`, `nexus/tests/chromium_graphical.rs`, `nexus/tests/registry_tests.rs`, `nexus/tests/webkit_graphical.rs` |
| Untracked | M0–M3.4 reports, `M5_REMEDIATION_REPORT.md`, `nexus/src/chromium/owner.rs`, `nexus/src/core/coordinator.rs` |

This is exactly the final state reported by M5 §13. No file differs from the M5
baseline, and no pre-existing change is attributed to M6. The tree was not clean
before M6 and is not expected to be clean after it.

---

## 3. Source and document inventory

Read in full or in the relevant sections:

- `research/phase-2b.4/M4_ARCHITECTURE_AUDIT.md`
- `research/phase-2b.4/M5_REMEDIATION_REPORT.md`
- `research/phase-2b.4/M3_ARCHITECTURE_AUDIT.md`, `M3_1_CONTRACT_AMENDMENT.md`,
  `M3_2_EXECUTION_REPORT.md`, `M3_3_EXECUTION_REPORT.md`,
  `M3_4_EXECUTION_REPORT.md`
- `research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md` (§8.4, §8.13 and the M5
  Addendum)
- `nexus/docs/LIFECYCLE.md`, `nexus/docs/ARCHITECTURE.md`
- `docs/STATUS.md`, `docs/MEMORY.md`

Inspected in source:

- `nexus/src/chromium/mod.rs`, `owner.rs`, `process.rs`, `x11.rs`, `profile.rs`
- `nexus/src/core/coordinator.rs`, `app_registry.rs`, `window_manager.rs`
- `nexus/src/application.rs`, `src/main.rs`, `src/database/connection.rs`
- `nexus/src/ui/app_window.rs`, `ui/launch.rs`, `ui/dashboard.rs`
- `nexus/src/webkit.rs`
- `nexus/tests/chromium_graphical.rs`, `tests/webkit_graphical.rs`,
  `tests/lifecycle_tests.rs`, `tests/registry_tests.rs`

All referenced documents were available. No reconstruction was necessary.

---

## 4. M5 remediation verification — C1

### 4.1 Code path

Binding and adoption:

- `ChromiumHost::bind` (`src/chromium/mod.rs:1305`) inserts the adopted
  `Runtime`, then calls `ensure_worker()` (`:1359`) and `ensure_monitor()`
  (`:1367`). A worker-start failure is reported as “Monitoring unavailable”; it
  is not counted as a successful scan.
- `ensure_worker` (`:913`) returns early when `requests` is `Some`, so repeated
  bind/open/reconcile calls cannot create a second worker. There is one worker
  per host, not per runtime.
- `request_scan` (`:1055`) calls `ensure_worker()` before dispatch and matches
  the send result. A failure is logged and reported once per failure episode
  (`report_monitor_failure`, `:1111`); a successful scan resets that flag
  (`:1094`).
- `send` (`:938`) returns a specific error when the channel is closed and drops
  both channel halves, so the next tick can start a replacement worker.
- `open` still early-returns for a tracked application (`:663-671`), but that no
  longer matters for adoption because `bind` itself starts the worker.

The original C1 path is therefore closed. A restarted host adopts the runtime and
its monitor has a worker before the first scan is requested.

### 4.2 Requirements checklist

| Requirement | Result |
|---|---|
| `bind` cannot leave monitoring with no worker | **Mostly**: worker starts first; on thread-spawn failure the timer still starts, but a visible problem is reported and the monitor retries. The timer is the recovery path, not a claim of success. |
| Worker startup is idempotent | **Pass** (`:913-916`). |
| No duplicate workers | **Pass by structure**: one `Option<Sender<_>>` on the main context; no second thread can be started while it is `Some`. Not covered by a test. |
| Startup failure visible | **Pass**, subject to the dedupe caveat in §9 (M6-4). |
| Worker termination detected | **Partial**: detected when a subsequent `send` fails; not detected when the worker dies after receiving a scan (M6-2). |
| Dispatch failures not silent | **Pass** (`request_scan` matches `send`). |
| Recovery cannot create concurrent workers | **Pass by structure**: only the main thread calls `ensure_worker`; the old channels are dropped before a replacement. |
| Old worker results cannot mutate a newer generation | **Pass**: `apply_launch` checks `runtime.token.generation` (`:1406-1415`); `apply_scan_observation` checks it (`:1560-1567`); responses from a detached worker are dropped when `send` clears the receiver. |
| Monitor survives repeated adoption cycles | **Pass**: `ensure_monitor` returns early while a timer exists; timer stops only when `is_idle` (`:977-980`), and `bind` restarts it. |
| Cleanup does not terminate a live browser | **Pass**: no signal or kill call exists in `src/`; dropping a `Runtime` drops its `Child` handle without killing the process. |
| Cleanup does not leave a claimed-but-unmonitored runtime | **Partial**: M6-2 is the exception; otherwise terminal `note` removes the entry and idle stops the timer. |

### 4.3 One-time reporting

`report` de-duplicates by `(app_id, title)` and only removes the record on a
non-empty transition or a Track/Spawn plan (`:1283`, `:1288`, `:1292`, `:1705`).
A successful scan resets `monitor_failure_reported` but **not** `reported`. If the
same monitor failure returns later without an intervening lifecycle transition,
the second occurrence is suppressed. This is an observability defect (M6-4), not
a monitoring failure.

---

## 5. Genuine process-restart test audit

### 5.1 Architecture, verified from test code

- The custom harness intercepts `NEXUS_M5_HELPER` in `main` before its normal
  `--ignored` handling (`tests/chromium_graphical.rs:2098`).
- `m5_launch_host` (`:1579`) builds a `Home` over the supplied directory, creates
  the app, records Chrome, calls `ChromiumHost::open`, waits for `Active`, writes
  `app_id`, browser `pid`, `window`, helper `pid` and `user_data_dir`, then calls
  `std::process::exit(0)` (`:1629`). The browser is not signalled.
- `m5_observe_host` (`:1634`) opens a **fresh** `AppContext` over the same data
  directory (a new `ChromiumHost`, worker and coordinator), waits for adoption
  when asked, writes `observe.ready`, then pumps until the expected state.
- `m5_spawn_helper` (`:1738`) spawns `std::env::current_exe()`, i.e. a new OS
  process running the same test binary.
- The parent waits for A's exit status and asserts `!process::pid_exists(a.id())`
  (`:1789-1792`), then asserts `b.id() != a.id()` (`:1822`).
- Isolation: `unique_dir` is a fresh `/tmp/nexus-2b3-…` directory; the database
  and Chromium profile live inside it; the HTTP server is the parent's, and the
  URL is passed to A.

### 5.2 Are the four tests genuine?

| Test | Evidence it is genuine | Caveats |
|---|---|---|
| `a_genuine_restart_adopts_and_monitors_a_clean_close` (`:1863`) | A exited; B's fresh host adopts (`main` equals A's PID); parent closes A's window; B's own monitor records `Unloaded`. | The test does not assert that a scan completed *before* the close, only that the close is eventually observed — which is the behavioral proof. |
| `a_genuine_restart_adopts_and_monitors_an_external_kill` (`:1867`) | Same, with `SIGKILL`; B records `Crashed`. | Same; `Crashed` cannot come from reconcile because reconcile ran before the kill. |
| `a_crash_while_nexus_is_offline_is_recorded_as_crashed` (`:1873`) | A exited before the kill; lock remains; B's startup reconcile records `Crashed`. | This proves C3, not C1 monitoring. |
| `a_clean_exit_while_nexus_is_offline_is_recorded_as_unloaded` (`:1941`) | A exited before the close; browser exits and removes the lock; B records `Unloaded` with no `Crashed`. | Same. |

There is no surviving A monitor: A is a separate process that called `exit(0)`,
and the parent verifies its PID is gone. B's `.ready` file is written only after
B has built its own `AppContext`; no file or in-process object from A can write
B's state. The adoption tests therefore cannot pass on the pre-M5 code: B would
adopt (so `.ready` exists) but never scan, and the expected terminal state would
never arrive.

The clean and crash cases genuinely differ: one sends `WM_DELETE_WINDOW` through
X11, the other sends `SIGKILL`. The crash case also asserts the lock remains
(`:1911`) and the clean case asserts it is removed (`:1983`).

Duplicate launch is checked twice: exactly one process before B starts (`:1807`)
and exactly one after adoption (`:1826`), plus the adopted `main` PID must equal
A's (`:1813`).

### 5.3 Test weaknesses

- **Cleanup on panic.** The helpers are spawned with `Command::spawn`; there is
  no RAII guard. If an assertion panics after B starts, B can keep pumping for up
  to 60 s and the temporary directory is not removed. The harness's
  `kill_strays()` only kills browser processes whose argv contains
  `/tmp/nexus-2b3-`, not the helper process itself. M6-8.
- **PID-reuse flake.** `assert_ne!(b_pid, a.id())` can fail if the OS reuses A's
  PID for B. This is astronomically unlikely on a normal host and would be a
  false failure, not a false pass.
- **One sample per scenario.** Each scenario runs once per suite; there is no
  repetition loop for timing variance (unlike the 2B.3.1 idle tests, which were
  repeated).
- **No Brave adoption.** The restart fixtures record and use Chrome only.

None of these undermines the C1 proof. They are test-hygiene/verification gaps.

---

## 6. C3 evidence assessment

### 6.1 Actual precedence in `owner::inspect`

With no verified owner process, `src/chromium/owner.rs:259-410` maps:

| Lock evidence | Presence | Conclusion |
|---|---|---|
| `Absent` | `NoRuntime` | established absence; no end evidence of a crash |
| `DeadOwner { pid }` (PID absent) | `Gone { clean: Some(false) }` | the lock outlived its owner: abrupt |
| `ReusedOwner { pid }` (start time differs from the verified sample) | `Gone { clean: Some(false) }` | original owner dead; PID reused |
| `Malformed` / `Unreadable` / `UnverifiedOwner` | `Uncertain` | no transition, token or retirement |
| zombie with readable start time | `DeadOwner` | owns nothing; dead with a verifiable identity |
| zombie without readable start time | `Unreadable` | not proof of prior ownership |

Only the lock owner PID is consulted for a zombie; an arbitrary `/proc` zombie is
never used as evidence. A zombie with a sample that matches PID but not start time
becomes `ReusedOwner` (`:435-442`). If the when a zombie's start time is unreadable,
the state is `Unreadable` and `inspect` returns `Uncertain`.

`Inspection::launch_allowed` (`:242-250`) accepts `NoRuntime` or an abrupt `Gone`
with a stale lock, preserving relaunch after a crash. It is test/diagnostic only;
the production decision is the coordinator table.

### 6.2 Challenge: does an absent lock prove a clean shutdown?

No. An absent singleton lock is consistent with all of:

1. a normal browser exit, which removes it;
2. a crash or forced termination that removed it (or a wrapper/cleanup path that
   did);
3. a browser that never started or never created it;
4. external deletion or profile manipulation.

The durable row proves only that NEXUS previously claimed a runtime
(`Active`/`Idle`). It does not persist the owner identity, so a restarted NEXUS
cannot link the absence to the process it once observed. The current policy
treats `NoRuntime` as the absence of contrary evidence and records the
least-committal terminal outcome (`Unloading → Unloaded`). That is logically
consistent with the available evidence and with the contract (`Active +
NoRuntime` is the clean row), but “Unloaded” here means “no evidence of an
abrupt end”, not “positively verified clean shutdown”.

This is safe for lifecycle correctness: no duplicate launch, no orphaned runtime,
no token invention. It can mislabel a rare crash that removed the lock. M5
documented exactly this limitation; M6 treats it as an accepted, documented
limitation, not a confirmed defect.

### 6.3 `Gone { clean: None }`

The mission asks for the distinction “verified absence without sufficient
historical evidence” and “uncertain ownership/evidence”. In production,
malformed/unreadable/unverified evidence becomes `Uncertain`, not
`Gone { clean: None }`; no production code constructs `Gone { clean: Some(true) }`
either. Both remain valid coordinator inputs and are covered by unit tests, but
the canonical documentation currently implies they are produced (see §12). This
is a documentation/contract-shape gap, not a behaviour defect.

### 6.4 Explicit residual decision

1. **Logically consistent with available evidence?** Yes, in the safety
   direction: absence is treated as “no proven crash”, not “proven clean”.
2. **Does it violate the current contract?** No. `NoRuntime` is defined as
   established absence and `Active + NoRuntime` records the clean end.
3. **Safe to accept as a documented limitation?** Yes. It is documented in the
   M5 report and the lifecycle text; the remaining ambiguity is bounded and
   impacts history fidelity, not recovery.
4. **Minimum additional evidence to distinguish reliably:** a persisted
   last-known owner identity (PID + start ticks) written when a runtime is
   bound/spawned, plus an end marker written when NEXUS observes an end. Identity
   persistence would let a dead lock owner be linked to the prior runtime rather
   than to the lock alone. It still cannot distinguish a crash that removed the
   lock; that requires an external supervisor or a browser/wrapper-written
   clean-exit marker.
5. **Schema change?** No for the bounded identity/marker improvement: it can use
   existing profile-side metadata or an additional file in the per-application
   profile directory. A fully reliable offline distinction needs an external
   observer/marker, not a table change. No schema change is proposed here.

---

## 7. C4 verification — `Installed + LiveWindowless`

`decide_request` refuses the state without tracking (`src/core/coordinator.rs:618-636`).
`refused()` returns `Intent::None` with no transitions (`:1003-1009`), so `accept`
mints no token. `ChromiumHost::apply_plan` handles `Plan::Refused { track: None }`
by reporting the problem and applying no transitions (`src/chromium/mod.rs:1255-1275`);
no `Runtime` is inserted and no monitor is started. The process is not signalled.

A later visible window is probed on `Installed + LiveWindow` and refused with
`RUNTIME_NOT_ADOPTED` (`coordinator.rs:620-625`). There is no implicit
`Installed → Launching/Active` edge in this path, so the state cannot become
indefinitely tracked. `Unloaded`/`Error` + `LiveWindowless` still track and
re-bind via §5.5, which is the legal recovery route for those rows.

Both cases are asserted in the table test (`coordinator.rs:1345-1366`). The
policy is consistent with WebKit, which has no external windowless runtime to
track. The only documentation gap is that the user-facing consequence (the
external windowless browser must be closed before NEXUS will open the app) is not
spelled out; see M6-10.

---

## 8. C2 verification — WebKit load failure while `Active`

- `LoadFailed` is still presented to the coordinator first
  (`src/ui/app_window.rs:500-523`). For `Active` + `LoadFailed`, the table records
  nothing and the token stays current.
- The banner is built beside the WebView container
  (`app_window.rs:125-136`), so clearing the view container on a rebuild does not
  remove it.
- The banner action (`:234-249`) re-reads the registered URL and calls
  `WebRuntime::load` on the existing `runtime`; it does not call `start_runtime`,
  create a `WebView`, create a session, or allocate a generation.
- The decision to show the banner uses `surface.token.get().is_some()`
  (`:515-522`): a live runtime keeps the view; a failure that retired the token
  (`Error`) still uses the status page with Retry.
- Generation and token checks before `handle_event` (`:440-446`) are unchanged;
  a callback from a replaced view cannot mutate its successor.
- `ProcessTerminated` still records `RuntimeEnded { clean: false }` and shows the
  Recover status page; window close still records `WindowClosed` through the
  coordinator (`:723-782`).

The new graphical test (`tests/webkit_graphical.rs:1144-1235`) proves the
failure/recovery path: the banner is revealed while the stack still shows the
browser, exactly one `WebView` exists, the token generation is unchanged, the
Reload action returns to the registered page on the same token, and the history
contains no `crashed`/`error`.

Open items:

- **Stale banner after a rebuild (M6-3).** `start_runtime` (`:379-433`) clears the
  content and shows the browser page but never hides the banner. Scenario:
  `Active` load failure → banner; web-process crash → status page; Retry →
  `start_runtime` builds a new runtime and reveals the old banner over the fresh
  page. Confirmed by code; the new test does not cover it.
- **Frame scope.** The test drives a main-frame navigation, but the `load-failed`
  handler does not itself check the frame; whether a subframe failure can reveal
  the banner was not verified. It would be a cosmetic issue, not a lifecycle one.
- **Repeated failure and window-close-during-banner** are not covered by the new
  test.

---

## 9. Cross-engine lifecycle comparison

Production write call sites (`grep` over `src/`):

- `src/chromium/mod.rs`: probe/reconcile (`:830`, `:837`), rebind (`:1225`,
  `:1237`), scan observation (`:1684`, `:1695`), rebind observation (`:1736`,
  `:1743`).
- `src/ui/app_window.rs`: request (`:320`, `:333`), observation (`:619`, `:636`),
  shutdown (`:748`, `:751`).
- No other `commit_plan`/`accept`/`accept_for` calls exist in `src/`.
- `AppRegistry::transition` (`app_registry.rs:316`) is public but used only by
  tests (`tests/lifecycle_tests.rs`, `tests/webkit_graphical.rs:684`).

Both adapters:

1. read the current state;
2. present engine-supported evidence through `decide`/`observe`;
3. commit through `commit_plan` (one transaction, `Immediate`);
4. validate the receipt in `accept`/`accept_for`;
5. act (spawn/track/none) or report.

The engine guard runs twice: `observer`/adapter (`observation_is_supported`),
then `LifecycleCoordinator::observe` (`coordinator.rs:493-500`), and
`decide_observed` remains total for direct callers. WebKit requests accept only
`NoRuntime` (`decide_request` early guard); Chromium never emits load events.

Answers to §5's questions:

1. **Single lifecycle writer?** Yes in production. `commit_plan` is the only
   insert path; adapters never call `transition`.
2. **Bypass API?** Yes, `commit_plan` and `transition` are public
   (`app_registry.rs:263`, `:316`); a future caller could write a row directly.
   No current production caller does. M6-5.
3. **Unsupported engine observation reaching persistence?** Not through the
   adapters; both filter. A direct public `commit_plan` caller could still write
   arbitrary legal steps, which is the A1 bypass.
4. **Stale callbacks mutating current state?** No: WebKit checks generation +
   token; Chromium checks token generation in launch/scan; coordinator rejects a
   stale token.
5. **Failed commit altering maps/tokens?** No: commit failure returns before
   `accept`; the Chromium runtime entry is kept for the next scan; WebKit keeps
   the token.
6. **Successful commit then inconsistent map update?** Structurally possible:
   `apply_plan` commits, then `bind` can return early if the profile cannot be
   prepared (`chromium/mod.rs:1338-1341`), leaving a committed row and a token
   with no runtime entry. No process is spawned; the next open probes. Bounded.
7. **Two requests racing for one application?** Single-process: no, both paths
   are main-context serialized, `open` guards `runtimes`/`probes` before
   returning, and `WindowManager::present` returns an existing window. No
   concurrent-request test exists.
8. **Terminal retirement / LastKnownRuntime consistent?** Yes within one
   coordinator: retirement is generation-bound, retained only after a committed
   terminal plan, and cleared by a new token. `clear_retained` is public but unused
   (M6-7).
9. **Chromium Idle meaning?** Yes: window gone, process/lock alive, runtime
   tracked; only process end records `Unloaded`/`Crashed`.
10. **WebKit embedded-window model?** Yes: `WebView` is the runtime; `WindowClosed`
    is the explicit end; presence is only `NoRuntime`; the M3.1 contract is
    intact.

---

## 10. Concurrency and split-brain analysis

| Scenario | Serialization | Authority | Divergence / repair |
|---|---|---|---|
| Two Opens, one app | main-context call order; `runtimes` then `probes` guards | first request owns the probe | second returns early; no duplicate |
| Open and close concurrently | main context; window manager map; close commits `WindowClosed` | coordinator | a close before load records `Error` by contract; no second runtime |
| Two observations, one generation | one scan in flight (`in_flight`); generation check | coordinator token | duplicates are dropped |
| Worker restart with old result in flight | old channels dropped on send failure | host | old response cannot be applied; request may need a retry (M6-2 for scan) |
| Terminal observation vs new launch | token/generation check before decide | coordinator | stale terminal cannot retire a newer generation |
| Delete while monitoring | `prune_deleted` each tick; `record_observation` reads state | registry | scan response for a deleted row writes nothing; entry removed |
| Startup reconcile vs user requests | reconcile completes in `AppContext::build` before UI exists | registry | no in-process race |
| Two NEXUS processes | SQLite `BEGIN IMMEDIATE` for writes only | **none across processes** | both can read/probe/write; each has its own coordinator. M6-1 |
| Commit then interruption before `accept` | DB commit; accept in memory | coordinator | row exists without token; restart reconcilers; no spawn |
| Runtime map vs callbacks | all main-context; worker sends plain data | host | consistent single-threaded mutation |

SQLite locking makes individual plans atomic and rejects a plan that no longer
matches the latest state, but it does **not** stop a second process from
probing and deciding from its own view, and it does not own the browser. That is
why M6-1 is a real split-brain window rather than a database race.

The second process's window is concrete: `src/application.rs:160` builds the
context and runs `chromium.reconcile()` before `:163` constructs and `:186` runs
the `adw::Application`. Until `run()` registers the application, nothing enforces
single-instance. A second process can observe a `Launching` row with no browser
yet and commit `Error`, or observe an `Active` row whose browser has just exited
and commit the end, while the primary is still starting or finishing. The
existing DB transition rules reject the *second* writer only when the first
already committed the same sequence; they cannot prevent the first incorrect
observation.

---

## 11. Runtime ownership and cleanup

- **Chromium worker:** one per `ChromiumHost`, created lazily by
  `ensure_worker` (`:913`); it owns the request receiver and exits when the host
  drops the sender. It holds no `Rc<ChromiumHost>`, no GTK object, no registry
  guard. No duplicate worker is possible on the main context.
- **Monitor timer:** a `glib::timeout_add_local` holding a `Weak` host
  (`:957-979`); it stops when `is_idle` and is restarted by `bind`/`spawn`/`open`.
  It performs one DB existence read per tick (`prune_deleted`), which is bounded
  but not free.
- **Runtime map:** one `Runtime` per app; terminal `note` removes it
  (`:1762-1776`); `prune_deleted` removes it for a deleted app. Dropping a
  runtime drops its `Child` handle without terminating the browser. No browser
  kill exists in production code.
- **LastKnownRuntime:** retained after terminal retirement, removed by a new
  token (`coordinator.rs:387-405`). `clear_retained` exists but is unused; the map
  is bounded by the number of applications and never grows per observation.
  Deleted apps' retained entries are not pruned (W2/A5), a process-local leak
  bounded by app count.
- **WebKit runtime:** one `WebRuntime`/`WebView`/`NetworkSession` per `Surface`;
  dropped on close/rebuild; callbacks capture a `Weak<Surface>` and are filtered
  by generation + token. Window close and process termination drop the view on
  the next idle iteration where required. No cross-window sharing.
- **Profiles:** `profiles` ownership checks are unchanged; a foreign/corrupt
  profile is refused, and no cleanup path deletes profile data.
- **Observed runtime state:** after both graphical suites, `ps` found no
  `/tmp/nexus-2b*`, test Chromium or `WebKitWebProcess` processes.

No duplicate workers, orphaned browser processes, or premature browser kills were
found. The only ownership robustness gap is the in-flight worker death (M6-2).

---

## 12. Documentation and contract consistency

Accurate and current:

- `LIFECYCLE.md` correctly describes Chromium `Idle`, restart adoption,
  `Uncertain`, clean/abrupt `Gone`, generation-bound retirement,
  `LastKnownRuntime`, engine filtering, WebKit `WindowClosed`, coordinator
  ownership and the `Installed + LiveWindowless` refusal.
- `STATUS.md` records Phase 2B.4 M0–M5 and the observed counts (191/190, 17/11).
- `MEMORY.md` correctly states the coordinator/token authority and adoption rules.
- The M5 Addendum in `PHASE2B_4_ARCHITECTURE_AUDIT.md` accurately records the
  amended `Installed` row and the Chromium end-evidence mapping.

Stale or contradictory:

- `LIFECYCLE.md:48` says `Gone { clean: None }` covers “malformed/unreadable
  lock, unverified zombie”. Production maps those to
  `Uncertain { EvidenceUnavailable }` (`owner.rs:376-390`, `:448-455`), and never
  constructs `Gone { clean: None }`. `LIFECYCLE.md:46` likewise lists
  `Gone { clean: Some(true) }`, which also has no production constructor.
- `LIFECYCLE.md:28` says “Window closed while Active/Idle → `Unloading →
  Unloaded`”, but for Chromium a window close while `Active` records `Idle`
  (`coordinator.rs` Active + `WindowGone`). The WebKit meaning is correct; the
  general table conflates the engines.
- `LIFECYCLE.md:163-165` names `AppRegistry::transition` as the transactional
  writer; production uses `commit_plan`, of which `transition` is a one-step
  wrapper.
- `LIFECYCLE.md` does not say that an `Installed` app with an external windowless
  browser must have that browser closed before NEXUS can open it.
- `ARCHITECTURE.md` describes startup reconciliation as coming “from worker
  events”; `ChromiumHost::reconcile` inspects synchronously during
  `AppContext::build` (`chromium/mod.rs:731-870`) and only monitoring is
  worker-driven. This is wording, not a functional error.
- The M5 report has two stale line citations: `bind`'s worker call is
  `chromium/mod.rs:1359`, not `:1362`; the `LoadFailed` arm is
  `app_window.rs:500`, not `:463`. The described behavior is correct.

No historical report was modified. These are documentation issues, not contract
violations.

---

## 13. Test and validation results

Environment: `CARGO_HOME=/home/derka/freebuff4/.cargo`,
`CARGO_NET_OFFLINE=true`, display `:0` (XWayland). WebKitGTK 2.52.6, Chrome
158.0.8127.107.

| Check | Result |
|---|---|
| `cargo test --locked` (debug) | **PASS** — **191**: 130 lib + 61 integration (8 chromium, 17 database, 8 lifecycle, 5 profile, 15 registry, 8 webkit) + 0 doc |
| `cargo test --locked --release` | **PASS** — **190**: 129 lib + 61 integration + 0 doc |
| `cargo check --locked --all-targets` | **PASS**, no warnings |
| `cargo build --locked` | **PASS** |
| `make check` (repo root) | **PASS**, exit 0; `fmt: SKIPPED (rustfmt is not installed)`, `clippy: SKIPPED`, `lint: python and bash syntax OK` |
| Chromium graphical, `--ignored --test-threads=1` | **PASS** — **17/17**, including all four M5 process-restart/offline tests |
| WebKit graphical, `--ignored --test-threads=1` | **PASS** — **11/11**, including the live-load-failure test |

The debug and release counts match M5's report exactly. The WebKit harness counts
11 public tests; its internal child-process fixtures are excluded from that total.
No test failed, was skipped, or was filtered in the graphical runs. No test
runtime was left after the suites.

---

## 14. Finding register

Severity: Critical / High / Medium / Low / Informational. Confidence: Confirmed /
Strongly indicated / Unverified. “Blocks” refers to the M6 verdict.

### 14.1 Confirmed defects

| ID | Sev. | Conf. | Evidence | Scenario | Impact | Resolution | Blocks |
|---|---|---|---|---|---|---|---|
| M6-1 | **Medium** | Confirmed by call ordering; not reproduced | `src/application.rs:160` builds the context/reconciles; `:163` constructs the application; `:186` runs it | A second NEXUS starts while the primary is launching or a Chromium runtime is changing | The second process can reconcile/monitor and commit `Error`/`Unloaded`/`Crashed` before GApplication rejects it; SQLite serializes but does not prevent the wrong first observation | Register the application (or acquire an exclusive data-directory lock) **before** `AppContext::build`/reconcile, or defer reconcile to `activate` | **Yes** |
| M6-2 | Low | Confirmed by code path; trigger not reproduced | `chromium/mod.rs:991-1017` breaks on `Disconnected` without clearing `in_flight`; `:1093` sets it; only `:1013` clears it | The worker panics/aborts after receiving a scan | `request_scan` returns forever on `in_flight`; the runtime stays claimed and unmonitored until restart | Clear `in_flight` and detach the worker on `Disconnected`; report and let the next tick recover | No |
| M6-3 | Low | Confirmed | `app_window.rs:379-433` (`start_runtime`) never hides the banner; only `:235` (button) and `:127` (initial) do | `Active` load failure → web-process crash → Retry rebuild | A stale “Could not load the page” banner appears over the fresh runtime | Hide the banner at the start of every runtime build | No |
| M6-4 | Low | Confirmed | `report` dedupes by title and is not cleared by a successful scan (`chromium/mod.rs:1791-1797`); `request_scan` resets only `monitor_failure_reported` (`:1094`) | A monitor failure is reported, the worker recovers, then the same failure returns | The second failure is suppressed; the user sees a stale row with no new problem | Clear the `reported` entry on a successful scan, or key monitor reports separately | No |

### 14.2 Architectural risks

| ID | Sev. | Conf. | Evidence | Scenario | Impact | Resolution | Blocks |
|---|---|---|---|---|---|---|---|
| M6-5 | Medium | Confirmed | `AppRegistry::commit_plan` (`:263`) and `transition` (`:316`) are public; no visibility restriction | A future adapter or UI calls one directly | Bypasses the coordinator table and token authority; compile-time boundary is absent | Restrict visibility to the adapters, or mark `transition` test-only | No |
| M6-6 | Low | Confirmed | `commit_plan` empty plans call `require_app` outside a transaction (`app_registry.rs:270-274`) | App deleted between the check and an empty-plan receipt | Receipt for a deleted app is minted; no row is written | Re-check inside a transaction, or accept the bounded leak | No |
| M6-7 | Low | Confirmed | `clear_retained` is unused (`coordinator.rs:463`); `prune_deleted` does not clear coordinator maps (`chromium/mod.rs:1030-1053`) | Delete a terminal/recovered app | Process-local retained tokens/identities persist until process exit, bounded by app count | Add a deletion hook in a later phase | No |
| M6-8 | Low | Confirmed | `m5_spawn_helper`/`m5_wait_child` (`tests/chromium_graphical.rs:1723-1749`) have no RAII cleanup; `kill_strays` targets browsers only | An M5 fixture panics after B starts | Helper process can run up to 60 s and temp directories remain | Add a guard/drop that kills the child and removes the directory | No |
| M6-9 | Low | Confirmed | `assert_ne!(b_pid, a.id())` (`tests/chromium_graphical.rs:1822`) | A's PID is reused for B | False failure, not a false pass | Compare a monotonic helper marker instead of PIDs | No |

### 14.3 Verification gaps

| ID | Gap | Why it matters |
|---|---|---|
| M6-10 | No repeated-run loop for the four restart tests | Timing variance is not measured; a single pass is weaker evidence than 2B.3.1's repeated idle tests |
| M6-11 | No test for a worker dying with a scan in flight | M6-2 is code-only |
| M6-12 | C2 test does not cover repeated failure, crash-then-Retry (M6-3), or window-close during the banner | The new UI path is only partially exercised |
| M6-13 | No multi-process NEXUS test and no advisory lock try | M6-1 is source-confirmed only |
| M6-14 | Release-mode graphical suites not run | Debug graphical is authoritative; release headless passed |
| M6-15 | Native-Wayland and Brave-adoption restart not run | Host uses XWayland; Brave identity is tested separately but not adoption |

### 14.4 Documentation issues

| ID | Sev. | Conf. | Location | Issue |
|---|---|---|---|---|
| M6-16 | Low | Confirmed | `nexus/docs/LIFECYCLE.md:46`, `:48` | Lists `Gone { clean: Some(true) }` and `Gone { clean: None }` as produced evidence; neither has a production constructor, and malformed/unreadable/unverified zombie evidence is actually `Uncertain` |
| M6-17 | Low | Confirmed | `nexus/docs/LIFECYCLE.md:28` | “Window closed while Active/Idle → Unloading → Unloaded” contradicts Chromium `Active → Idle` |
| M6-18 | Low | Confirmed | `nexus/docs/LIFECYCLE.md:163-165` | Names `AppRegistry::transition` as the transactional writer; production uses `commit_plan` |
| M6-19 | Low | Confirmed | `nexus/docs/LIFECYCLE.md` §External Chromium | Does not state that an `Installed` app with an external windowless browser requires closing that browser before NEXUS can open it |
| M6-20 | Info | Confirmed | `M5_REMEDIATION_REPORT.md` §3.2/§7 | Stale line citations (`bind` worker call `1359` not `1362`; `LoadFailed` `500` not `463`); behavior described is correct |

### 14.5 Performance/resource risks

- R1 (full X11 tree walk per scan) and R2 (64-window cap) are unchanged; no new
  measurement was made. The M5 changes add no per-runtime thread.
- M6-2 can stop scans entirely after a worker crash, which would reduce work but
  leave a stale row; this is a correctness issue, not a performance gain.

### 14.6 Accepted limitation

| ID | Sev. | Conf. | Issue | Decision |
|---|---|---|---|---|
| M6-L1 | Low | Confirmed | An absent singleton lock is treated as a clean end even though a crash that removes the lock would look identical; process identity is not persisted across restarts | Accept as documented (M5 §10, LIFECYCLE). No schema change. Bounded improvement possible via persisted owner identity/end marker, but full offline certainty needs an external marker |

---

## 15. Explicit answers — §11 and §12

### 15.1 Residual C3 decision

Answered in §6.4. In short: consistent with available evidence and the contract,
safe to accept as a documented limitation, no schema change required for a
bounded identity/marker improvement, and full clean-vs-crash certainty when
NEXUS is offline would require an external observer or browser-written clean-exit
marker.

### 15.2 Final readiness

1. **Is the C1 fix genuinely complete?** Yes for the reported failure: binding
   starts the worker, dispatch failures are surfaced, and a real second process
   records the end. One bounded worker-death gap remains (M6-2).
2. **Do the process-restart tests prove real restart recovery?** Yes. A and B are
   separate OS processes; A's exit is verified; B has a fresh context/worker; B's
   own monitor writes the outcome; duplicate launch is checked.
3. **Is worker ownership and cleanup correct?** One worker per host, idempotent
   startup, no kill path, no duplicate worker. In-flight death detection is
   incomplete (M6-2).
4. **Is offline crash classification honest and safe?** Yes within M6-L1: it
   distinguishes dead-lock evidence from absence, never invents a crash from a
   missing PID, and records `Uncertain` for unreadable evidence.
5. **Are all four M4 blockers closed?** Yes: C1, C3, C4 and C2 are implemented
   and tested.
6. **Did M5 introduce new regressions?** One confirmed low UI regression
   (M6-3: stale banner after rebuild). No lifecycle, token or ownership
   regression was found. M6-1 is pre-existing, not introduced by M5.
7. **Is lifecycle authority still centralized?** Yes in production: both
   adapters go through `decide`/`commit_plan`/`accept_for`; no adapter writes a
   row. The public `commit_plan`/`transition` API remains a future bypass (M6-5).
8. **Are cross-engine semantics coherent?** Yes: Chromium `Idle`/adoption and
   WebKit's embedded `WindowClosed` model match their contracts; the `Installed`
   refusal is now consistent across windowless and visible external runtimes.
9. **Can NEXUS safely handle concurrent lifecycle requests?** Within one process,
   yes by main-context serialization, request guards and DB validation. Across
   processes, no: M6-1.
10. **Three highest-priority remaining risks:** (1) M6-1 cross-process startup
    writes; (2) M6-2 in-flight worker death leaving an unmonitored claimed
    runtime; (3) M6-L1 absent-lock evidence ambiguity. The public writer bypass
    (M6-5) is a fourth, lower-probability risk.
11. **What should M7 do next?** Fix M6-1 first (single-instance/advisory lock
    before context build, or defer reconcile to `activate`); then M6-2, M6-3 and
    M6-4; correct the documentation in M6-16–M6-19; add a multi-process test and
    a worker-death test; only then resume feature work.
12. **What must remain out of scope?** Scheduler/automatic unload, resource or
    memory policy, native-Wayland Chromium attribution, new engines, permission/
    download/upload UI, profile deletion/backup/migration, cross-engine data
    transfer, schema or dependency changes, and broad refactoring.

---

## 16. Recommended M7 scope

1. **Bounded correctness (entry):** register the GApplication or acquire an
   exclusive data-directory lock before `AppContext::build`/reconcile, or move
   reconciliation into `activate`. This closes M6-1 without touching schema or
   lifecycle semantics.
2. **Bounded robustness:** clear `in_flight` and detach the worker on
   `TryRecvError::Disconnected`; re-dispatch on the next tick (M6-2). Hide the
   banner whenever `start_runtime` rebuilds (M6-3). Clear or scope the problem
   dedupe on scan success (M6-4).
3. **Documentation:** correct `LIFECYCLE.md`’s `Gone` producer claims, the
   window-close row, the persistence writer name and the `Installed` recovery
   instruction (M6-16–M6-19); fix the M5 line citations (M6-20).
4. **Verification:** add a multi-process regression for M6-1, a worker-death
   regression for M6-2, a crash-then-Retry banner assertion for M6-3, and repeat
   the restart tests.
5. **Then** resume the next authorised development phase. Do not add features
   merely because the audit is clean.

---

## 17. Checks not run and reasons

| Check | Status | Reason |
|---|---|---|
| `cargo fmt --check` | NOT RUN | `rustfmt` is not installed; installing tools is prohibited |
| Clippy | NOT RUN | `clippy` is not installed; installing tools is prohibited |
| Release-mode graphical suites | NOT RUN | Debug graphical suites were run; release headless passed. No release graphical run was performed in this audit |
| Multi-process NEXUS test | NOT RUN | No such fixture exists; adding one is prohibited in M6. M6-1 is source-confirmed |
| Brave restart adoption | NOT RUN | The M5 restart fixtures use Chrome only; Brave wrapper identity is covered separately |
| Native-Wayland refusal | NOT RUN | Host is XWayland `:0`; the existing test is fixture-only |
| Live user-data tests | NOT RUN | Prohibited; all runs used disposable `/tmp/nexus-2b*` directories |

---

## 18. Final Git state

Same branch and HEAD as §2: `feat/phase-1-foundation`,
`263a7e8cd44f26f1ae7a1367f7ea69d518321545`. Nothing staged; no commit, amend,
rebase, reset, stash, push or branch change.

| Kind | Files |
|---|---|
| New (M6) | `nexus/research/phase-2b.4/M6_POST_REMEDIATION_AUDIT.md` |
| Modified by M6 | none |
| Pre-existing | All M0–M5 source, test and documentation changes listed in §2 |

The audit stops here. No source, test, schema, dependency or documentation change
outside this report was made.
