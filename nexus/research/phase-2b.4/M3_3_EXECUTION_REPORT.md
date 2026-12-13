# NEXUS Phase 2B.4 — M3.3 Execution Report

**Scope:** Chromium process ownership, X11/XWayland attribution, singleton-lock
ownership and stale recovery, coordinator integration through `observe` and
`accept_for`, startup reconciliation and adoption, terminal-`Error` recovery, and
real crash/restart acceptance.

**Operative contract:** `M3_1_CONTRACT_AMENDMENT.md` (supersedes conflicting
`M3_ARCHITECTURE_AUDIT.md` text), implemented on the M3.2 coordinator.

**Verdict:** **PASS** — headless and graphical suites green, real SIGKILL/restart
acceptance executed successfully; deviations and carried-open items are listed in
§14.

---

## 1. Baseline Git state

Recorded before any edit, from `nexus/`.

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged | none |
| Unstaged (pre-existing M0–M2.1) | `research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md`, `src/core/app_registry.rs`, `src/core/mod.rs`, `src/database/repositories.rs`, `src/error.rs`, `tests/registry_tests.rs` |
| Untracked (pre-existing) | M0_B, M1, M1.1, M1.2, M2, M2.1, M3.1, M3.2 reports, `M3_ARCHITECTURE_AUDIT.md`, `src/core/coordinator.rs` |

Host and graphical environment:

| Item | Value |
|---|---|
| Session | `XDG_SESSION_TYPE=wayland`, `DISPLAY=:0` (XWayland), `WAYLAND_DISPLAY=wayland-0` |
| X11 tools | `/usr/bin/xwininfo`, `/usr/bin/xprop` present; `xwininfo -root -children` succeeds on `:0` |
| Chrome | `/usr/bin/google-chrome` — **Google Chrome 158.0.8127.107** |
| Brave | `/opt/brave.com/brave/brave` — **Brave Browser 158.1.100.62** |
| Toolchain | `rustc`/`cargo` 1.93.1; `rustfmt` and `clippy` not installed |
| Build env | `CARGO_HOME=/home/derka/freebuff4/.cargo`, `CARGO_NET_OFFLINE=true` |

Previous counts: lib 105 (debug) / 104 (release), integration 61, graphical
Chromium 10, graphical WebKit 8. No file was staged, committed, amended, rebased,
reset, stashed, pushed, or switched.

---

## 2. Files changed

| File | Change | Why |
|---|---|---|
| `src/chromium/owner.rs` | **new**, 888 lines (≈390 production, ≈490 fixture tests) | E1–E6 ownership taxonomy, lock classification, capability/attribution mapping, complete/incomplete evidence, the ten-fixture matrix |
| `src/chromium/mod.rs` | 1289 → 1987 lines | probe-first request path, worker `Probe`/`Launch`/`Scan`, `observe`/`accept_for` routing, startup reconciliation, §5.5 re-bind, X11-failure isolation |
| `src/chromium/process.rs` | 556 → 628 lines | `enumerate_checked` (listing failure ≠ empty), `liveness` (Alive/Dead/Unknown), public `state` for zombie detection, `pid_exists` |
| `src/application.rs` | +4 lines | `ChromiumHost::reconcile()` at startup, before any recovery write is possible |
| `tests/chromium_graphical.rs` | 1414 → 1684 lines | adoption-without-crash history gate, SIGKILL/restart acceptance, unverifiable-lock refusal, windowless adoption expectation |
| `research/phase-2b.4/M3_3_EXECUTION_REPORT.md` | new | this report |

Key locations:

| Item | Location |
|---|---|
| `WindowEvidence` (Complete / Unavailable) | `owner.rs:50` |
| `OwnerSample` (verified lock sample) | `owner.rs:100` |
| `LockState` | `owner.rs:127` |
| `EvidenceSource` / `LiveSource` | `owner.rs:157`, `:175` |
| `Inspection` + launch/adoption permission | `owner.rs:208` |
| `inspect` | `owner.rs:259` |
| `classify_lock` | `owner.rs:392` |
| `enumerate_checked` / `liveness` / `state` | `process.rs:161`, `:202`, `:123` |
| worker `probe` / `launch` / `scan` | `mod.rs:369`, `:414`, `:496` |
| `reconcile` | `mod.rs:731` |
| `apply_probe` / `apply_plan` / `bind` / `spawn` | `mod.rs:1123`, `:1193`, `:1243`, `:1310` |
| `record_observation` / `rebind` / `note` | `mod.rs:1527`, `:1649`, `:1688` |
| `classify_scan` | `mod.rs:1757` |
| startup reconciliation hook | `application.rs:68` |

