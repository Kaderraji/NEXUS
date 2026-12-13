# NEXUS Phase 2B.4 / M4 — Cross-Engine Architecture and Integration Audit

**Status:** read-only audit. No production source, test, schema, migration, manifest,
dependency, UI or asset file was modified. No file was committed, amended, rebased,
reset, stashed, pushed or switched. The only file produced by M4 is this report.
No fix was applied.

**Verdict:** `CONDITIONAL` — the integrated architecture is coherent and the
coordinator is the single lifecycle writer in practice, but one confirmed
High-severity integration defect must be fixed before M5: a Chromium runtime
**adopted at startup is never monitored**, because the restarted process never
starts the probe worker. The existing restart tests cannot see this because they
keep the pre-restart NEXUS process alive. Bounded follow-ups in §17.

---

## 1. Executive verdict

The M3.1–M3.4 integration did what it claims for the paths it exercises:

* Every production lifecycle write in both engines goes through
  `decide` → `commit_plan` → `accept`/`accept_for`. `AppRegistry::transition` is
  now used only by tests as a seeding helper.
* Tokens are mined only from a writer receipt, retirement is generation-bound,
  `Idle` does not retire, and `LastKnownRuntime` preserves a live process
  identity across a terminal plan.
* Chromium ownership classification is exact and total (E1–E6), stale-lock
  recovery requires verified death, zombies are correctly dead, and an
  incomplete X11 enumeration is `Uncertain` rather than an empty window list.
* WebKit's embedded-runtime model is internally coherent and its callback
  generation checks are proven by a real revived web process.
* Headless debug/release, all 10 WebKit graphical tests, all 13 Chromium
  graphical tests and `make check` pass.

It did not hold one operational promise, and the test suite structurally masks
it. After a genuine NEXUS restart, `ChromiumHost::reconcile()` adopts a live
browser with `bind()`, which starts the monitor timer but **not** the worker
thread (`src/chromium/mod.rs:1243`, `:1293`; the worker is started only in
`open()` at `:704`). `request_scan()` then calls `send()` every second, `send()`
returns `Err("the Chromium worker is not running")`, and the `is_ok()` at
`src/chromium/mod.rs:1029-1055` discards it silently. The adopted runtime is
therefore never scanned again in that process. Closing or killing the browser
leaves the row `Active`; clicking Open early-returns because the app is still in
`runtimes` (`src/chromium/mod.rs:660-663`). Only another NEXUS restart repairs it.

The restart gates pass because `Home::restart()` builds a second `AppContext`
while the first one is still alive (`tests/chromium_graphical.rs:217`,
`:1270-1326`); the _old_ host's monitor performs the scan that records
`Unloaded`. A test with only the restarted host alive would fail.

Two medium-severity fidelity/UX issues and a set of documentation drifts are
also recorded. None of them is a duplicate-launch, foreign-adoption or
data-loss defect. The verdict is therefore `CONDITIONAL`, not `REJECT`: no
ownership invariant is broken, but the adoption promise is not true until the
worker is started on the adopt path.

---

## 2. Baseline Git state

Recorded at the start of M4, from the repository root
`/home/derka/Documents/Proj/light`.

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| HEAD commit date | 2026-12-10 16:56:54 +0000 |
| Staged | none |
| Unstaged | `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md`, `nexus/src/application.rs`, `nexus/src/chromium/mod.rs`, `nexus/src/chromium/process.rs`, `nexus/src/core/app_registry.rs`, `nexus/src/core/mod.rs`, `nexus/src/database/repositories.rs`, `nexus/src/error.rs`, `nexus/src/ui/app_window.rs`, `nexus/tests/chromium_graphical.rs`, `nexus/tests/registry_tests.rs`, `nexus/tests/webkit_graphical.rs` |
| Untracked | `M0_B`, `M1_1`, `M1_2`, `M1`, `M2_1`, `M2` reports, `M3_1`, `M3_2`, `M3_3`, `M3_4` reports, `M3_ARCHITECTURE_AUDIT.md`, `nexus/src/chromium/owner.rs`, `nexus/src/core/coordinator.rs` |

`docs/STATUS.md` and `docs/MEMORY.md` are at the repository root, not under
`nexus/docs/`. Every M0–M3.4 change is uncommitted, exactly as the previous
phase left it.

Host and toolchain:

| Item | Value |
|---|---|
| Session | `XDG_SESSION_TYPE=wayland`, `DISPLAY=:0` (XWayland), `WAYLAND_DISPLAY=wayland-0` |
| WebKitGTK / GTK | 2.52.6 / 4.22.4 (`pkg-config`) |
| X11 tools | `/usr/bin/xwininfo`, `/usr/bin/xprop`; `xwininfo -root -children` succeeds on `:0` |
| Browsers | Google Chrome 158.0.8127.107; Brave Browser 158.1.100.62 |
| Rust | `rustc`/`cargo` 1.93.1 |
| Format/lint | `rustfmt` and `cargo-clippy` are **not installed** |
| Build env | `CARGO_HOME=/home/derka/freebuff4/.cargo`, `CARGO_NET_OFFLINE=true` |

No prior `M4_ARCHITECTURE_AUDIT.md` existed.

---

## 3. Source and document inventory

### 3.1 Documents read in full

| Document | Lines | Use |
|---|---|---|
| `nexus/research/phase-2b.4/M3_ARCHITECTURE_AUDIT.md` | 717 | ownership taxonomy, token contract, engine matrix, additive §12 |
| `nexus/research/phase-2b.4/M3_1_CONTRACT_AMENDMENT.md` | 603 | **operative** D1–D6, E1–E6, `Uncertain`, §5.5, §6, §9 |
| `nexus/research/phase-2b.4/M3_2_EXECUTION_REPORT.md` | 424 | coordinator implementation and test matrix |
| `nexus/research/phase-2b.4/M3_3_EXECUTION_REPORT.md` | 537 | Chromium integration, graphical gates, real SIGKILL acceptance |
| `nexus/research/phase-2b.4/M3_4_EXECUTION_REPORT.md` | 451 | WebKit integration, `WindowClosed`, presence interpretation |
| `docs/STATUS.md` | 140 | handoff status (stale; §12) |
| `docs/MEMORY.md` | 203 | durable decisions (stale; §12) |
| `nexus/docs/LIFECYCLE.md` | 145 | lifecycle contract as documented |
| `nexus/docs/ARCHITECTURE.md` | 228 | module boundaries, threading, runtime design |
| `nexus/docs/DATABASE.md` | 117 | schema, pragmas, migration rules |
| `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md` | 2355 | original architecture audit; §8.4/§8.13 inspected (not amended; §12) |

### 3.2 Source inspected

| File | Lines | What was inspected |
|---|---|---|
| `src/core/coordinator.rs` | 2451 | `Presence`, `Uncertainty`, `RuntimeIdentity`, `LastKnownRuntime`, `accept_inner`, `observe`, `is_terminal`, every request/observation/reconcile row, all 23 unit tests |
| `src/core/app_registry.rs` | 896 | `Committed`, `commit_plan`, `transition`, create/update/delete, receipt tests |
| `src/core/lifecycle.rs` | 170 | transition table |
| `src/core/window_manager.rs` | 61 | one window per application, close removal |
| `src/database/connection.rs` / `migrations.rs` / `repositories.rs` | 45 / 93 / 347 | pragmas, versioned migrations, transactions, row counts |
| `src/application.rs` | 189 | `AppContext`, both coordinators, startup reconcile |
| `src/chromium/mod.rs` | 1987 | probe/launch/scan worker, monitor, request/observation routing, reconcile, adoption, timeouts, `classify_scan` |
| `src/chromium/owner.rs` | 888 | E1–E6 classification, lock state, completeness, fixtures |
| `src/chromium/process.rs` | 628 | identity, enumeration, liveness, marker matching |
| `src/chromium/x11.rs` | 379 | capability, enumeration, attribution, parsing |
| `src/chromium/exec.rs`, `discovery.rs`, `profile.rs` | 182 / 481 / 336 | helper deadline, browser resolution, profile marker/lock |
| `src/webkit.rs` | 632 | session/view lifetime, persistence, navigation policy, termination |
| `src/ui/app_window.rs` | 768 | `Surface`, request/observation routing, close, delete, load-failure UI |
| `src/ui/launch.rs`, `dashboard.rs`, `dialogs.rs` | 33 / 210 / 165 | engine dispatch, Open, delete |
| `tests/chromium_graphical.rs` / `tests/webkit_graphical.rs` | 1684 / 1487 | graphical gates and fixtures |

