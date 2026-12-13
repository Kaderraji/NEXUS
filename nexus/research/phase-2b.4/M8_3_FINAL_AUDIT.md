# NEXUS Phase 2B.4 / M8.3 — Final Post-Remediation Integration Audit

Date: 2026-12-12. Type: read-only audit. This file is the only change made by
this phase.

Evidence labels: **VERIFIED** (current source, test code or a run I performed),
**CONTRADICTED** (current source or a run disproves it), **UNVERIFIED**
(insufficient evidence). Historical reports are evidence of intent and of past
results, not proof of current behaviour.

---

## 1. Executive verdict

**PASS.**

- The three M8 High findings (shutdown, application deletion, WebKit window
  close) are closed. Each has a regression test that runs the callback with a
  live dashboard or a live window manager, and the WebKit graphical suite
  passes.
- The three M8 Medium findings are closed:
  - **M8-M1**: ambiguity now has a bounded, fresh-evidence retry that cannot
    adopt from an ambiguous observation and cannot replace a newer binding.
  - **M8-M2**: an adopted live-windowless runtime is `Idle` and has no spawn
    deadline; a real headless browser survives 17 s in the graphical test.
  - **M8-M3**: a process-held OS lock closes the cross-session gap and is
    released by exit and by `SIGKILL`.
- M0–M7 invariants hold: one coordinator path, `commit_plan` writes, private
  single-use receipts, generation-bound tokens, `LastKnownRuntime`, and engine
  filters.
- Remaining findings are Low or Informational and bounded. Two boundaries are
  stated precisely: the lock file can be unlinked by another process with write
  access to the data directory, and the real Chrome transient was not
  reproduced end to end.

Open counts: **Critical 0, High 0, Medium 0, Low 10, Informational 3.** All six
M8 findings are closed.

---

## 2. Scope and evidence limitations

Audited: `nexus/src` (all lifecycle, Chromium, WebKit, UI, database and
ownership code read at its current revision), the graphical and headless test
suites, the M8, M8.1 and M8.2 reports, and the documentation in
`docs/` and `nexus/docs/`.

Not done, by rule: no source, test, documentation, dependency, schema or
configuration change; no browser termination by NEXUS; no stage, commit, push,
stash, rebase, reset or clean; no tool installation.

Limitations:

1. The Chrome transient second-main window (M8 run 2) is timing-dependent. I
   verified the retry policy and the adoption path separately, not that exact
   transient (see §6).
2. The ownership lock's behaviour on a network filesystem was not tested. The
   supported domain is a local filesystem (see §8).
3. `close_all`, deletion and window close were exercised only through the
   graphical suites; I did not run an interactive desktop session.
4. The historical pre-fix failure logs (`/tmp/m82_windowless_prefix.log`,
   `/tmp/m82_*.log`) are treated as M8.2 evidence, not re-produced here.
5. No claim below rests on the M8/M8.1/M8.2 reports alone.

Environment: Linux, X11 `DISPLAY=:0`, rustc/cargo 1.93.1, rustfmt 1.8.0 and
clippy 0.1.93 present in `~/.cargo/bin`, `dbus-daemon` 1.16.2, Chromium and
WebKitGTK 6 installed.

---

## 3. Repository baseline and final state

| Item | Baseline (start of M8.3) | Final |
|---|---|---|
| Branch | `feat/phase-1-foundation` | unchanged |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` | unchanged |
| Staged | none | none |
| Unstaged | 17 files | 17 files (unchanged) |
| Untracked | 23 files | 24 files |
| Status entries | 40 | **41** |
| Stash | none | none |
| Diff size | 17 files, +7620/−795 | unchanged |

The 17 modified files are the M8.1 and M8.2 set: `docs/STATUS.md`,
`nexus/docs/{ARCHITECTURE,LIFECYCLE}.md`, the phase audit, `application.rs`,
`chromium/mod.rs`, `chromium/process.rs`, `core/app_registry.rs`, `core/mod.rs`,
`core/window_manager.rs`, `database/repositories.rs`, `error.rs`,
`ui/app_window.rs`, `ui/dialogs.rs`, and the three test files.

The 23 untracked files before this audit: the M0–M8.2 reports (19),
`nexus/src/chromium/owner.rs`, `nexus/src/core/coordinator.rs`,
`nexus/src/core/instance_lock.rs`. This is exactly the M8.2 final state. The
owner of every change is the Phase 2B.4 work; no other actor's work is present.

Final state: the 40 baseline entries plus `M8_3_FINAL_AUDIT.md`. No other path
changed. `git status --porcelain` was re-run after writing this report.

Toolchain and validation commands are listed in §15.

---

## 4. Architecture and production call-path map

```text
main → nexus::run
  Paths::discover → ensure
  Settings::load → logging::init
  adw::init
  adw::Application::register → is_remote? → forward activation, exit
  InstanceLock::acquire(data_dir)          [M8.2]
    contention → warn, Ok(SUCCESS), exit   (no context)
  startup_test_gate (test hook)
  AppContext::build_with_ownership
    settings, database open + migrations, AppRegistry
    ChromiumHost::new
    reconcile()                            [startup adoption + retry arm]
  GApplication activate → dashboard
  app.run → main context