No other production file was touched.

---

## 3. Process identity model and evidence rules

`ProcessIdentity { pid, start_ticks }` remains the only identity trusted across
time (`/proc/<pid>/stat` field 22). Classification requires **all** of:

1. the PID still reports the same start ticks (else it is not the same process);
2. `/proc/<pid>/cmdline` carries the application's exact `--user-data-dir`
   (token-boundary match, both NUL- and space-separated forms);
3. no `--type=` child marker;
4. `/proc/<pid>/exe` resolves to a browser basename of the expected brand;
5. the process is not a zombie.

| Class | Evidence | Result |
|---|---|---|
| E1 verified owner | all five above | `LiveWindow { n }` / `LiveWindowless` |
| E2 verified dead owner | PID absent, start ticks changed from a verified sample, or an unreaped zombie | `NoRuntime` + stale lock; launch allowed if the rest is complete |
| E3 conflicting identity | two start times for one PID inside one inspection | `Uncertain { ConflictingIdentity }` |
| E4 incomplete evidence | `/proc` unlistable, window enumeration failed, lock unreadable, or a candidate's ownership unreadable | `Uncertain { EvidenceUnavailable }` / `{ AttributionUnavailable }` |
| E5 live owner, unverified | marker present but executable unreadable, or lock names a live PID with no positive verification | `Uncertain { CandidateUnproven }` / `{ SingletonOwnerUnverified }` |
| E6 verified foreign | another profile's marker, a `--type=` child, a readable launcher shell | not a candidate; excluded from counts |

Rules enforced by construction:

* Nothing is identified by PID, executable name, window title, WM_CLASS or the
  mere existence of a lock.
* A readable executable that is not the browser is a **launcher**, not an owner
  candidate. Brave's `/bin/bash` wrapper would otherwise make every Brave
  application permanently `Uncertain`; only an *unreadable* executable is E5.
* Two or more E1 candidates → `Uncertain { MultipleCandidates }`; the whole slice
  is used, never `first()`.
* Each owner's start ticks are re-read inside the same inspection; disagreement
  is E3 and nothing is derived from either half-snapshot.
* A process that exits between reads is dropped; if the rest of the probe is
  complete the result is established absence, never a panic or a claim of
  ownership.

---

## 4. Singleton-lock classification

The lock is a symlink to `<hostname>-<pid>`. `singleton_lock_owner` is unchanged;
the classification is new.

| Lock state | Classification | Launch | Adoption |
|---|---|---|---|
| path absent | `Absent` | permitted if the probe is otherwise complete | n/a |
| owner PID absent | `DeadOwner` (verified dead) | permitted | n/a |
| owner PID exists with different ticks than a **verified** sample | `ReusedOwner` (verified dead owner, PID reused) | permitted; the new PID is classified from scratch | never through the lock |
| owner PID exists, same ticks as the verified sample | `VerifiedOwner` | not applicable (an owner exists) | via E1 only |
| owner PID is a zombie | `DeadOwner` | permitted | n/a |
| owner PID live, no marker, no sample | `UnverifiedOwner` | **refused** (`SINGLETON_OWNER_UNVERIFIED`) | refused |
| lock target not `<host>-<pid>` | `Malformed` | **refused** (`EVIDENCE_UNAVAILABLE`) | refused |
| lock unreadable | `Unreadable` | **refused** | refused |
| PID exists, ticks unreadable | `Unreadable` | **refused** | refused |

A sample is recorded **only** when the lock owner was positively verified for this
application (E1 and the lock names that PID); a sample from an unverified sighting
can never authorise stale recovery. The sample is process-local: after a restart
a live unverifiable owner stays `Uncertain` (conservative, M3.1 §4.1). Lock
evidence is never deleted, replaced, or "cleaned" by NEXUS; Chromium recovers its
own stale lock on the next launch.

**Zombie correction (verified against a real SIGKILL).** A killed Chrome under its
wrapper remains an unreaped zombie with the same PID and start time. Treating that
as a live owner made every post-crash scan `Uncertain` and the row never reached
`Crashed` — observed on the first acceptance run. A zombie owns nothing, so it is
E2. This is a contract clarification, not a relaxation: the process cannot be
alive by `/proc/<pid>/stat` state `Z`.