This is a flat-file WebKit adapter (`src/webkit.rs`), not a `src/webkit/`
directory; the mission's `src/webkit/` path maps to this file.

---

## 4. Cross-engine lifecycle consistency

### 4.1 Ownership and writing

| Dimension | Chromium | WebKit |
|---|---|---|
| Lifecycle decision owner | `core::coordinator::decide` through `ChromiumHost` | the same pure table through `ui::app_window` |
| Lifecycle writer | `AppRegistry::commit_plan` only | `AppRegistry::commit_plan` only |
| Observation producer | worker `probe`/`launch`/`scan` → main-context `apply_*` | GLib/WebKit signals on the main context |
| Token authority | `ChromiumHost.coordinator` | `AppContext.webkit_coordinator` |
| Token allocation | `accept`/`accept_for` after receipt | same |
| Runtime identity | `{ handle = pid, incarnation = start_ticks }` | `{ handle = WebView ptr, incarnation = adapter generation }` |
| Startup reconciliation | probe every row claiming a runtime, adopt with zero steps | `decide_reconcile` returns `Nothing`; no probe |
| Shutdown | external window outlives NEXUS; next run adopts | window close destroys the runtime; `Unloading → Unloaded` |
| Engine filter | `observation_is_supported` + `observe` | the same two layers |
| `Idle` | reachable (window gone, process alive) | unreachable by design (no `WindowGone` row) |
| Terminal Error with live process | possible; token retired, identity kept, process unmanaged | possible on a failed synchronous `open`; identity usually absent |

There is no second writer in production. `grep` over `src/` finds `commit_plan`
only in `app_registry.rs` (definition), `ui/app_window.rs` and
`chromium/mod.rs`; `accept_for` only in the coordinator and those two adapters.
`AppRegistry::transition` (`src/core/app_registry.rs:316`) is public but has no
production caller; it is used by `tests/lifecycle_tests.rs` and by
`tests/webkit_graphical.rs:684` to seed history.

### 4.2 The ten audit questions, per engine

| # | Question | Chromium | WebKit |
|---|---|---|---|
| 1 | Who owns lifecycle decisions? | `decide` (pure) via `ChromiumHost`; no adapter-local table | `decide` via `app_window`; no adapter-local table |
| 2 | Who can write history? | `commit_plan` only | `commit_plan` only |
| 3 | Any path bypassing the coordinator? | No production path; the public `transition` helper could, but is unused | Same |
| 4 | All observations engine-validated? | Yes, adapter predicate + `observe` + total table | Yes, same three layers |
| 5 | Terminal plans committed before retirement? | Yes, `accept_for` consumes the receipt | Yes |
| 6 | Can an old callback mutate a newer runtime? | No: `generation` compare in `apply_launch`/`apply_scan_observation`, then `observe`'s `is_current` | No: closure compares `generation` **and** token, then `is_current` |
| 7 | Can uncertain evidence launch/adopt? | No: `Uncertain` is `Intent::None`, no token | Structurally impossible: any non-`NoRuntime` WebKit presence is a refusal |
| 8 | Can a missing window be mistaken for absence? | No: `WindowEvidence::Unavailable` is `Uncertain`; only a complete empty enumeration can debounce to `Idle` | Not applicable: the window owns the view |
| 9 | Does startup avoid false crashes? | Yes, probe-first and zero-step adoption — but the adopted runtime is then unmonitored (§7 C1) | Yes: no probe, no write; reopening records the provable end |
| 10 | Does shutdown keep `Idle` vs `Unloaded` distinct? | Yes: window gone + process alive = `Idle`; only process end is `Unloaded`/`Crashed` | `Idle` is unreachable; close always destroys the runtime |

### 4.3 Intentional, documented differences

1. **`WindowGone` vs `WindowClosed`.** Chromium's window loss does not end the
   runtime; WebKit's window close does. M3.4 added a WebKit-only
   `Observation::WindowClosed` and the M3 audit §12 amendment records why
   reusing `WindowGone` would be a wrong-engine fact.
2. **Presence.** Chromium has a probe and can produce `LiveWindow`,
   `LiveWindowless`, `Uncertain`; WebKit's request always carries `NoRuntime`
   and any other presence is `UNSUPPORTED_EVIDENCE`. This follows M3.1 §6/§9 and
   matches the object lifetime: the view is created and owned by the window.
3. **`Idle`.** Only Chromium can be alive without a window. WebKit's `Idle`
   being unreachable is correct, but it means the `Idle`-preserves-token
   guarantee is only exercised generically, not by a WebKit path.
4. **Startup reconciliation.** Chromium probes; WebKit cannot distinguish its
   own exit from a crash for an embedded runtime and writes nothing. The
   first-write-on-open behaviour is documented in M3.4 §8.

One difference is **not** fully documented and is a finding: Chromium's probe
path never produces `Presence::Gone`, so the coordinator's clean/abrupt
distinction is unavailable after a restart (§7 C3, §12).

---

## 5. Token and runtime identity invariants

| Invariant | Verdict | Evidence |
|---|---|---|
| Tokens allocated only after durable commit and receipt validation | **holds** | `accept_inner` checks `committed.steps()` before `allocate`; `a_spawn_allocates_exactly_one_generation`, `receipt_mismatch_preserves_the_token_and_allocates_nothing` |
| One generation per `Spawn`/`Track` | **holds** | `allocate` is the only mint; tests count 1 |
| Empty plans consume no generation | **holds** | `Plan::Nothing`; `empty_and_non_tracking_plans_consume_no_generation` |
| Non-tracking refusals consume no generation | **holds** | same test; `Plan::Refused { track: None }` |
| Failed commits consume no generation | **holds** | `a_failed_commit_never_reaches_accept`; adapter keeps entry |
| Terminal retirement is generation-bound | **holds** | `accept_for(origin, …)`; `a_stale_terminal_observation_cannot_retire_a_newer_generation` |
| `Idle` does not retire | **holds** | `is_terminal` excludes `Idle`; `idle_and_non_terminal_plans_keep_the_token` |
| `Uncertain` allocates/retires nothing | **holds** | `decide_request` early return; `uncertainty_never_records_spawns_adopts_or_allocates` |
| Stale callbacks cannot mutate current state | **holds** | `observe`'s `is_current`; Chromium generation compare; WebKit token/generation compare; graphical revived-process test |
| Terminal `Error` retires authority, preserves identity | **holds** | `LastKnownRuntime` written atomically with retirement; `terminal_commit_retires_only_the_matching_token`; M3.3 SIGKILL run |
| `LastKnownRuntime` cannot silently disappear while a runtime may exist | **holds in the coordinator, with an adapter caveat** | `retained` is cleared only by a new `Spawn`/`Track` (or the unused `clear_retained`); a deleted application never clears it (bounded leak, §6 A6) |
| A newer generation cannot be retired by an older terminal observation | **holds** | same stale-token tests |

Proven by tests versus inferred:

* **Proven:** allocation/retirement ordering, idempotent repeat, stale-token
  rejection, engine rejection, reconciliation never spawning, graphical
  retirement on WebKit close/crash, Chromium crash retirement.