```

| Operation | Path | Writer |
|---|---|---|
| Dashboard launch | `dashboard.rs` → `ChromiumHost::open` / `ui::app_window::start_runtime` | `commit_plan` |
| Chromium request | `probe` worker → main-context callback → `apply_plan`/`bind`/`spawn` | `commit_plan` |
| Chromium scan | monitor worker → callback → `record_observation` | `commit_plan` |
| Startup reconcile | `build` → `reconcile` (+ retry timer) | `commit_plan` |
| WebKit load/close/end | `app_window::observe` / `record_window_close` | `commit_plan` |
| Application delete | `dialogs::confirm_delete` → `registry.delete_app` | SQL delete |
| Window shutdown | `Application::shutdown` → `WindowManager::close_all` | via WebKit close path |

There is no production path that writes lifecycle state outside
`AppRegistry::commit_plan`; `transition()` is a one-step wrapper and has no
production caller (grep-confirmed).

---

## 5. M8.1 H1–H3 independent verification

### H1 — shutdown close path: closed, VERIFIED

`WindowManager::close_all` (`core/window_manager.rs:56-65`) now drains the map
into an owned `Vec` inside a scope that ends, then calls `close()` on each
window. The close-request handler (`:34-41`) may therefore take
`windows.borrow_mut()` while it runs.

- Every shutdown callback that can re-enter the manager: the only registered
  handler is the close-request closure, which runs inside `window.close()`.
  `shutdown` in `application.rs:280-283` only calls `close_all`.
- Test: `closing_all_windows_closes_each_once_without_reentrant_borrow`
  (`tests/webkit_graphical.rs:1486`) opens two real WebKit windows, calls
  `close_all`, checks each closed once, then calls it again. It passes in this
  audit's WebKit run.
- A GTK re-entrant close during `close()` removes an id that is no longer in the
  drained map; that is a no-op, not a lost window (the list owns it).

### H2 — application deletion: closed, VERIFIED

`dialogs.rs:158-171` binds `let result = context.registry.borrow_mut().delete_app(...)`
before the `match`, so the mutable borrow ends before `Ok(true)` calls
`refresh_dashboard()` and `on_deleted()`.

- Error handling: `Ok(false)` warns, `Err` logs and does not refresh. A failed
  delete leaves the row and the window intact, which is consistent.
- The delete is committed before the dashboard refresh, so a UI that re-reads
  cannot see a stale row.
- Test: `deleting_an_application_refreshes_the_live_dashboard_without_reentrant_borrow`
  (`tests/webkit_graphical.rs:1570`) with a live dashboard; passes.

### H3 — WebKit window close: closed, VERIFIED

`app_window.rs::record_window_close` (`:760-795`) reads the state, decides,
commits with `commit_plan`, then calls `accept_for` with the returned receipt.
Both registry and coordinator guards are temporaries that end at the statement;
the helper returns `Option<Vec<AppState>>`. `shutdown` (`:797-830`) notifies
with `note` only after the helper returns, and `note` refreshes the dashboard
after the transition cells are set.

- Lifecycle persistence and token retirement happen through
  `decide` → `commit_plan` → `accept_for` before any notification.
- Persistence failure: the commit error returns `None`, logs "the token is
  kept", and nothing is reported closed; the runtime is not dropped by that
  path (the tail of `shutdown` still takes the surface runtime only after the
  block, which is the existing view teardown, not a lifecycle write).
- Repeated close: after a terminal plan the token is gone; a second `close`
  yields no notification and `runtime.take()` is a no-op. Test at `:1656`
  closes the window and then shuts down again safely.
- Reopening: a new `start_runtime` allocates a new generation; stale callbacks
  are rejected by `observe`/`accept_for`.
- Deleted row: `surface.deleted` prevents a write after `delete_app`.
- Test: `closing_a_window_with_a_live_dashboard_records_the_end_without_reentrant_borrow`
  (`tests/webkit_graphical.rs:1656`); passes.

### Other borrow shapes

- `WindowManager::present` (`:31`) holds a shared `windows.borrow()` across
  `window.present()` and `return`. `present()` does not reach the manager, and a
  `RefCell` allows many shared borrows. Not a defect.
- `observe` in `app_window.rs` holds the result of `webkit_coordinator.borrow_mut().accept_for(...)`
  as a match scrutinee while `note` runs. `note` sets `Cell`s, refreshes the
  dashboard and reads the registry; it never borrows the coordinator. Re-entry
  into the same cell is not possible. Latent shape, unchanged, not a defect.
- `ChromiumHost::reconcile_app` calls `apply_plan` inside the match on
  `accept(committed, decision)`; `apply_plan` re-enters the registry and the
  dashboard, not the coordinator `RefMut` that is still alive. Same reasoning.
- `prune_deleted` takes each borrow as a separate temporary and releases it
  before `get_app`; no guard is held across the registry call.

I found no additional reentrancy defect. These are borrows across calls, not
borrows across same-cell re-entry.

---

## 6. M8.2-A — startup ambiguity and reconciliation

**Disposition: closed, VERIFIED at the policy and adoption levels; the exact
Chrome transient remains UNVERIFIED (§6.4).**

### 6.1 Bounds and evidence

- `RECONCILE_RETRY_LIMIT = 12`, `RECONCILE_RETRY_DELAY = 500 ms`,
  `RECONCILE_RETRY_TICK = 250 ms` (`chromium/mod.rs:243-245`).
- `reconcile` (`:916`) makes one pass and queues each `Uncertain` application;
  `arm_reconcile_timer` (`:1071`) starts one local timeout; each attempt runs
  `reconcile_app` (`:950`), which calls `window_evidence()` and
  `owner::inspect` again. Evidence is therefore fresh and complete per attempt.
  There is no cached or partially re-used decision.
- Total wait is bounded: at most 12 attempts at roughly 500 ms plus probe time,
  then a `warn` ("still ambiguous after the bounded retries; open the
  application to probe again") and the entry is removed. There is no indefinite
  wait.

### 6.2 No adoption from ambiguity

`reconcile_app` computes `uncertain` from `Presence::Uncertain{..}` and passes
the presence to `decide(Trigger::Reconcile)`, which never yields `Track` or
`Spawn` for uncertainty. `debug_assert_ne!(decision.intent, Intent::Spawn)` is
still present. `accept` mints a token only after a committed plan. An ambiguous
inspection commits no transition, so no token and no runtime.

### 6.3 Cancellation, overlap and staleness

| Requirement | Evidence |
|---|---|
| Tracked runtime cancels retry | `run_reconcile_retries` due check (`:1102-1108`), `bind` (`:1738`) |
| In-flight probe cancels retry | same check; `open` (`:849`), `spawn` (`:1789`) |
| User open cancels retry | `open` removes the entry before probing |
| Deletion cancels retry | `prune_deleted` includes `reconcile_retries`; `run_reconcile_retries` drops a missing app (`:1117`) |
| Host destruction | `Drop` removes the GLib source and clears the map (`:2208-2218`); the callback holds only a `Weak` |
| No overlapping reconcile | one timer source, one `reconcile_retries` entry per app |
| Second reconcile cannot replace an adopted generation | `reconcile_app` returns `Skipped` for a tracked or probing app; graphical test proves one generation survives `reconcile()` twice |
| Stale observation cannot overwrite a newer result | a retry is dropped if a runtime or probe exists; commit validates the row under the transaction lock |
| Retry cannot write after its generation is obsolete | retries use `accept` (no origin token) after the tracked/probe guard; runtimes are created only on this main context, so no newer binding can appear between the guard and the commit |
| Shutdown invalidates pending callbacks | `Drop`; the process-context drop order ends the main loop first in `run()` |

One subtlety: the retry is not bound to a runtime generation because
reconciliation is a startup-only path that never owns a runtime. The
`tracked`/`probe` guard is what makes it safe. If `bind` were ever able to run
between the guard and the commit, the reconstructed decision would be refused by
`accept` only if the receipt mismatched; that interleaving cannot occur on one
main context.

### 6.4 Main-context design and the real transient

- Each attempt runs the same synchronous probe as the original startup pass
  (`/proc` enumeration, X11 evidence, singleton-lock read). It spawns no
  long-lived work and takes no lock that can block indefinitely.
- Worst case: one probe per 500 ms for about 6 s at startup. A slow probe delays
  that retry tick and all GLib work behind it; because probes are already
  synchronous at startup, this adds no new class of stall, but the exact cost
  was not measured. The design is a bounded retry, not a hidden indefinite
  wait.
- Tests: `ambiguous_startup_evidence_is_retried_and_a_unique_owner_is_adopted`
  and `the_startup_retry_budget_is_bounded_and_only_claims_runtime_rows`
  (`chromium/mod.rs:2297`, `:2344`) prove no transition/token from uncertainty,
  a later unique owner producing `Track` and `[Idle]`, and a hard stop at the
  budget. `startup_reconciliation_adopts_a_unique_owner_once`
  (`tests/chromium_graphical.rs:3099`) proves real adoption, one generation after
  a second `reconcile()`, and unchanged history.
- The original M8 flake (two mains for one 50 ms sample, no adoption for 45 s)
  was not reproduced. This is **UNVERIFIED** as an end-to-end scenario. The
  decision and retry behaviour are deterministic, and the old failure's impact
  was a missed adoption (availability), never duplicate management. I accept
  this as a bounded limitation, not a material coverage gap, because a wrong
  action from ambiguity is impossible by construction and the retry cannot make
  the outcome worse.

---

## 7. M8.2-B — Spawned versus Adopted runtime

**Disposition: closed, VERIFIED (source plus graphical execution).**

- Explicit classification: `RuntimeOrigin { Spawned, Adopted }` (`:295`), stored
  on each `Runtime` (`:308`). Every constructor sets it: `bind` → `Adopted`
  (`:1735`), `spawn` → `Spawned` (`:1786`), test constructor set explicitly
  (`:2802`).
- `phase_after_bind` (`:280`) yields `Running` with a window and `Idle`
  otherwise. `startup_deadline_applies` (`:289`) is
  `origin == Spawned && phase == Launching`; `enforce_timeouts` (`:1536`) uses
  it. The 15 s spawn deadline is therefore still applied to a real spawn, and
  never to an adoption.

| Case | Behaviour |
|---|---|
| Spawn without window | `Launching`, 15 s deadline, `fail(alive=true)` keeps the process |
| Adopted live windowless | `Idle`, monitored, no deadline |
| Later window attribution | `Idle + WindowAttributed → Active` (unit-tested) |
| Real process death of an adopted runtime | scan `Liveness::Dead` → `RuntimeEnded` → `Error`/`Crashed` from `Recovering`; graphical test kills it and asserts a terminal state, zero tracked runtimes |
| Incomplete attribution | `uncertain` → no event, no transition |
| Stale timeout callback | timeout list is rebuilt from the current `runtimes` map each tick; no stored timer per runtime |
| Generation replacement | `bind` removes a retry and inserts one runtime; a later `spawn` cannot exist for the same row because `open` refuses a tracked app |
| Token retirement | only `accept`/`accept_for` retires, after a committed terminal plan; `LastKnownRuntime` is retained |
| Duplicate spawn/adoption | `runtimes` map is keyed by app; `open` returns if tracked; `reconcile_app` skips tracked/probing |

Execution: `an_adopted_windowless_runtime_is_not_failed_by_the_startup_timeout`
(`tests/chromium_graphical.rs:3156`) passed in all three M8.3 Chromium runs. It
starts a real headless Chrome with the production profile marker, adopts it,
pumps past 17 s, checks the state, token and PID are unchanged, then kills the
process and checks the terminal record. Source-level `startup_deadline_applies`
still returns true for `Spawned + Launching` (unit test), so the deadline was
not switched off globally.

---

## 8. M8.2-C — database-level process ownership

**Disposition: closed for the supported environment, VERIFIED. One absolute
sub-claim is CONTRADICTED and replaced by a precise boundary (§8.5).**

### 8.1 Implementation and order

`core/instance_lock.rs` owns a `File` for the process lifetime and uses
`std::fs::File::try_lock` / `TryLockError` (stable Rust 1.89; crate MSRV 1.92;
no dependency). Path: `canonicalize(data_dir).join("nexus.owner.lock")` next to
`nexus.db`.

`application.rs::run` order (VERIFIED by source and by the run logs):

1. `Paths::discover` + `ensure`, settings, logging, `adw::init`.
2. `adw::Application::register`; `is_remote` → forward activation and exit.
3. `InstanceLock::acquire`; contention → warn + `Ok(SUCCESS)` and return.
4. `startup_test_gate`.
5. `AppContext::build_with_ownership`: settings, database open, migrations,
   registry, `ChromiumHost`, `reconcile`.
6. `app.run` → activation, workers and timers.

The logs of the M8.3 Chromium run show the order: `database ownership acquired`
before `applied migration version=1` in every process; the loser logs
`this NEXUS instance will not manage runtimes` with the lock path and exits.
`AppContext::build` is public and also acquires; `build_with_ownership` is
private, so no caller can build a context without ownership.

### 8.2 Lock correctness

| Property | Result |
|---|---|
| Path based on canonical domain | VERIFIED; data dir canonicalised before joining |
| Symlink/relative aliases | VERIFIED by test and unit test (alias → same inode/registry) |
| Held through an open handle for the full lifetime | VERIFIED; `InstanceLock` is `Arc`-held by the context |
| Contention fails closed | VERIFIED; `WouldBlock` → `DatabaseOwned`; no context, exit success |
| Released on normal exit | VERIFIED; UI test C re-acquires after A exits |
| Released on `SIGKILL` | VERIFIED by the crash test; the stale file remains and is harmless |
| No PID/timestamp reclaim | VERIFIED; the file is never read for ownership and never deleted |
| Creation/permission failure | VERIFIED by source: `Io` → `NexusError::Config`, startup error, no context (not executed) |
| Two racers cannot both win | VERIFIED; crash-race test has exactly one acquisition and one contention |
| Loser opens no runtime state | VERIFIED; test asserts no ready rows, no browser, no probe/adoption, no history |
| Failed DB init leaves consistent ownership | VERIFIED by source; the lock is held only for the context lifetime and drops on the error path; migrations are transactional |
| Retry after owner exit | VERIFIED; C re-acquires in the same test |

### 8.3 Scope and boundaries

- **One process, two contexts**: they share the claim through a static
  `Weak` registry keyed by canonical path. This is deliberate (restart
  fixtures) and consistent with process-held ownership. It does not prevent two
  in-process writers; production has one context.
- **Multiple databases/profile roots**: one lock per data directory. Different
  XDG data directories are different ownership domains by design; a user can
  point two instances at two databases and both run.
- **Database file does not exist**: only the data directory is canonicalised;
  the file is created inside it. The lock exists before the database.
- **Parent-directory symlinks**: resolved by `canonicalize`.
- **Hard links**: a hard link to the lock file is the same inode, so `flock`
  still conflicts. It cannot create a second owner; at worst it serialises two
  data directories that share the inode.
- **Permissions**: the file is created with the process umask, mode 0644 by
  default. It contains no data; it lives in the 0700-capable data directory.
  Creation failure is reported as a startup error.
- **Network/unusual filesystems**: not supported or documented. `flock`
  semantics vary on NFS; the supported ownership domain is a local filesystem.
- **Same session**: the secondary exits at `is_remote` before the lock. **Cross
  session**: the lock is the only gate; tested with two private `dbus-daemon`
  sessions.
- **Entry points**: `nexus::run` (production binary) and `AppContext::build`
  (tests/library). Both acquire.

### 8.4 The lock in relation to SQLite

SQLite WAL with a busy timeout serialises writes; it does not decide who owns
runtimes. The new lock is the runtime-ownership gate. They are separate layers
and neither replaces the other.

### 8.5 CONTRADICTED absolute sub-claim

"Lock file cannot be replaced or redirected in a way that creates two ownership
domains" is **CONTRADICTED** in the absolute sense: the lock is attached to the
inode. A different same-user process that deletes `nexus.owner.lock` while
NEXUS holds it and creates a new file at the same path would let a second NEXUS
acquire the new inode. NEXUS never deletes or renames the file; path aliases and
relative paths resolve to the same canonical directory (VERIFIED by tests).
Creating the second domain therefore requires an external actor with write
access to the data directory, which is already the trust boundary for the
database and profiles.

Severity: **Low (M83-L1)**, bounded and documented. The defensible statement is:
for a local data directory that NEXUS and its user control, the lock gives one
process-level owner; no path alias, second D-Bus session, crash or restart can
create a second owner.

### 8.6 Conclusion

The lock provides a defensible process-level single-owner guarantee for the
supported environment: a local filesystem, a data directory not manipulated by
another process, and NEXUS as the only writer. Two processes that race for the
same canonical domain cannot both proceed; a loser builds no context and writes
nothing; an owner's death releases the claim.

---

## 9. Coordinator and persistence verification

All VERIFIED from current source (the M8.2 work did not touch these paths) and
from the headless suites that passed in debug and release.

- **Single decision path**: `decide`/`decide_observed` are called by
  `open`, `bind`, `spawn`, `reconcile`, `record_observation` and the WebKit
  adapter; all feed `commit_plan` then `accept`/`accept_for`.
- **All production writes use `commit_plan`** (`app_registry.rs:263`); the
  one-step `transition` wrapper has no production caller.
- **Validation under the transaction lock**: `TransactionBehavior::Immediate`,
  then `require_app_in`, then `latest_state`, then `check_transition` per step.
- **Ordered plans atomic**: all steps and the `touch` are in one transaction;
  any error rolls back.
- **Empty plan read-only**: returns a `Committed` with no steps after
  `require_app`; no transaction, no write.
- **Receipts**: `Committed` is private, carries exact `(state, details)` steps,
  and `accept_inner` rejects a mismatch with `CommittedDecisionMismatch`. It is
  consumed by value and cannot be reused.
- **Debug/release mismatch**: the receipt mismatch is a checked error in every
  build. Only `Spawn + problem` downgrades with `debug_assert!(false)` in debug
  and fails safe in release (no token).
- **Tokens only after commit**: `accept_inner` allocates after the mismatch,
  spawn-row and admission checks.
- **Generation-bound retirement**: `accept_for` rejects a non-current origin
  before touching successor state; an idempotent repeat of the same terminal
  generation is allowed (no double effect).
- **`LastKnownRuntime`** survives terminal retirement; `last_known_runtime`
  hides it while a token is current.
- **Persistence failure**: the caller keeps the token and the runtime (for
  example `observe` on commit error), so a retry can commit the same plan.
- **Bypass**: none found. SQL helpers in `repositories.rs` are used only inside
  `commit_plan` or by the delete path.

---

## 10. Chromium and worker audit

Re-audited; unchanged by M8.2 except where noted.

- **Discovery/identity**: recorded executable resolved through `resolve_browser`;
  identity is PID + start time/incarnation; a reused PID fails the incarnation
  or ownership check and is not adopted.
- **Profile and singleton lock**: per-app `user_data_dir` and the browser's
  singleton lock are part of the inspection, so a different browser with the
  same profile cannot be claimed.
- **Attribution**: X11 title/class matching; uncertain or unreadable evidence
  produces no event.
- **Idle/Unloaded/Crashed**: `Idle` is a live browser without a window; after
  the debounce, a complete empty enumeration records `WindowGone`; a dead
  process outranks window evidence.
- **Spawn vs adopted**: `RuntimeOrigin`; deadlines only for spawn.
- **Monitoring after adoption**: `bind` calls `ensure_worker`, which fixes the
  old silent-monitor gap.
- **Worker**: one scan at a time; monotonic scan id; in-flight released on
  worker death, dispatch failure or closed channel; a replacement starts on the
  next tick; superseded results are dropped by generation.
- **Shutdown during scan**: drop order ends the main loop, then the host;
  callbacks hold weak handles; no callback can run after the context is gone.
- **Retries** (§6), **timeouts** (§7).
- **Error reporting**: deduplicated per app/title/episode; a completed scan
  advances the episode.
- **External exit and NEXUS restart**: external death → `Crashed` with
  `LastKnownRuntime`; restart reconciles and adopts or reports.

### 10.1 Flakiness record

| Run | Result |
|---|---|
| M8 original | run 2 failed `a_secondary_cannot_manage…` with `MultipleCandidates` (preserved in M8 report) |
| M8.2 runs 1–3 | 27/27, 27/27, 27/27 |
| M8.3 runs 1–3 | 27/27, 27/27, 27/27 |
| M8.3 WebKit | 15/15 |

Six consecutive full Chromium runs are green since the retry was added. The
original window-disappearance tests have not failed in these runs. The M8
failure left no stale state: it refused adoption and wrote nothing. No failure
is hidden or omitted here; M8.2's first-attempt failure was a test-logic bug,
recorded there.

### 10.2 Superseded-report episode counter

The counter still advances on a superseded report (`monitor_episode`, test at
`chromium/mod.rs:3036`), but the superseded report cannot reach a live channel
in production (the dispatch generation drops it before publication; test
`:3034`). It cannot write lifecycle state, cannot affect a newer scan
generation, and cannot retire a runtime. Classification: **Informational
(M83-I2), acceptable and bounded**; a cosmetic counter skip at worst.

---

## 11. WebKit audit

- **Isolation**: one profile directory per app, one `WebKitNetworkSession` and
  one `WebView` per window; permissions, popups, downloads and file choosers
  refused.
- **GLib main-context ownership**: all UI and runtime objects stay on the main
  context; no Chromium process identity, `/proc` or X11 code is used.
- **Creation/destruction**: `start_runtime` builds; `shutdown` destroys the
  view; a failed build records `Error` through the coordinator.
- **Generation guards**: `Surface::identity` (a `Cell`) is read at event time;
  stale view signals are dropped; `accept_for` rejects a stale token.
- **Transitions**: load success `Launching → Active`, failure `→ Error`,
  runtime end → `Crashed`, close → `Unloading → Unloaded`, retry `Error →
  Launching`.
- **Window close**: coordinator first, notification second (H3).
- **Application deletion**: row delete first, `deleted` flag, then window close
  without lifecycle writes.
- **Retry/reload**: re-reads the URL from the database; a new generation.
- **Banner generation**: hidden at the start of every runtime and on the reload
  button; a stale generation cannot reveal it.
- **Persistence failure**: the token is kept and the UI does not report a state
  that was not written.
- **Stale callbacks**: dropped by generation, token and the `Weak` surface.
- **No Chromium assumptions**: the WebKit adapter never produces
  `WindowAttributed`, `LaunchAccepted` or process observations; the engine
  filter rejects them at both layers.

---

## 12. Cross-engine and filesystem consistency

- **Engine filtering**: `observation_is_supported` is applied in the Chromium
  adapter, the WebKit adapter and in `observe`. Wrong-engine facts are rejected,
  not mapped.
- **Runtime identity**: Chromium identity is PID + incarnation + lock; WebKit
  identity is the in-process view generation. Both are carried into
  `LastKnownRuntime` only through `accept_for`.
- **Token generation**: one coordinator, one monotonic counter, one token per
  runtime.
- **Terminal retirement**: one rule; `Error`, `Crashed` and `Unloaded` retire;
  the record stays for revalidation.
- **Profile ownership/deletion**: profiles are keyed and unique per application;
  delete removes the row and keeps the profile directory (documented).
- **Engine change**: not supported at runtime; the stored engine selects the
  adapter at launch. A changed engine for an existing row is not a production
  path.
- **Deletion/orphans**: Chromium deletion stops tracking and leaves the
  external browser and profile; WebKit closes the view and keeps the profile.
  This is the documented contract.

Production paths that create, adopt, destroy or monitor a runtime:

| Path | Effect |
|---|---|
| `ChromiumHost::spawn` | create (spawned) + worker |
| `ChromiumHost::bind` | adopt + worker, cancels retry |
| `ChromiumHost::apply_plan` (terminal) | destroy tracking, retain identity |
| `reconcile` / retries | adopt, never spawn |
| scan callback | observe, may destroy via terminal observation |
| `start_runtime` (WebKit) | create in-process |
| `shutdown` (WebKit) | destroy view, retire via coordinator |
| `close_all` | close every tracked window (WebKit close path) |
| `prune_deleted` | stop tracking on row deletion |

No other path touches `runtimes`.

---

## 13. Remaining Low and Informational findings

| ID | Present? | Status | Affects readiness? |
|---|---|---|---|
| M8-L1 banner not cleared by a successful load | yes | `Loaded` still does not hide it; `start_runtime` and the Reload button do | cosmetic; must stay open |
| M8-L2 debounce counts non-consecutive empty polls | yes | resets at the limit and on `Running`; two empty polls need not be consecutive | a transient `xprop` skip can still bounce `Active→Idle→Active`; Low |
| M8-L3 fmt/clippy gates | yes, improved | fmt 105 hunks in 9 files (was 107); clippy has one pre-existing error | tooling debt; make skips both |
| M8-L4 startup test hooks in release | yes | inert unless the env var is set | acknowledged; Low |
| M8-L5 newer schema accepted | yes | `migrations::run` still does not compare `user_version` to the newest migration | downgrade risk; Low, needs a later phase |
| M8-L6 engine dir symlink | yes | `ensure_private_dir` follows a link inside the 0700 profile | same-user only; Low |
| M8-L7 documentation stale | yes, worse | STATUS ends at M7 (200/199, 18 Chromium, 12 WebKit, no lock, no M8) | see §14 |
| M8-L8 delete leaves coordinator/episode entries | yes | `prune_deleted` still does not clear `coordinator` or `monitor_episode` | bounded by deleted apps per process; Low |
| M8-L9 unused lifecycle/UI surface | yes | `transition_allowed`, `clear_retained`, `open_count` have no production callers | informational in practice |
| M8-I1 secondary GLib activate warning | yes | unchanged; behaviour correct | informational |
| M8-I2 superseded episode counter | yes | unchanged; bounded and unreachable in production | informational |
| **M83-L1** lock file can be unlinked/replaced by another process | new | inode-based lock; requires write access to the data dir; no NEXUS or alias path does it | Low, documented boundary |
| **M83-I1** retries probe on the main context | new | one synchronous probe per due attempt, bounded to 12; no measured worst case | informational; no new class of stall |
| **M83-I2** episode counter advance | reclassified from M8-I2 | no state effect | informational |

Open counts after this audit: Critical 0, High 0, Medium 0, **Low 10**,
**Informational 3**. No Low item is a correctness defect in a supported flow.
L5 (newer schema) and L6 (engine-dir symlink) are the two worth scheduling.

---

## 14. Documentation discrepancies

| Document | Claim | Current reality |
|---|---|---|
| `docs/STATUS.md` | "Last updated 2026-12-11"; latest phase M7; 200/199 headless; 18 Chromium; 12 WebKit; no ownership lock | M8, M8.1, M8.2 are absent; actual 214/213, 27 Chromium, 15 WebKit; process ownership exists; M0–M8.2 are uncommitted |
| `docs/STATUS.md` "Blockers" | "hard-killing NEXUS … next open records `Crashed → Recovering` rather than reconciling at startup" | startup reconciliation exists and adopts; the sentence is stale |
| `docs/STATUS.md` "In progress" | "M0–M7 are complete and uncommitted" | also M8, M8.1, M8.2 |
| `nexus/docs/ARCHITECTURE.md` | `AppContext::build` calls `reconcile`; no ownership lock, no retry | true for reconcile; missing the lock, `build_with_ownership`, `RuntimeOrigin` and the retry |
| `nexus/docs/LIFECYCLE.md` | startup reconciliation described once | missing retry, adoption origin and the 15 s spawn-only deadline |
| `docs/MEMORY.md` | M7 single-instance section only | missing the cross-session lock and its boundary |
| `nexus/docs/DATABASE.md` | "append `003_*.sql`" | schema v3 exists (carried from M8-L7) |
| `ui/empty_state.rs:10`, `ui/dashboard.rs:83` | "Phase 1 … placeholder" | real dashboard (carried) |

The M8.2 report itself states 214/213, 15 and 27/27 and matches this audit.
Documentation is stale, not wrong about behaviour that existed at the time. It
must be updated before any release; not in this phase.

---

## 15. Validation results and flakiness record

Environment for all runs: `/home/derka/Documents/Proj/light/nexus`,
`CARGO_HOME=/home/derka/freebuff4/.cargo`, `CARGO_NET_OFFLINE=true`,
`TMPDIR=$PWD/target/test-tmp`, `DISPLAY=:0`. WebKit also uses
`WEBKIT_DISABLE_DMABUF_RENDERER=1`. No tool was installed.

| Command | Exit | Result |
|---|---|---|
| `cargo test --locked` | 0 | **214 passed**: 153 lib + 8 + 17 + 8 + 5 + 15 + 8 |
| `cargo test --release --locked` | 0 | **213 passed**: 152 lib + 61 integration |
| `cargo test --locked --test webkit_graphical -- --ignored --test-threads=1 --nocapture` | 0 | **15 test(s) passed** |
| `cargo test --locked --test chromium_graphical -- --ignored --test-threads=1 --nocapture` ×3 | 0,0,0 | **27/27** each |
| `cargo check --locked --all-targets` | 0 | clean |
| `cargo build --locked` | 0 | clean |
| `make check` (project root) | 0 | lint OK; fmt/clippy SKIPPED (not on that PATH); app/harness tests pass |
| `cargo clippy --locked --all-targets --all-features -- -D warnings` | 101 | only `assertions_on_constants` at `src/core/app_registry.rs:785:23` (pre-existing M8-L3) |
| `cargo fmt --check` | 1 | **105 hunks**: 20 `chromium/mod.rs`, 8 `owner.rs`, 1 `process.rs`, 5 `app_registry.rs`, 19 `coordinator.rs`, 5 `app_window.rs`, 41 `chromium_graphical.rs`, 1 `registry_tests.rs`, 5 `webkit_graphical.rs` |

Logs: `/tmp/m83_{debug,release,webkit,chromium_1..3,check,build,clippy,fmt,make}.log`.
The Chromium logs show the lock acquired before migrations, the contention warn
with its path, and re-acquisition after the owner exits.

Flaky runs in this audit: none. Preserved earlier failures: the M8 run-2
`MultipleCandidates` failure (M8 report), the M8.2 pre-fix `Error`/`Recovering`
failure, and the two M8.2 test-logic failures. Six consecutive green full
Chromium runs after the retry.

---

## 16. Open risks and operational boundaries

1. **The real Chrome transient** (§6.4): the exact two-main window is not
   reproduced. The retry is bounded and cannot adopt wrong. Residual risk:
   startup adoption may still be missed when ambiguity outlives 6 s; the user
   gets a warning and can open the app.
2. **Lock bypass by deletion** (M83-L1): requires another process with write
   access to the data directory. Not reachable via paths, symlinks or D-Bus
   sessions. Supported domain: one local data directory controlled by NEXUS and
   its user.
3. **Network filesystems** are unsupported; `flock` semantics are not
   guaranteed there.
4. **In-process multi-context sharing**: two contexts in one process share the
   claim. Not a production configuration.
5. **Newer schema accepted** (L5): a downgrade can run against an unknown
   schema. This is the most important remaining Low finding.
6. **Main-context retries** add up to ~6 s of repeated synchronous probes at
   startup; unmeasured, and no worse per attempt than the existing startup
   pass.
7. **Docs are stale** (§14); they must be updated before a release.
8. **Deleting an application does not close its Chromium browser**, and
   profiles are never deleted. This is the documented contract, not a defect.

No Critical or High risk remains. The ownership and lifecycle invariants hold in
the supported environment.

---

## 17. Final readiness recommendation

Ready for the next implementation stage, with two conditions that do not block a
code review:

1. Update `docs/STATUS.md`, `nexus/docs/{ARCHITECTURE,LIFECYCLE}.md` and
   `docs/MEMORY.md` to the M8.2 state (counts 214/213, 27/15, the ownership
   lock, retry bounds, `RuntimeOrigin`).
2. Keep L5 (newer database schema) and L6 (engine-dir symlink) on the next
   phase's list; do not treat them as closed.

Recommended next phase: **M9 capability work** (the remaining 2B items such as
window close/focus for Chromium, download/permission UI, and profile handling),
with the above documentation update as its first task. No further remediation
of the six M8 findings is required. A separate M8.4 is not needed.