---

## 5. X11 capability and attribution behavior

* The capability test is a **successful `x11::list_windows()`**, not `DISPLAY`
  being set.
* `WindowEvidence::Complete(vec![])` is real evidence of no attributed window;
  `WindowEvidence::Unavailable(NoDisplay)` → `Uncertain { AttributionUnavailable }`;
  `Unavailable(Tool/Failed)` → `Uncertain { EvidenceUnavailable }`.
* Incomplete enumeration never yields `LiveWindow`, `LiveWindowless` or
  `NoRuntime`, so no launch, adoption, transition, token allocation or retirement
  happens.
* The adapter's scan mapping is pure (`classify_scan`) and returns **no event** on
  a failed enumeration; `empty_polls` is only incremented by a *successful* empty
  enumeration. The old debounce path (`X11Error → empty vec → Idle`) is gone.
* Attribution requires `_NET_WM_PID == verified owner`, a NORMAL window (or the
  size fallback when no type is set) and a matching `WM_CLASS`.
* A verified process whose enumeration succeeds with zero windows is
  `LiveWindowless` → `Track`, never a spawn and never `Unloaded`.

Native Wayland: if the enumeration cannot succeed (no `DISPLAY`, no
`x11-utils`), the request is refused with `ATTRIBUTION_UNAVAILABLE`, no process is
started, and nothing is claimed as tracked. On this host XWayland answers on
`:0`, so native-Wayland refusal was exercised only through fixtures.

---

## 6. Coordinator integration

Everything goes through the M3.2 boundary; no direct state write or token-map
mutation remains.

**Request path** (`open`):

```text
worker probe (process + lock + window evidence)
  → owner::inspect → Presence + verified identity + windows
  → decide(state, Chromium, Request { Open, presence })
  → registry.commit_plan(app, steps)                 (durable, or nothing)
  → coordinator.accept(committed, decision)          (allocates at most one token)
  → Action::Spawn → worker Launch (process starts here, token already bound)
  | Action::Track → bind verified runtime, start nothing
  | Action::None  → nothing
  | Refused       → one problem; a tracking refusal still binds the live runtime
```

**Observation path** (scan, launch result, timeout, failure):

```text
classify_scan / launch outcome → Observation
  → observation_is_supported(Chromium, _)          (layer 1, adapter)
  → coordinator.observe(&token, state, Chromium, _) (layer 2: token then engine)
  → registry.commit_plan(...)
  → coordinator.accept_for(&token, identity, committed, decision)
  → note(): phase update, or entry release on a terminal state
```

Guarantees preserved and re-tested:

* Token-free decision making: `decide` is still pure and never sees a generation.
* Receipt validation precedes allocation/retirement (`accept_inner`).
* Retirement is generation-bound (`accept_for`) — a delayed callback cannot
  retire a newer token; a stale token is rejected before any read or write and
  only its **own** runtime entry is dropped.
* `Idle` never retires. Terminal set is `Unloaded | Crashed | Error`.
* A failed `commit_plan` keeps the token **and** the runtime entry so the next scan
  retries the same evidence.
* Engine filtering is two-layered (`observation_is_supported` + `observe`);
  `decide_observed` stays total.
* `Uncertain` produces zero transitions, `Intent::None`, one problem, no token
  allocated or retired, identity preserved, and a later probe may resolve it.
* Problems are de-duplicated per application by title, so a 1 Hz scan does not
  repeat the same dialog (O1).
* `LastKnownRuntime` is fed with `RuntimeIdentity { handle = pid, incarnation =
  start_ticks }`, so a later probe can revalidate the process instead of relying
  on a PID.

---

## 7. Startup reconciliation and adoption

`AppContext::build` calls `ChromiumHost::reconcile()` **before** any recovery
transition can exist. Per Chromium row in `Launching|Recovering|Active|Idle|
Unloading`:

```text
probe (read-only, synchronous, no GTK)
  → decide(state, Chromium, Reconcile { presence })
  → commit_plan → accept
```

* Positively attributed runtime → `Track`; `Active`/`Idle` adoption uses a
  **zero-step** plan, `Launching`/`Recovering` records `Active`. No `Crashed`, no
  `Recovering`, no `Spawn`, no duplicate process, fresh process-local generation.