* **Inferred from code:** the absence of a production `transition` caller; the
  unreachability of `Presence::Gone`; the adoption-monitoring gap (C1); the
  `Installed + LiveWindowless` non-rebind (C4).

Two important non-invariants:

* A current token does **not** imply a monitored runtime after a restart
  (§7 C1). Token validity and adapter monitoring are separate facts, and the
  adapter fails to establish the second.
* A retired token does **not** imply the process is gone, by design. The process
  is intentionally left unmanaged after `Error`/windowless-launch failure.

---

## 6. Database and concurrency findings

### 6.1 Design as inspected

* `database::connection` sets `foreign_keys=ON`, `journal_mode=WAL` (persistent
  only) and a 5 s busy timeout on every connection.
* `AppRegistry::commit_plan` (`src/core/app_registry.rs:263`) uses
  `TransactionBehavior::Immediate`, reads `latest_state` **after** taking the
  write lock, validates every step against the state produced by the previous
  step, inserts all events, touches `updated_at`, checks `COUNT(*) == 1`, and
  commits once. A failure rolls back every step and the timestamp.
* An empty plan writes nothing, touches nothing and still requires the
  application row, so a receipt cannot be minted for a deleted app.
* `Committed` is non-`Clone`, has private fields and a private constructor; the
  only public factory is `#[cfg(test)]`. A receipt authorises one acceptance.
* Migrations run one transaction per version, with foreign keys disabled around
  table rebuilds and `pragma_foreign_key_check` before commit.
* `delete_app` is one `DELETE`; preferences and history cascade, profile rows
  and directories are retained; `ON DELETE RESTRICT` plus the unique index
  protect profile ownership.

### 6.2 Findings

**DB-1 (Informational, Confirmed). No split-brain between rows and receipt.**
Commit + receipt are one transaction, and receipt validation happens before any
token mutation. A failed commit cannot retire or allocate.

**DB-2 (Low, Confirmed). Empty-plan adoption is checked outside a transaction.**
`commit_plan([])` calls `require_app` on the bare connection and returns a
receipt. A concurrent `DELETE` between that check and `accept` could mint a
token for a deleted application. The window is tiny; `prune_deleted` removes the
runtime, but the token remains until the next accepted plan. No data is written
for the deleted row.

**DB-3 (Low, Architecturally indicated). Two NEXUS processes are not excluded by
the database.** SQLite serialises writes and both processes would read a
consistent history, but each has its own coordinator and runtime map. Two
processes can both probe `NoRuntime`, then both call `Spawn`. Chromium's
per-profile singleton usually collapses this to one browser (the second process
forwards and exits), but NEXUS cannot prove that. `adw::Application` with a
fixed application id normally enforces single-instance through the session bus;
that is the only practical guard. Not tested.

**DB-4 (Low, Confirmed by code). Terminal commit followed by an unaccepted plan
would strand a current token.** If `commit_plan` succeeded but `accept_for`
failed, the row would be terminal while the token stayed current; the next scan
would hit the adapter's "terminal row" release path and drop the runtime entry
without retiring the token. `accept_for` can only fail on a receipt mismatch or
a stale token, neither of which is reachable between `observe` and `accept` on
the single-threaded main context. Recorded as an ordering fragility, not an
observed defect.

**DB-5 (Informational).** `classify_exit`/lock evidence is never persisted;
cleanliness is decided at observation time. This is the root of C3.

Reconciliation can repair a row that claims a runtime when a complete probe is
available: `LiveWindow` adopts, `LiveWindowless` tracks (or `Idle`), `NoRuntime`
records the end, `Uncertain` writes nothing. It cannot repair the case where the
new process is not scanning at all (C1), and it deliberately does not probe
`Crashed`/`Unloaded`/`Error`/`Installed`.

---

## 7. Chromium findings

### 7.1 What is correct (verified)

* **Identity:** whole-slice candidates; exact `--user-data-dir` byte match
  (`process::uses_profile`); no `--type=` child; `/proc/<pid>/exe` basename must
  be the brand binary; `(pid, start_ticks)` is the only identity trusted across
  time. `main_process` (lowest PID) remains only as a seeding helper after a
  spawn; the scan re-runs `inspect` over the whole slice.
* **PID reuse:** start ticks are compared on every liveness check; a changed
  start time is dead, never adopted.
* **Zombie clarification:** `process::state` classifies `Z`/`X`/`x` as dead;
  `owner::classify_lock` classifies a zombie lock owner as `DeadOwner`. A zombie
  is dead only because it is positively the identity NEXUS tracked; an arbitrary
  zombie is not consulted for another profile. This is the intended reading of
  the mission's zombie rule.
* **Stale lock:** only `Absent`, `DeadOwner` and `ReusedOwner` (with a verified
  start-time sample) are stale. A live unverified owner is
  `SingletonOwnerUnverified`; malformed/unreadable locks are
  `EvidenceUnavailable`. A readable non-browser executable is excluded as a
  launcher (Brave's wrapper), not counted as unproven.
* **X11 capability:** the probe's capability test is a successful
  `x11::list_windows()`, not `DISPLAY` being set. `Complete(vec![])` and
  `Unavailable` are different values. `classify_scan` emits no event on a failed
  enumeration, so it can never debounce into `Idle`.
* **Attribution:** `_NET_WM_PID` equals the verified owner, a `NORMAL` window (or
  the ≥100×100 fallback), and a matching `WM_CLASS`.
* **Debounce:** `EMPTY_POLL_LIMIT = 2` successful empty scans; one scan per
  second; a dead process outranks window evidence and is never `Uncertain`.
* **Windowless runtime:** `LiveWindowless` tracks and never duplicates or
  terminates; a later window is an `Idle → Active`/`Launching → Active`
  observation.
* **Terminal Error / identity:** `fail()` routes `LaunchFailed` through
  `observe`/`accept_for`, retires the origin generation and retains identity.
* **External crash:** while monitored, a dead PID produces
  `RuntimeEnded { clean }` from lock presence/child status.
* **Surviving shutdown:** NEXUS never signals a browser; the next process
  reconciles it.
* **No duplicate on a normal second Open:** `runtimes`/`probes` guards plus a
  probe before every spawn.

### 7.2 Findings

**C1 — High, Confirmed. Adopted runtimes are never monitored after a restart.**
`ChromiumHost::bind` starts the monitor timer only (`src/chromium/mod.rs:1243`,
`:1293`). The worker thread is created only by `open()` (`:704`), and `open()`
early-returns when the app is already tracked (`:660-663`), so neither restart
adoption nor a later click on Open starts it. `request_scan` (`:1029`) calls
`send` (`:921`), which returns `Err("the Chromium worker is not running")`; the
`is_ok()` check silently drops it and `in_flight` stays false. Result: a
restarted NEXUS adopts the browser (history unchanged, token current, tracked)
and then never observes it again. If the browser closes or is killed, the row
stays `Active` indefinitely; Open does nothing; only another restart repairs it.
The monitor timer also burns a 4 Hz `prune_deleted` DB read and a 1 Hz failed
send for the lifetime of the adopted runtime.

*Reproduction:* build an `AppContext` over a data directory whose Chromium row is
`Active` and whose browser is alive; do not call `open`; drop nothing; close or
`SIGKILL` the browser; wait. `state` remains `Active` and `current_token`
remains `Some`.
*Why tests miss it:* `Home::restart()` (`tests/chromium_graphical.rs:217`)
creates the second context while the first is still alive. The first host still
has its worker and monitor, and it performs the scan that records `Unloaded` in
`a_restart_adopts_without_writing_a_false_crash` (`:1270-1326`). The kill/restart
test (`:1328`) calls `open` after restart, which starts a worker for the new
spawn, so it does not exercise adoption monitoring either.
*Impact:* a promised reconciliation outcome ("adopted and monitored") is false
across process restart; user-visible stale `Active`.
*Resolution:* call `ensure_worker()` wherever a runtime is bound (or defensively
at the top of `request_scan`), and make a failed `send` a logged/reported
problem rather than a silent no-op. Add a graphical gate that drops the original
context before asserting on the restarted one.
*Blocks M5:* **yes**, as a bounded fix.

**C2 — Medium, Strongly indicated. A WebKit-style dead-end exists for load
failure while Active.** In `ui/app_window.rs:463-480`, every `LoadFailed`
records the observation and then shows a status page with a Retry button. If the
row is already `Active`, `decide_observed` records nothing (`coordinator.rs`,
Active branch's `LoadFinished | LoadFailed => nothing()`), so the row stays
`Active` and the runtime stays alive. The Retry handler (`app_window.rs:223-231`)
maps only `Crashed`/`Installed`/`Unloaded`/`Error`; `Active` yields `None`, so
the button is inert. The browser view is hidden behind the status page and the
only way back is to close and reopen the window.
*Scenario:* a loaded app follows a link whose main frame fails (offline host,
DNS failure). The row is `Active`, the UI offers a dead Retry.
*Impact:* stuck UI for a live, healthy runtime; no state corruption.
*Resolution:* treat a failed main-frame navigation while `Active` as a
navigation error with a working "Reload"/"Back" action, or show the status page
without a Retry that cannot run. Do not invent a lifecycle edge.
*Blocks M5:* no; bounded UX correction.

**C3 — Medium, Confirmed. The probe path cannot report an abrupt end, so a crash
followed by a NEXUS restart is recorded as a clean unload.** `Presence::Gone` is
**never constructed in production**: grep finds it only in the coordinator's
match arms/tests and in one consumption site (`chromium/mod.rs:549`). `inspect`
returns only `NoRuntime`, `LiveWindow`, `LiveWindowless`, `Uncertain`. For
`Active`/`Idle` + `NoRuntime`, the table records
`Unloading → Unloaded` (clean) and, for a request, opens a new runtime
(`coordinator.rs` Active/Idle rows). The lock state that distinguishes a crash
from a clean exit (`DeadOwner` with the lock present vs `Absent`) is computed by
`owner::inspect` but not carried into the decision. `decide_reconcile` then
truncates the spawn tail and commits the clean pair.
*Scenario:* NEXUS is not running; the browser is `SIGKILL`ed (lock remains); a
new NEXUS reconciles an `Active`/`Idle` row. The history says `Unloaded`, not
`Crashed`.
*Impact:* a factual inaccuracy in the durable state; recovery still relaunches.
*Resolution:* map the probe's `LockState` to `Presence::Gone { clean }` (or add
the cleanliness to the presence) and add the corresponding reconcile/request
tests; keep `Uncertain` for unreadable locks.
*Blocks M5:* no, but it should be fixed with the doc pass.

**C4 — Medium, Confirmed. `Installed + LiveWindowless` is tracked but can never
be adopted if its window appears.** `decide_request` returns `Refused` with a
tracking token and no transition (`coordinator.rs`, Installed row), so
`ChromiumHost::bind` starts monitoring while the row stays `Installed`. The
re-bind path in `record_observation` only fires for `Unloaded | Error`
(`chromium/mod.rs:1554-1557`); `Installed` + `WindowAttributed` reaches
`decide_observed`, which records nothing for `Installed`. A later Open probes
`LiveWindow` on `Installed` and is refused with `RUNTIME_NOT_ADOPTED`.
*Scenario:* an application whose browser is already running windowless (started
by a previous NEXUS or manually with the profile) later opens its window.
*Impact:* the row is stuck `Installed` for the life of that browser; the app
cannot be opened in NEXUS until the browser exits.
*Resolution:* decide O4 explicitly — either allow `Installed + LiveWindow` to
re-bind (`[Launching, Active]` + `Track`, no spawn) or stop tracking the
windowless runtime for `Installed` and report it once. Amend the M3.3 report
claim at §14.1(6) either way.
*Blocks M5:* no; it is the known O4 gap, but the report currently overstates it.

**C5 — Low, Confirmed. Scan uncertainty is silent and can persist.** A tracked
runtime whose identity is dead while a different verified owner holds the
profile is classified `Uncertain { ConflictingIdentity }` (`chromium/mod.rs`,
`scan` dead branch), and `classify_scan` returns `Nothing`. No problem is
reported, no state changes, and the runtime entry stays. Every later scan repeats
the same classification. The user sees `Active` forever, with only a debug log.
*Impact:* stuck state + observability gap in an anomalous (but real) duplicate
profile scenario.
*Resolution:* surface the uncertainty once per reason (the probe path already
dedupes by title) and decide whether to release the entry; do not adopt the new
owner without a probe.

**C6 — Low, Confirmed. `launch()` re-checks candidates but not the singleton
lock.** The worker's duplicate guard is `find_by_profile(...).first()`
(`chromium/mod.rs`, `launch`); it does not consult the lock. A browser that
starts between the probe and the spawn and has written its lock but has no
resolvable main process yet is not caught. Chromium's own singleton usually
absorbs the second launch. This is the residual scan→spawn race the lock guard
was meant to close; the probe covers the common case.
*Resolution:* re-run the lock probe in the worker before `Command::spawn`.
*Blocks M5:* no.

**C7 — Informational. `main_process`'s lowest-PID helper still exists.** It does
not drive a decision; it seeds `runtime.main` after a spawn and is revalidated by
the next `inspect`. No change required, but future code must not use it for
ownership.

---

## 8. WebKit findings

### 8.1 The M3.1 presence model, evaluated against WebKitGTK lifetime

The implemented model is coherent with the object graph:

* `WebRuntime` owns one `NetworkSession` and one `WebView`; the `WebView` is the
  window content (`ui/app_window.rs:start_runtime`). There is no window without
  its view and no view without the NEXUS process.
* A failed `WebRuntime::open` is a synchronous `Err`; there is no asynchronous
  launch that could produce `LaunchFailed`, `LiveWindowless` or `Uncertain`.
* A window close destroys the view; `Observation::WindowClosed` then means the
  runtime ended, and the three additive rows (Error from a launch; Unloading +
  Unloaded from Active/Idle; nothing from terminal/installed) are the right
  mapping.
* Retry rebuilds the session/view under the existing policy; the old view is
  dropped only on the explicit user action. `LastKnownRuntime` is retained for
  diagnosis, not re-adoption.

The model is **not** merely assumed because tests pass: the lifetime claims match
the code (`Surface.runtime`, `Drop`, engine matrix) and the graphical crash test
revives a web process behind a retired token without changing the row.

### 8.2 What is correct (verified)

* One persistent session/view per application; cookies, `localStorage`,
  IndexedDB and service workers survive a two-process restart
  (`sw_registrations=1`) and are isolated in both directions.
* Active only after an `http`/`https` main-frame finish; the internal
  `about:blank` finish records nothing.
* Web-process termination during launch → `Error`; during Active/Idle →
  `Crashed`; `TerminatedByApi` is ignored.
* Window close before the first load → `Error`; after a load → `Unloading →
  Unloaded`; close during `Recovering` → `Error` (graphical gate).
* Callback generation **and** token checks happen before the decision table; a
  physically revived web process leaves `Crashed` unchanged.
* Startup writes nothing for WebKit; reopening a stale `Active` row records the
  provable end (`Unloading, Unloaded, Launching`) and never `Crashed`.
* GLib main-context ownership is preserved; no `Send` was introduced.

### 8.3 Findings

**W1 — Medium, Strongly indicated.** The load-failure/Active dead-end described
in C2 lives in `ui/app_window.rs`, not in the engine adapter.

**W2 — Low, Confirmed. A deleted WebKit application leaves a current token.**
`confirm_delete` sets `Surface.deleted` and closes; `shutdown` then skips all
writes because the row is gone (`app_window.rs:675`, `:736`). The coordinator
keeps `current[app]` (and no retained record) until process exit. The view is
dropped with the window, so nothing is left running; this is a bounded
process-local map entry, not a resource leak of a runtime. Same class as the
carried Chromium item.

**W3 — Low, Confirmed. The surface keeps the `Profile` snapshot it was built
with.** `start_runtime` re-reads the application row for the URL but passes
`&surface.profile`; it does not re-validate that the application still points at
that profile or still uses WebKit. `AppRegistry::update_app` is not reachable
from the UI (only tests call it), so this is latent. If a future editor changes
an application's engine while its WebKit window is open, Retry would rebuild a
WebKit runtime against the retained old profile even though the row now says
Chromium. It cannot mix engine data (the old profile row is `webkit`), but it
contradicts the "a Chromium application never opens a WebKit session" rule until
the window closes.

**W4 — Low, Confirmed. A failed `commit_plan` on window close is not retried.**
`shutdown` logs and keeps the token, but the window (and view) is about to be
destroyed anyway, so the row can stay `Active` with a current token and no
runtime. This needs a database failure at exactly the close; the next reopen
records `Unloading/Unloaded/Launching`. No automatic retry exists for shutdown.

**W5 — Informational. `Surface.profile` / `build(_state)` are vestigial.**
`build` ignores the `state` argument; the window always requests Open and the
table selects the row. Harmless, but it is a misleading API.

**W6 — Informational. Close during `Launching` has unit coverage only.** The
table row exists and is asserted (`observation_rows_match_the_contract`), but no
graphical test closes the window before the first load finishes. The mission's
close-during-startup scenario is therefore table-proven, not end-to-end-proven.

---

## 9. Multi-application and multi-window findings

| Scenario | Result | Evidence |
|---|---|---|
| Two Chromium apps, different profiles | Isolated; each has its own runtime, token, profile marker | `two_applications_keep_their_storage_separate_across_restarts` |
| Two WebKit apps, different sessions | Isolated in both directions | `profiles_do_not_share_cookies_local_storage_or_indexeddb` |
| Multiple WebKit windows, one closes | Independent; the closed one ends alone | `three_applications_run_in_independent_windows_and_one_can_close_alone` |
| Two windows for one application | Prevented by `WindowManager` (one map entry); a second Open presents the existing window | `core/window_manager.rs:32-50` |
| Two concurrent Chromium Open requests | The `probes` map rejects the second while one is in flight | `chromium/mod.rs:665-668` |
| Concurrent close requests | Single-threaded main context; sequential | architecture |
| Close during Chromium startup | No NEXUS action exists; the external window is observed. A 15 s timeout records `Error` and leaves the process alive | `enforce_timeouts` |
| Close during WebKit launch | Table: `Launching → Error`; not graphically exercised (W6) | unit test |
| Close during WebKit recovery | `Recovering → Error`, token retired, identity retained | graphical gate |
| Delete during an active Chromium runtime | Tracking stops, browser and profile kept | `deleting_an_application_drops_tracking_and_keeps_the_profile` |
| Delete during an active WebKit runtime | Window closes without a write; view dropped; token retained (W2) | code; no graphical gate |
| Reopen during a terminal transition | Chromium probes and re-binds or relaunches; WebKit chooses a request row from the state | table + tests |
| Profile reassignment | No UI path; engine change allocates a new profile and retains the old. An open WebKit window keeps the old snapshot (W3) | `app_registry::update_app` |
| Delete while a probe is in flight | `prune_deleted` removes the probe; `apply_probe` finds no app and returns | code |

No cross-application token confusion was found: tokens are keyed by `app_id` and
the WebKit adapter additionally rejects a token whose `app_id` differs from the
surface's (`app_window.rs:521-530`).

Residual races (not individually tested): two NEXUS processes (DB-3); a browser
starting between probe and spawn (C6); a window appearing for an `Installed`
windowless runtime (C4).

---

## 10. Resource and operational findings

No memory or CPU measurements were taken for M4; the mission forbids long
resource benchmarks. These are structural observations, not measured savings or
regressions.

| ID | Risk | Severity | Evidence / impact |
|---|---|---|---|
| R1 | Every scan enumerates the whole X11 tree and runs `xprop` per window (cap 64) at 1 Hz while any Chromium runtime is tracked; `reconcile` enumerates once per Chromium app at startup; `prune_deleted` reads the DB every 250 ms | Medium | `x11::list_windows`, `MAX_WINDOWS=64` (`x11.rs:17`), `TICK`/`SCAN_EVERY_TICKS`, `mod.rs:1001`. Up to ~64 short-lived processes per second on a busy desktop. |
| R2 | `MAX_WINDOWS=64` truncation can miss the target window on a display with more windows, yielding `LiveWindowless`/`Idle` for a windowed app | Low | `x11.rs:17`, `parse_tree` order. No launch or termination follows, but `Active` may be unreachable. |
| R3 | Lifecycle history grows without pruning | Low | By design; one row per transition. Long-lived installs accumulate. |
| R4 | After adoption the monitor timer runs forever without scanning (C1), with a failed send every second and a DB read every 250 ms | Medium | `ensure_monitor` in `bind`; `request_scan`/`send`. Fixing C1 removes the wasted work. |
| R5 | `reported`, `samples` and coordinator `retained`/`current` maps are per application and bounded by the number of apps; deleted apps leave token/retained entries until process exit | Low | `prune_deleted` removes `runtimes/probes/samples/reported` but has no coordinator hook. |
| R6 | If the worker thread dies, `in_flight` can stay true and scans stop silently | Low | `Cell<bool>` cleared only on `Scanned`; `send` failure is ignored. |
| R7 | No strong-reference cycle was found in the WebKit path | Informational | `Surface` holds the context; the window holds closures holding `Surface`; `context.windows` holds the window. `WindowManager`'s close handler removes the map entry, breaking the cycle when the window closes. `ChromiumHost` holds a `Weak<AppContext>` back-reference. |
| R8 | Chromium worker is a detached thread; it exits when the host's request channel closes | Informational | `run_worker` exits on `recv` error. |

---

## 11. Error taxonomy and observability findings

The taxonomy is actionable and mostly distinct:

| Condition | Representation | User surface |
|---|---|---|
| No runtime | `Presence::NoRuntime` | none (normal launch) |
| Uncertain ownership | six `Uncertainty` reasons, each with a distinct title | dialog (Chromium) / never (WebKit, impossible) |
| Inaccessible evidence | `EvidenceUnavailable`, `AttributionUnavailable` | dialog; message explains X11/XWayland |
| Unsupported engine observation | `NexusError::UnsupportedObservation` | logged; never a row |
| Stale runtime token | `NexusError::StaleRuntimeToken` | debug log; callback dropped |
| Launch failure | `Observation::LaunchFailed` → `Error` | dialog / status page |
| Persistence failure | `commit_plan` `Err` | logged + dialog or status page; token retained |
| Browser crash | `RuntimeEnded { clean }` | status page / dialog; `Crashed` |
| Window attribution failure | `WindowEvidence::Unavailable` | `Uncertain`, one problem |
| Profile conflict | `NexusError::Profile` | status page / dialog |
| Recovery failure | `Error` again, identity retained | Retry/Recover |

Gaps:

* **OBS-1 (Medium).** Scan-path uncertainty is silent (C5). A probe reports one
  deduped problem; a scan only logs at debug.
* **OBS-2 (Medium).** A failed scan dispatch is silent (C1). `request_scan`'s
  `send().is_ok()` discards the error; the runtime then looks healthy.
* **OBS-3 (Medium).** The probe path has no clean/abrupt signal (C3), so the
  history can assert `Unloaded` for a crash.
* **OBS-4 (Low).** Problem deduplication is per application and keyed by title;
  two different causes with the same title collapse, and a title is re-armed
  only when a non-empty plan commits (`apply_plan`), not when a Refused+track
  bind occurs. This is acceptable at 1 Hz but means a still-broken state can be
  quiet.
* **OBS-5 (Informational).** Logged WebKit URLs are reduced to origin; Chromium
  diagnostics include executable paths, PIDs and profile directories (which
  contain only NEXUS UUIDs), not page URLs or cookie contents. No secret was
  found in a log path.
* **OBS-6 (Informational).** Repeated identical failures do not create unbounded
  history: an invalid repeated transition writes nothing, and problem dialogs are
  deduped. History still grows one row per real transition (R3).

---

## 12. Documentation consistency findings

**DOC-1 (Medium, Confirmed). `nexus/docs/LIFECYCLE.md:15` contradicts both
engines.** It says a window opening on an Active/Idle row records
`→ Crashed → Recovering` ("the old runtime is gone"). The implementation records
`Unloading → Unloaded → Launching` for a Chromium request with `NoRuntime` and
for a WebKit reopen; Chromium with a live window adopts with a zero-step plan and
records nothing. This is also the exact pre-M3 startup behaviour that M3.3
deleted (`entry_transitions`).

**DOC-2 (Medium, Confirmed). `LIFECYCLE.md:143` says there is "no `Idle`" for an
external Chromium window**, while the same document's Chromium table defines
`Idle` as the windowless-but-alive state (added in 2B.3.1). A stale sentence in
the "Not implemented" list.

**DOC-3 (Medium, Confirmed). `docs/STATUS.md` is stale.** It stops at Phase
2B.3.1, says "Nothing is mid-change", lists 8 WebKit graphical tests (now 10),
and knows nothing of M0–M3.4. The repository has all of M0–M3.4 uncommitted.

**DOC-4 (Medium, Confirmed). `docs/MEMORY.md:39` says "the engine module reports
events; the UI maps them to lifecycle rows"**, which is no longer true: the pure
coordinator decides and the adapters only present evidence. The durable
coordinator/token decisions are absent.

**DOC-5 (Low, Confirmed). `nexus/docs/ARCHITECTURE.md:133` says
`ui::app_window` decides what each WebKit event means.** It now routes through
`decide`/`commit_plan`/`accept`; the coordinator decides. The rest of the
WebKit/Chromium architecture text remains accurate.

**DOC-6 (Medium, Confirmed). The original architecture audit was never amended.**
`PHASE2B_4_ARCHITECTURE_AUDIT.md` §8.4 (`:892`) still contains the pre-M3 table
(e.g. "`Crashed` | any | `Recovering`") and has **zero** occurrences of
`Uncertain`, `Uncertainty`, `accept_for` or `LastKnownRuntime`. M3.1 §1 said the
operative wording "must be merged into §8.4/§8.13 before M3.2 code is written";
it was not. The implemented contract is therefore only in M3.1 and the M3
reports, which supersede it by statement, not by an in-place amendment.
`M3_ARCHITECTURE_AUDIT.md` §12 is the only additive amendment.

**DOC-7 (Low, Confirmed). Source documentation is stale.**
`src/core/coordinator.rs:14` still says "Nothing in the application calls this
module yet"; M3.3/M3.4 call it from both adapters.

**DOC-8 (Low, Confirmed). Two execution-report claims are not true of the
code.** `M3_3_EXECUTION_REPORT.md` §7 says an adopted windowless runtime is "bound
and monitored" — not after a real restart (C1). §14.1(6) says an appearing window
re-binds for `Installed`/`Unloaded`/`Error`; only `Unloaded`/`Error` do (C4).

No document was modified in M4.

---

## 13. Test and validation results

All commands were run from `nexus/` unless noted, with
`CARGO_HOME=/home/derka/freebuff4/.cargo` and `CARGO_NET_OFFLINE=true`.
Graphical runs used the existing disposable `/tmp/nexus-2b*` profiles; no live
user data was touched.

| Check | Result |
|---|---|
| `cargo test --locked` (debug) | **PASS** — 189 tests: 128 lib + 61 integration (8 chromium, 17 database, 8 lifecycle, 5 profile, 15 registry, 8 webkit) + 0 doc |
| `cargo test --locked --release` | **PASS** — 188 tests: 127 lib + 61 integration + 0 doc |
| `cargo check --locked --all-targets` | **PASS**, no warnings |
| `cargo build --locked` | **PASS** |
| `make check` (repo root) | **PASS**, exit 0; `fmt: SKIPPED (rustfmt is not installed)`, `clippy: SKIPPED`, `lint: python and bash syntax OK`; the Phase 0.5 harness build/tests also ran |
| `cargo test --locked --test webkit_graphical -- --ignored --test-threads=1` (`DISPLAY=:0`, `WEBKIT_DISABLE_DMABUF_RENDERER=1`) | **PASS — 10/10** |
| `cargo test --locked --test chromium_graphical -- --ignored --test-threads=1` (`DISPLAY=:0`) | **PASS — 13/13**; the harness reported `all tests passed` and cleaned its strays |
| `cargo fmt --check` | **NOT RUN** — `rustfmt` not installed |
| `cargo clippy --all-targets -- -D warnings` | **NOT RUN** — `clippy` not installed |

The debug/release lib delta (128 vs 127) is the pre-existing M2.1
`debug_assertions`-only test. The graphical suites are `harness = false` and are
skipped by the ordinary suite by design.

WebKit graphical tests (10 public; 2 internal child phases run inside the
persistence test): persistence/restart, bidirectional isolation, three windows,
activation/unload/reopen, stale-Active reopen, close-during-recovery, network
failure + retry, web-process crash + recovery, local-file refusal, measurement
(prints only).

Chromium graphical tests (13): Chrome attribution + clean close, Brave wrapper,
second launch, crash + recovery, two-app isolation, restart adoption, delete,
restart without a false crash, SIGKILL + restart, unverifiable lock refusal,
windowless → Idle, clean exit after Idle, restart with a windowless browser.

Post-run inspection: `pgrep` found no `WebKitWebProcess` and no
`--user-data-dir=/tmp/nexus…` browser. The host's own Chrome/Brave processes were
present and were not touched.

**Test-validity note.** C1 is not a test failure: the restart gates keep the old
host alive, so the old host's monitor performs the observation the new host
should have performed. The tests assert DB outcomes, not which host produced
them. This is a verification gap (V1), not evidence that adoption monitoring
works.

---

## 14. Finding register

Severity: Critical / High / Medium / Low / Informational. Confidence: Confirmed /
Strongly indicated / Unverified. "Blocks M5" means the verdict action in §17.

### 14.1 Confirmed defects

| ID | Sev. | Conf. | Evidence | Scenario | Impact | Resolution | Blocks M5 |
|---|---|---|---|---|---|---|---|
| C1 | **High** | Confirmed (code path; not reproduced in isolation) | `chromium/mod.rs:660-663` (Open early return), `:704` (only `ensure_worker`), `:1243-1293` (`bind` starts monitor only), `:921-928`/`:1029-1055` (silent send failure) | Restart NEXUS with a live Chromium row; let the browser close/crash; wait | Adopted runtime never scanned; row stays `Active`; Open does nothing; only another restart recovers | Start the worker on the adopt path and report a dispatch failure; add a restart-only graphical gate | **Yes** |
| C3 | Medium | Confirmed | No production construction of `Presence::Gone` (grep); `inspect` returns `NoRuntime`; `coordinator.rs` Active/Idle `NoRuntime` rows; `decide_reconcile` truncation | Crash a browser while NEXUS is down; start NEXUS on an `Active`/`Idle` row | History says clean `Unloaded` for an abrupt end; lock evidence discarded | Derive `Gone { clean }` from `LockState` in the probe; add reconcile/request tests | No |
| C4 | Medium | Confirmed | `coordinator.rs` Installed + `LiveWindowless` → `Refused`+Track; `chromium/mod.rs:1554-1557` re-binds only Unloaded/Error | An `Installed` app's windowless browser later opens its window | Row stuck `Installed`; Open refuses `RUNTIME_NOT_ADOPTED` for the browser's lifetime | Decide O4: re-bind with `[Launching, Active]` + Track, or stop tracking/report once | No |
| C5 | Low | Confirmed | `chromium/mod.rs` scan dead branch → `ConflictingIdentity`; `classify_scan` returns `Nothing`; no problem path | A different verified process takes the profile while the old identity is tracked | Row stuck `Active`, only a debug log, runtime entry never released | Report the uncertainty once and decide entry release | No |
| C6 | Low | Confirmed | `chromium/mod.rs` `launch()` uses `find_by_profile(...).first()` and not the lock | Browser starts and writes its lock between probe and spawn | Narrow duplicate-spawn attempt (Chromium singleton usually absorbs it) | Re-probe the lock in the worker before spawning | No |
| W2 | Low | Confirmed | `ui/app_window.rs:675-736` (`deleted` skips writes) | Delete a WebKit app while its window is open | Current token (and no retained record) remains until process exit; no runtime remains | Add a coordinator deletion hook (later phase) | No |
| W3 | Low | Confirmed | `app_window.rs:342` passes `&surface.profile`; `update_app` has no UI caller | Change an app's engine while its WebKit window is open | Retry would use the old WebKit profile for a row now registered Chromium until close | Re-validate the profile/engine on retry, or forbid live reassignment | No |
| W4 | Low | Confirmed | `app_window.rs:675-724` | DB failure exactly on window close | Row can stay `Active` with a token and no runtime; next open repairs | Accept (no retry exists for shutdown) or add one | No |

### 14.2 Architectural risks

| ID | Sev. | Conf. | Evidence | Scenario | Impact | Resolution | Blocks M5 |
|---|---|---|---|---|---|---|---|
| A1 | Medium | Confirmed | `app_registry.rs:263`, `:316` public `commit_plan`/`transition` | A future caller writes a row directly | Bypasses the pure table and token authority; no compile-time barrier | Restrict visibility to the adapters, or mark `transition` test-only | No |
| A2 | Low | Strongly indicated | `application.rs` single `AppContext`; no file lock; `DB-3` | Two NEXUS processes on one data dir | Both can probe and spawn; per-process tokens cannot see each other | Document/rely on GApplication single-instance; consider an advisory lock in M5 | No |
| A3 | Low | Confirmed | `commit_plan([])` → `require_app` outside a transaction | Concurrent delete between check and accept | Token minted for a deleted app; no row written | Re-check inside accept or accept the bounded leak | No |
| A4 | Low | Confirmed | `accept_for` failure after a successful commit is structurally possible | Any future error between commit and accept | Terminal row + current token; adapter releases the entry without retiring | Keep the ordering, add a repair on the next plan | No |
| A5 | Low | Confirmed | `chromium/mod.rs` terminal-release path; `prune_deleted` | Deleted/terminal app with a live runtime | Token/identity retained process-locally | Deletion hook (later) | No |

### 14.3 Verification gaps

| ID | Gap | Why it matters |
|---|---|---|
| V1 | No graphical test with only the restarted host alive | Masks C1 (the old host performs the scan) |
| V2 | No graphical close-during-WebKit-`Launching` | Table-proven only |
| V3 | No concurrent-Open test | Guard is code-only |
| V4 | No multi-process NEXUS test | DB-3/A2 unverified |
| V5 | `fmt`/`clippy` not run | Not installed; formatting is manual |
| V6 | Release graphical suites not run | Debug graphical + release headless only |
| V7 | Native-Wayland refusal is fixture-only | Host has XWayland `:0` |
| V8 | Brave crash-after-restart not exercised | The Brave wrapper case is tested for identity, not restart adoption |
| V9 | No isolated reproduction of C1 | Code-path evidence; the user-visible repro needs a live adopted browser |

### 14.4 Documentation issues

| ID | Sev. | Conf. | Location | Issue |
|---|---|---|---|---|
| DOC-1 | Medium | Confirmed | `docs/LIFECYCLE.md:15` | Active/Idle reopen is documented as `Crashed → Recovering`; implementation records `Unloading → Unloaded → Launching` or adopts |
| DOC-2 | Medium | Confirmed | `docs/LIFECYCLE.md:143` | Says there is no `Idle` for Chromium, contradicting the same file's table |
| DOC-3 | Medium | Confirmed | `docs/STATUS.md:81-101` | Stops at 2B.3.1; says nothing is mid-change; wrong graphical count |
| DOC-4 | Medium | Confirmed | `docs/MEMORY.md:39` | "the UI maps them to lifecycle rows"; no coordinator/token decisions |
| DOC-5 | Low | Confirmed | `nexus/docs/ARCHITECTURE.md:133` | `ui::app_window` decides; the coordinator decides |
| DOC-6 | Medium | Confirmed | `PHASE2B_4_ARCHITECTURE_AUDIT.md:892` (§8.4/§8.13) | Never amended with M3.1 (`Uncertain`, retirement, engine guard); zero grep hits |
| DOC-7 | Low | Confirmed | `src/core/coordinator.rs:14` | "Nothing in the application calls this module yet" |
| DOC-8 | Low | Confirmed | `M3_3_EXECUTION_REPORT.md` §7, §14.1(6) | Claims adoption is monitored and that `Installed` windowless re-binds; neither is true |

### 14.5 Performance/resource risks

R1 (Medium, structural scan cost), R2 (Low, 64-window cap), R3 (Low, unbounded
history), R4 (Medium, wasted monitor work after adoption), R5 (Low, bounded
per-app maps), R6 (Low, stuck `in_flight`), R7/R8 (Informational). No measurement
was made; see §10.

---

## 15. Answers to the nine questions

**1. Is the lifecycle coordinator genuinely the single lifecycle authority?**
Yes in production. Every `commit_plan` call and every `accept`/`accept_for` is in
`ui/app_window.rs` or `chromium/mod.rs`; `decide` is the only planner. The
authority is not enforced by types: `AppRegistry::commit_plan` and `transition`
remain public, and `transition` is used by tests to seed history. Treat the
answer as "yes by convention and review, not by construction."

**2. Can NEXUS safely recover from a browser crash?**
Chromium: yes while the runtime is being monitored — 13 graphical gates,
including a real `SIGKILL` and a restart recovery, pass. No, for a runtime
adopted by a restarted NEXUS: C1 means the crash is not observed and the row
stays `Active`. WebKit: yes — a real killed web process is detected, the token is
retired, the identity is retained, and recovery uses a fresh generation.

**3. Can NEXUS restart without duplicate browser processes?**
Yes. Reconciliation probes before writing, adopts a verified runtime with a
zero-step plan, and launches only on `NoRuntime` from a complete probe; Chromium's
per-profile lock/singleton is an additional guard. No graphical test produced a
second browser. Caveat: two NEXUS processes are not excluded by a shared lock
(DB-3/A2), and the adopted runtime is unmonitored (C1), but neither duplicates a
process in the tested path.

**4. Can concurrent requests corrupt token/runtime state?**
Not in one process: everything runs on the GLib main context; the `runtimes` and
`probes` maps guard duplicate requests; the coordinator is a single `RefCell`;
SQLite serialises writers with `BEGIN IMMEDIATE` and a 5 s busy timeout; receipts
bind one acceptance. Across processes, tokens are per process and the DB is the
only shared state; no corruption is possible, but two processes can each manage
the same browser and last-writer-wins the history (DB-3).

**5. Can application deletion or profile changes orphan live runtimes?**
Deletion deliberately leaves a Chromium browser and every profile intact and
stops tracking; a WebKit window is closed and its view dropped. Tokens/retained
records for deleted apps are not retired (W2/A5), but no runtime is left
invisible and no data is deleted. Engine/profile reassignment allocates a new
profile and retains the old; it is not exposed in the UI. An open WebKit window
keeps its build-time snapshot until close (W3), which is a latent cross-engine
inconsistency, not data mixing.

**6. Are Chromium and WebKit lifecycle semantics coherent?**
Yes at the contract level. The intentional asymmetries are documented: external
window vs embedded view, `WindowGone` vs `WindowClosed`, probe vs no probe,
`Idle` only for Chromium. The incoherences are bounded: WebKit `Idle` is
unreachable, `Presence::Gone` is dead in production (C3), a terminal `Error` can
track a windowless runtime (O5), and `Installed` cannot re-adopt (C4).

**7. What are the three highest-priority remaining risks?**
1. **C1** — a restarted NEXUS adopts a browser and then stops monitoring it;
   user-visible stale `Active`, silently.
2. **C3 + DOC-6** — the probe path cannot report an abrupt end, so a crash while
   NEXUS is down is persisted as a clean unload, while the canonical
   architecture audit still describes the pre-M3 table.
3. **C4/C2** — two ways to reach a stuck/undriveable UI: an `Installed`
   windowless runtime that can never re-bind, and a load failure while `Active`
   that presents an inert Retry.

**8. What should M5 implement next?**
A bounded correctness-hardening phase, not a feature:
(a) start the Chromium worker on every adopt/bind and surface scan-dispatch
failures; (b) add the restart-only graphical gate and the close/crash assertions
on the new host; (c) carry end evidence (`LockState` → `Gone { clean }`) through
the probe so post-restart crashes are recorded truthfully; (d) resolve O4/O5 and
the Active-load-failure UI dead-end; (e) refresh `STATUS.md`, `MEMORY.md`,
`LIFECYCLE.md`, `ARCHITECTURE.md`, and merge M3.1 into the architecture audit
§8.4/§8.13. See §17.

**9. What must remain explicitly out of scope?**
Scheduler/automatic unload and memory policy; native-Wayland Chromium
(unmanaged fallback remains forbidden); permission/download/file-upload UI;
profile deletion, backup, migration or cross-engine data transfer; X11
close/focus actions for external browsers; a new engine trait or dependency;
persisted tokens/generations; terminating or adopting processes NEXUS did not
verify; and any "force launch" that bypasses `Uncertain`.

---

## 16. Checks not run and why

| Check | Status | Reason |
|---|---|---|
| `cargo fmt --check` | NOT RUN | `rustfmt` is not installed; installing tools is forbidden |
| `cargo clippy --all-targets -- -D warnings` | NOT RUN | `clippy` is not installed; installing tools is forbidden |
| Release graphical suites | NOT RUN | Debug graphical ran; release headless covers the coordinator/classification paths. Release graphical is not part of the gate |
| Native-Wayland refusal (no `DISPLAY`) | NOT RUN | The host has XWayland on `:0`; the path is fixture-covered |
| Multi-process NEXUS | NOT RUN | Would need a second GUI process and shared data dir; not part of the existing suite |
| Live user-database inspection | NOT RUN | Would read private application URLs/history. Schema and history semantics were verified from migrations, repositories and the isolated test databases instead |
| Long resource benchmark | NOT RUN | The mission forbids disruptive measurement; §10 is structural only |
| Destructive tests against live data | NOT RUN | All graphical runs used disposable `/tmp/nexus-2b*` profiles |
| Isolated reproduction of C1 | NOT RUN | Would require a new harness/test, which M4 forbids; confirmed by code-path inspection and test-masking analysis |
| Brave crash-after-restart | NOT RUN | The Brave identity path is covered; restart adoption is not |
| WebKit close-during-`Launching` graphical | NOT RUN | No such test exists; the table row is unit-covered |
| `cargo audit` / dependency audit | NOT RUN | Out of M4 scope; offline; no manifest change |

---

## 17. Recommended M5 scope

M5 should close the bounded correctness gap before any new capability.

**Required (M5 entry):**

1. **Adoption monitoring (C1).** Start the Chromium worker whenever a runtime is
   bound, and treat a failed scan dispatch as a reported problem, not a silent
   no-op. Add a graphical test that constructs the restarted context **after
   dropping the original**, then closes and kills the adopted browser and
   asserts `Unloaded`/`Crashed` on the new host alone.
2. **Restart end-evidence (C3).** Map the probe's lock classification to
   `Presence::Gone { clean }` (or an equivalent field) so a crash while NEXUS was
   down is recorded as `Crashed` and a clean exit as `Unloaded`; add request and
   reconcile tests for both, plus unreadable-lock `Uncertain`.
3. **Resolve the known stuck states (C4/C2).** Decide O4 (`Installed +
   LiveWindowless` re-bind vs refuse-and-stop-tracking) and give a
   main-frame load failure while `Active` a working action instead of an inert
   Retry. Do not invent a lifecycle edge that the table does not have.
4. **Documentation truth.** Update `docs/STATUS.md`, `docs/MEMORY.md`,
   `docs/LIFECYCLE.md` (DOC-1/2), `nexus/docs/ARCHITECTURE.md` (DOC-5), the
   coordinator module comment (DOC-7), and merge the M3.1 contract into
   `PHASE2B_4_ARCHITECTURE_AUDIT.md` §8.4/§8.13 (DOC-6). Correct the M3.3
   claims (DOC-8) in a new dated note, not by rewriting the report.

**Recommended but not entry-blocking:**

* Enforce the writer boundary in the type system (A1): make `commit_plan`
  crate-private outside the adapters, or gate `transition` to tests.
* Re-probe the lock in the launch worker (C6).
* Surface scan uncertainty once per reason (C5/OBS-1).
* Bound the X11 query cost (R1/R2): query only windows whose PID is a tracked
  owner, or cache the tree walk; keep the 64 cap documented.
* Add a coordinator hook for deletion so tokens/retained records are retired
  (W2/A5).

**Explicitly out of scope for M5:** scheduler/automatic unload, memory policy,
native-Wayland Chromium, permission/download/upload UI, profile deletion/backup/
migration, cross-engine data transfer, close/focus actions for external browsers,
new dependencies, Tokio, persisted tokens, and any change to per-application
profile isolation or security policy.

---

## 18. Final Git state

Same branch and HEAD as the baseline in §2:
`feat/phase-1-foundation`, `263a7e8cd44f26f1ae7a1367f7ea69d518321545`.
Nothing staged; no commit, amend, rebase, reset, stash, push or branch change.

| Kind | Files |
|---|---|
| New (this phase) | `nexus/research/phase-2b.4/M4_ARCHITECTURE_AUDIT.md` |
| Unstaged (pre-existing M0–M3.4, untouched) | `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md`, `nexus/src/application.rs`, `nexus/src/chromium/mod.rs`, `nexus/src/chromium/process.rs`, `nexus/src/core/app_registry.rs`, `nexus/src/core/mod.rs`, `nexus/src/database/repositories.rs`, `nexus/src/error.rs`, `nexus/src/ui/app_window.rs`, `nexus/tests/chromium_graphical.rs`, `nexus/tests/registry_tests.rs`, `nexus/tests/webkit_graphical.rs` |
| Untracked (pre-existing) | `M0_B`, `M1_1`, `M1_2`, `M1`, `M2_1`, `M2`, `M3_1`, `M3_2`, `M3_3`, `M3_4` reports, `M3_ARCHITECTURE_AUDIT.md`, `nexus/src/chromium/owner.rs`, `nexus/src/core/coordinator.rs` |

No browser, `WebKitWebProcess` or `--user-data-dir=/tmp/nexus…` process was left
running by the suites; the host's own browser processes were left untouched.

M4 stops here. No fix, no M5 implementation, no commit and no push.