* Verified windowless runtime → `Idle` (or unchanged `Idle`) and the runtime is
  bound and monitored; the process is kept.
* `Uncertain` → no transitions, no token, one logged problem; a later probe may
  resolve it.
* Runtime really gone → the factual `Unloading → Unloaded` tail is recorded (the
  spawn tail is truncated by `decide_reconcile`), never a crash.
* `Crashed`/`Unloaded`/`Error`/`Installed` rows are deliberately not probed at
  startup: re-binding a terminal row stays an explicit user action (M3.1 §5.2.7).

`entry_transitions` is deleted, so the old pre-probe `[Crashed, Recovering]` write
for an `Active` row no longer exists anywhere.

---

## 8. Terminal Error recovery

| Step | Behaviour |
|---|---|
| Terminal evidence | launch failure, startup/request timeout, or process exit |
| Commit | `commit_plan` first; `Err` keeps the token and the runtime entry |
| Accept | `accept_for` validates the receipt, then retires exactly the origin generation |
| Identity | `LastKnownRuntime { retired_generation, identity }` stored atomically with retirement |
| Adapter | runtime entry removed **after** `accept_for` returns; the browser is never signalled |
| Old callbacks | `observe` rejects the retired generation before any read/write |
| Later request, ownership confirmed | §5.5 re-bind `[Launching, Active]` + `Track`, fresh generation |
| Later request, uncertain | `Refused` with one problem; no duplicate launch; identity retained |
| Later request, verified dead | normal recovery spawn (`Recovering`) |
| Persistence failure | old token and entry preserved; the 1 Hz scan is the retry clock |

The `Error` plan does not imply the process is gone: `SIGKILL`, a 15 s
windowless launch, and a failed spawn all retire the token while the identity
survives. If a tracked runtime later shows its window while the row is
`Unloaded`/`Error`, the adapter re-binds it through the same §5.5 row with a fresh
generation (O5's narrow resolution); if it exits on a terminal row, the adapter
releases its entry without inventing a second terminal write.

---

## 9. Fixture matrix and outcomes

Deterministic, headless, no browser, no sleep, no privilege
(`owner.rs` tests). Every row asserts classification, launch permission, adoption
permission, evidence retention and transition permission.

| # | Fixture | Presence | Launch | Adopt | Evidence | Transition |
|---|---|---|---|---|---|---|
| 1 | owner PID absent | `NoRuntime` | yes | no | lock sample kept | yes |
| 2 | verified owner alive, window | `LiveWindow {1}` | no | yes | sample recorded | yes |
| 3 | dead owner with recorded sample | `NoRuntime` | yes | no | sample kept | yes |
| 4 | ticks changed after verified sample | `NoRuntime` | yes | no | new PID not adopted | yes |
| 5 | live PID, no marker | `Uncertain SingletonOwnerUnverified` | no | no | sample untouched | no |
| 6 | live PID, conflicting marker | `Uncertain SingletonOwnerUnverified` | no | no | nothing adopted | no |
| 7 | PID reused by another executable | `NoRuntime` | yes | no | old sample not reused | yes |
| 8 | `/proc` unlistable | `Uncertain EvidenceUnavailable` | no | no | n/a | no |
| 9 | marker present, executable unreadable | `Uncertain CandidateUnproven {1}` | no | no | counted as unproven | no |
| 10 | malformed / unreadable lock | `Uncertain EvidenceUnavailable` | no | no | lock untouched | no |
| 11 | sample for a different PID | `Uncertain SingletonOwnerUnverified` | no | no | sample not applied | no |
| 12 | two verified owners | `Uncertain MultipleCandidates {2}` | no | no | none chosen | no |
| 13 | two start times in one inspection | `Uncertain ConflictingIdentity` | no | no | snapshot discarded | no |
| 14 | window capability unavailable | `Uncertain AttributionUnavailable` / `EvidenceUnavailable` | no | no | identity kept for the live owner | no |
| 15 | verified windowless owner | `LiveWindowless` | no | yes | sample recorded | yes |
| 16 | readable wrapper (Brave) | `NoRuntime` | yes | no | not a candidate | yes |
| 17 | zombie lock owner | `NoRuntime` | yes | no | stale lock | yes |
| 18 | windows of another PID / MENU | not attributed | — | — | only the owner's NORMAL window | — |

Scan-mapping tests (headless, in `chromium/mod.rs`): failed enumeration never
becomes `Idle` across `3 × EMPTY_POLL_LIMIT` rounds; complete-empty produces
`EmptyPoll`; a later window activates an `Idle` runtime; a dead process outranks
window evidence and is never `Uncertain`; `Liveness::Unknown` and uncertain scan
evidence produce no observation.

---

## 10. Unit / integration / debug / release results

| Check | Result |
|---|---|
| `cargo test --locked` (debug) | **PASS** — 188 tests: 127 lib + 61 integration |
| `cargo test --locked --release` | **PASS** — 187 tests: 126 lib + 61 integration |
| `cargo test --locked --lib` growth | 105 → **127** (+22: 17 owner fixtures, 1 process liveness, 4 net scan-mapping after removing 2 `entry_transitions` tests) |
| `cargo test --test chromium_graphical` (no `--ignored`) | PASS — 13 skipped by design |
| `cargo check --locked --all-targets` | **PASS** — no warnings |
| `cargo build --locked` | **PASS** |
| `make check` (repo root) | **PASS**, exit 0 |
| `cargo fmt --check` | **NOT RUN** — `rustfmt` is not installed |
| `cargo clippy --all-targets -- -D warnings` | **NOT RUN** — `clippy` is not installed |

Debug/release lib delta (127 vs 126) is the pre-existing M2.1
`debug_assertions`-only test, unchanged by this phase. `make check` reports
`fmt: SKIPPED`, `clippy: SKIPPED`, `lint: python and bash syntax OK`.

---

## 11. Graphical test results

Command: `DISPLAY=:0 cargo test --locked --test chromium_graphical -- --ignored
--test-threads=1` (real Chrome 158 and Brave 158, disposable profiles under
`/tmp`, a local HTTP server, no personal profile).

**13/13 PASS**, run twice (before and after the final observation-path change):

| Test | Outcome |
|---|---|
| `chrome_window_is_attributed_and_a_normal_close_is_unloaded` | ok — Active → close → `Unloading, Unloaded` (2-step plan) |
| `brave_wrapper_is_not_the_runtime_identity` | ok — wrapper alive, never the identity |
| `a_second_launch_does_not_create_a_second_instance` | ok — tracked → no-op |
| `crash_is_distinguished_and_recovery_reuses_the_profile` | ok — Crashed, token retired, identity retained, recovery Active |
| `two_applications_keep_their_storage_separate_across_restarts` | ok |
| `a_restarted_nexus_adopts_the_running_window` | ok — adopted, same PID |
| `deleting_an_application_drops_tracking_and_keeps_the_profile` | ok |
| `a_restart_adopts_without_writing_a_false_crash` (new) | ok — history byte-identical across restart, tracked, same PID, fresh token, later close still ends normally |
| `a_restarted_nexus_recovers_a_killed_browser_exactly_once` (new) | ok — see §12 |
| `an_unverifiable_lock_owner_refuses_the_launch` (new) | ok — synthetic lock naming a live foreign PID: nothing written, nothing spawned, evidence retained, second request refused again |
| `a_windowless_browser_is_idle_and_a_later_kill_is_crashed` | ok |
| `a_clean_browser_exit_after_idle_is_unloaded` | ok |
| `a_restarted_nexus_does_not_duplicate_a_windowless_browser` | ok — **expectation updated**: startup reconciliation now *adopts* the verified windowless runtime (previously refused it), state stays `Idle`, one process, same PID |

---

## 12. Real SIGKILL / restart test evidence

`a_restarted_nexus_recovers_a_killed_browser_exactly_once`, application
`f704e7bf-9086-4ecf-998b-8867d0384137`, profile
`/tmp/nexus-2b3-chrome-kill-restart-*/data/profiles/*/chromium`:

1. Launch → probe → committed `Launching` (1 step) → spawn
   (`/usr/bin/google-chrome`, Chrome 158.0.8127.107) → committed `Active` (1 step).
2. Recorded identity: main PID + start ticks; window attributed
   (`chrome_window_is_attributed…` asserts one NORMAL window); lock names that PID;
   history `[…, Active]`.
3. Test process sends `SIGKILL` to the recorded main PID (NEXUS never signals).
4. Observation: verified dead → committed `Crashed` (1 step) at 09:34:50.107;
   `runtime released; its identity stays with the coordinator` at 09:34:50.107.
   Assertions: `current_token == None`, `last_known_identity == Some(killed)`,
   `!is_tracked`.
5. Restart NEXUS (`AppContext` over the same data dir) at 09:34:50.125: history
   unchanged (row `Crashed` is not probed); state `Crashed`; 0 browser processes.
6. `open` → probe (`NoRuntime`, lock `DeadOwner`, verified dead by PID absence) →
   committed `Recovering` (1 step) at 09:34:50.380 → exactly **one** new browser
   process, identity ≠ the killed one, `main_process` equals it → committed
   `Active` (1 step) at 09:34:51.655.
7. Close window → committed `Unloading, Unloaded` (2 steps) at 09:34:52.453.
8. No unrelated host process adopted, tracked or signalled; `kill_strays` found
   only this test's own child processes after the run.

Restart while alive (`a_restart_adopts_without_writing_a_false_crash`): the
persisted history is compared before and after `AppContext::build` and is
identical; state stays `Active`; the runtime is tracked with the same PID; a token
exists in the new process; exactly one browser process; a later window close still
ends `Unloaded`.

---

## 13. WebKit regression

Read-only; no WebKit source, UI or test was modified.

| Check | Result |
|---|---|
| `cargo test --locked --test webkit_tests` | **PASS** — 8/8 |
| `DISPLAY=:0 cargo test --locked --test webkit_graphical -- --ignored --test-threads=1` | **PASS** — 8/8 |

The WebKit graphical run includes restart persistence, profile isolation,
multi-application windows, activation/unload/reopen, network failure + retry,
web-process crash recovery, local-file refusal and the PSS/launch measurement.
WebKit rows are never probed by `reconcile` and never receive a Chromium
observation.

---

## 14. Deviations and unresolved issues

### 14.1 Deviations (documented, not silent)

1. **New module `src/chromium/owner.rs`.** M3.1 §9 allowed
   `chromium/{process,x11,mod}.rs`. The taxonomy, lock classification and the
   injectable `/proc` boundary are large and testable on their own; keeping them
   in `mod.rs` would have mixed probe policy with GTK routing. No other module
   gained production code.
2. **A zombie lock owner is verified dead (E2).** Found by the real SIGKILL gate:
   Chrome's killed main process stays an unreaped zombie with the same PID and
   start ticks, so a strict "PID exists ⇒ live owner" reading made one crash
   unrecoverable. A `Z` state owns nothing; this is recorded as the clarification.
3. **Reconciliation runs in `AppContext::build`.** The permission was
   "`src/application.rs` (reconcile only)"; one call was added. Probing is
   synchronous and read-only (one `/proc` walk + one window enumeration) and
   happens before the GTK loop starts.
4. **`ChromiumHost` owns its coordinator.** A shared coordinator would also need
   `RefCell` and would let a Chromium observation allocate for an app WebKit
   owns; per-engine isolation is equivalent while an app has one engine. M3.4
   must not assume it can share this instance — a shared coordinator belongs to
   the application context and is M3.4's decision.
5. **Discovery failure is not a state write.** A browser that cannot be resolved
   now produces `ProbeUnavailable`, a specific user-facing message and no
   transition. The old code recorded `Error` through `fail()`, which would have
   bypassed the decision table.
6. **`Installed`/`Unloaded`/`Error` + `LiveWindowless` is tracked in `Idle`
   phase.** The plan is `Refused` with a tracking token and zero transitions
   (M1.2 row), so the row is not rewritten; the runtime is monitored and the
   seat is not a leak: an appearing window re-binds via §5.5, an exit releases
   the entry.
7. **Problem deduplication by title per application** (closes O1 for the scan
   loop). Distinct reasons still report once each.
8. **`process::is_alive` kept** as the boolean wrapper for existing callers and
   tests; all ownership decisions use `liveness`/`zombie`.

### 14.2 Unresolved (carried, none blocks PASS)

* **O2** lock sample lifetime: kept until the application is deleted or a new
  verified owner supersedes it; not persisted, so a restart is conservative.
* **O3** `Uncertain` blocks `Recover` indefinitely, by policy.
* **O4** `Installed + LiveWindow` remains `RUNTIME_NOT_ADOPTED`.
* **O5** `Error`/`Unloaded` + windowless runtime stays display-stale (`Error`
  row, `Idle` phase) until a window appears; then it re-binds. No `Error → Active`
  edge was invented.
* A deleted application's coordinator token is not retired (no coordinator API
  for deletion); the entry is process-local and replaced by the next accepted
  request.
* The native-Wayland refusal path is covered by fixtures only: this host has
  XWayland on `:0`. No `DISPLAY`-less graphical gate was run.
* `fmt`/`clippy` unavailable; formatting was kept manually consistent.
* The release graphical suite was not re-run (headless release covers the
  classification and coordinator paths; the graphical suite ran in debug twice).

---

## 15. Prohibited scope confirmation

| Prohibited item | Status |
|---|---|
| WebKit implementation or tests | not changed (`src/webkit.rs`, `tests/webkit_graphical.rs` untouched) |
| GTK / dashboard / UI redesign | not changed (`src/ui/**` untouched) |
| Schema or migration changes | none |
| New dependencies | none (`Cargo.toml`/`Cargo.lock` untouched) |
| Tokio / async runtime | none; still one worker thread + GLib context |
| Remote debugging / `--no-sandbox` / shell launch | `launch_args` unchanged and re-tested |
| NEXUS terminating a process | none; kill only in the test harness as a stimulus |
| Unmanaged launch without attribution | impossible: `Spawn` requires `NoRuntime`, which requires a successful enumeration |
| Branch/commit/stash/rebase/reset/push | none |
| Installing packages or toolchains | none |

Per-application profile isolation, PID-reuse protection, `Idle` vs `Unloaded`
semantics, and the M1/M2/M3.2 coordinator contracts are preserved; the M1 `accept`
path is still token-less and retirement remains on `accept_for`.

---

## 16. Final Git state

Same branch and HEAD as baseline: `feat/phase-1-foundation`,
`263a7e8cd44f26f1ae7a1367f7ea69d518321545`. Nothing staged; no commits, amend,
rebase, reset, stash, push or branch change.

| Kind | Files |
|---|---|
| Modified (this phase) | `src/chromium/mod.rs`, `src/chromium/process.rs`, `src/application.rs`, `tests/chromium_graphical.rs` |
| New (this phase) | `src/chromium/owner.rs`, `research/phase-2b.4/M3_3_EXECUTION_REPORT.md` |
| Modified (pre-existing M1.2/M2, untouched) | `research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md`, `src/core/app_registry.rs`, `src/core/mod.rs`, `src/database/repositories.rs`, `src/error.rs`, `tests/registry_tests.rs` |
| Untracked (pre-existing) | `M0_B`, `M1`, `M1.1`, `M1.2`, `M2`, `M2.1`, `M3.1`, `M3.2` reports, `M3_ARCHITECTURE_AUDIT.md`, `src/core/coordinator.rs` |

`docs/STATUS.md` and `docs/MEMORY.md` were **not** updated: the phase's
deliverables are the execution report and additive audit amendments, and the
mission forbids commits; the handoff docs are left for the commit step.

No browser, `WebKitWebProcess` or `--user-data-dir=/tmp/...` process was left
running after the suites (`pgrep` clean, `kill_strays` reported only the suite's
own children).

---

## 17. Verdict

**PASS.**

* Ownership classifications are exact and total: E1–E6, whole-slice candidates,
  per-app profile markers, PID + start ticks + executable + not-a-child, zombie
  handling, and a mid-inspection conflict that decides nothing.
* Stale recovery is authorised **only** by verified dead ownership (absent PID,
  changed ticks from a positively verified sample, or an unreaped zombie); a live
  unverified owner is `Uncertain` and a malformed lock is `Uncertain`.
* Incomplete attribution remains `Uncertain` and can never debounce into `Idle`,
  spawn, adopt, allocate or retire a token.
* Startup adoption produces no false `Crashed` and no duplicate launch; the
  history across a restart is byte-identical and a fresh process-local
  generation is bound.
* Terminal `Error`/`Crashed` retires the token only after a durable commit,
  preserves the verified identity, rejects old callbacks, and re-adopts a
  confirmed live process with a fresh generation.
* All deterministic tests pass (188 debug / 187 release), all 13 Chromium
  graphical tests pass, the real SIGKILL + restart acceptance passes, and the 8
  WebKit graphical regression tests remain green.

M3.4 has not been started. The additive audit clarification (zombie = verified
dead owner) is recorded in §4 above and in the module documentation; the
historical M3 documents were not rewritten.
