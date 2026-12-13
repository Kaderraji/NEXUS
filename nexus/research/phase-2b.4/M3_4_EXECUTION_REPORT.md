# NEXUS Phase 2B.4 — M3.4 Execution Report

**Scope:** WebKitGTK observation routing, generation-bound callbacks, token
retirement, `LastKnownRuntime` identity, startup behaviour and terminal-`Error`
recovery, implemented on the M3.2 coordinator.

**Operative contract:** `M3_1_CONTRACT_AMENDMENT.md` §6 and §9 (the WebKit row),
on the M3.2 coordinator. `M3_3_EXECUTION_REPORT.md` is the Chromium precedent.

**Verdict:** **PASS** — every WebKit lifecycle write goes through
`decide` → `commit_plan` → `accept`/`accept_for`; the token is retired only by a
committed terminal plan; a stale callback is dropped before the decision table.
The mission's `LiveWindow`/`LiveWindowless`/`Uncertain` presence requirements do
not apply to an embedded runtime and are recorded as a bounded interpretation in
§14, not silently implemented against the contract.

---

## 1. Baseline Git state

Recorded before any edit, from the repository root.

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged | none |
| Unstaged (pre-existing M0–M3.3) | `research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md`, `src/application.rs`, `src/chromium/mod.rs`, `src/chromium/process.rs`, `src/core/app_registry.rs`, `src/core/mod.rs`, `src/database/repositories.rs`, `src/error.rs`, `tests/chromium_graphical.rs`, `tests/registry_tests.rs` |
| Untracked (pre-existing) | M0_B, M1, M1.1, M1.2, M2, M2.1, M3.1, M3.2, M3.3 reports, `M3_ARCHITECTURE_AUDIT.md`, `src/chromium/owner.rs`, `src/core/coordinator.rs` |

Host and graphical environment:

| Item | Value |
|---|---|
| Session | `XDG_SESSION_TYPE=wayland`, `DISPLAY=:0` (XWayland), `WAYLAND_DISPLAY=wayland-0` |
| WebKitGTK | **2.52.6** (`pkg-config webkitgtk-6.0`), GTK **4.22.4** |
| X11 tools | `/usr/bin/xwininfo`, `/usr/bin/xprop` present (Chromium regression only) |
| Browsers | Google Chrome 158.0.8127.107; Brave 158.1.100.62 |
| Toolchain | `rustc`/`cargo` 1.93.1; `rustfmt` and `clippy` **not installed** |
| Build env | `CARGO_HOME=/home/derka/freebuff4/.cargo`, `CARGO_NET_OFFLINE=true` |

Previous counts: lib 127 debug / 126 release, integration 61, graphical Chromium
13, graphical WebKit 10 public tests (+2 internal child phases). No file was
staged, committed, amended, rebased, reset, stashed, pushed, or switched.

---

## 2. Files changed and rationale

| File | Change | Why |
|---|---|---|
| `src/ui/app_window.rs` | 530 → 768 lines | `Surface` stores the token and verified identity; `entry_state` and the direct `transition` helper are deleted; requests and observations are routed through the coordinator; shutdown routes the explicit window close |
| `src/core/coordinator.rs` | +`WindowClosed` (enum, engine matrix, three decision rows, tests) | The coordinator had no explicit WebKit window-close row; M3.4 owns `shutdown`, and truncating a spawn plan in the adapter would be a parallel writer |
| `src/application.rs` | +10 lines (the file's other +4 are the pre-existing M3.3 reconcile) | `AppContext` owns the WebKit coordinator (one per process, GLib main context only) |
| `tests/webkit_graphical.rs` | 1183 → 1487 lines | Two new graphical gates; the retry and crash tests now assert token retirement, retained identity and stale-callback rejection |
| `research/phase-2b.4/M3_ARCHITECTURE_AUDIT.md` | +41 lines, §12 appended | additive amendment for `WindowClosed` and the WebKit presence clarification; historical text untouched |
| `research/phase-2b.4/M3_4_EXECUTION_REPORT.md` | new | this report |

Key locations:

| Item | Location |
|---|---|
| `Surface.token` / `Surface.identity` | `app_window.rs:61`, `:65` |
| `request_runtime` | `app_window.rs:248` |
| `start_runtime` | `app_window.rs:342` |
| `handle_event` | `app_window.rs:465` |
| `observe` | `app_window.rs:521` |
| `record_runtime_end` | `app_window.rs:612` |
| `note` | `app_window.rs:639` |
| `shutdown` | `app_window.rs:675` |
| `Observation::WindowClosed` | `coordinator.rs:148`, matrix `:515`, rows `:814`, `:846`, `:872` |
| WebKit coordinator field | `application.rs:41` |

No Chromium, X11, GTK/dashboard, schema, repository or dependency file was
modified.

---

## 3. WebKit presence and observation mapping

`Presence` is produced only by a probe. An embedded WebKit runtime has nothing
to probe: the `WebSurface` owns the only `WebRuntime`, `WebRuntime::open` is
synchronous, and the runtime is destroyed with the window. The adapter therefore
presents exactly one presence, and the coordinator already enforces it:

| Evidence | Mapping | Why |
|---|---|---|
| no runtime attached to the surface, before a build | `NoRuntime` | the runtime can only exist as this window's own view; absence is established by adapter ownership, not by a process scan |
| any other presence on a WebKit request | `UNSUPPORTED_EVIDENCE` refusal | M3.1 §6: `Uncertain` (and every probe result) for WebKit is an adapter contract violation; `decide_request` rejects it before anything is written |

`LiveWindow`, `LiveWindowless` and `Uncertain` are not produced for WebKit. That
is not an omission in the adapter: an embedded view **is** its window, so a
windowless live runtime cannot exist, and a failure to create the view is a
synchronous `Err`, not uncertain evidence. Producing those presences would
require inventing a second, non-contract state machine.

Observations actually emitted, and their committed rows (all WebKit-only):

| Observation | Source | Launching/Recovering | Active/Idle | Terminal rows |
|---|---|---|---|---|
| `LoadFinished { url_ok: true }` | main-frame `Finished`, `http`/`https` | `Active` | nothing | nothing |
| `LoadFinished { url_ok: false }` | the internal `about:blank` finish | nothing | nothing | nothing |
| `LoadFailed { message }` | `load-failed` | `Error` | nothing | nothing |
| `RuntimeEnded { clean: Some(false) }` | `web-process-terminated` with a failure reason | `Error` | `Crashed` | nothing |
| `WindowClosed` (**new**) | `close-request`, after the last load | `Error` (the launch never completed) | `Unloading`, `Unloaded` | nothing |

`WindowGone`, `LaunchAccepted`, `LaunchFailed` and `WindowAttributed` are never
emitted by this adapter. `TerminatedByApi` is ignored: it is the end NEXUS asked
for, not a crash.

`NoRuntime` is never inferred from a missing window, a failed preference lookup
or a stale callback: those either refuse the request with a problem or are
dropped before the decision table.

---

## 4. Engine filtering

Both layers exist:

1. **Adapter.** `observe` calls
   `coordinator::observation_is_supported(Engine::WebKit, &observation)` and
   logs an error instead of submitting a wrong-engine fact. `WindowClosed` is in
   the WebKit set and not in the Chromium set, so a Chromium `WindowGone` or
   `Launch*` can never enter this path.
2. **Coordinator.** `LifecycleCoordinator::observe` repeats the check after the
   token check and returns `Err(NexusError::UnsupportedObservation)` **before**
   `decide`, any registry read, or any token mutation. `decide_observed` remains
   total: called directly with a wrong pair it returns no transition, no intent
   and no problem.

Headless coverage: `decide_observed_is_total_for_wrong_engine_observations`
(now includes `WindowClosed` for Chromium),
`observe_rejects_wrong_engine_and_stale_tokens_without_mutation` (load
observation for Chromium, `WindowGone` for WebKit), and the exhaustive
request/observation/reconcile sweeps.

---

## 5. Callback generation safety

Every `WebEvent` carries the adapter generation and the coordinator token that
created its runtime. Before the decision table:

1. the closure drops the event if `surface.generation` changed (a replaced view);
2. it drops the event if `surface.token` is no longer that token (retired or
   replaced generation);
3. `observe` rejects a token bound to another application id;
4. `observe` asks the coordinator, and `is_current` rejects a retired token
   **before** any state read, commit or token change;
5. the token's application id is the coordinator key, so a callback cannot act
   for another application.

A stale callback therefore cannot update a row, retire a newer token, allocate a
generation, reopen a deleted runtime, or trigger a second launch. The graphical
crash test proves the practical case: after the committed `Crashed` plan retires
the token, the test `reload()`s the old view, the web process physically comes
back, and the row stays `Crashed` because the callback is dropped.

All GTK/WebKit work still runs on the GLib main context; no operation moved to a
worker and no `Send` was introduced.

---

## 6. Token lifecycle and commit ordering

Request (open, retry):

```text
state ← registry
decide(state, WebKit, Request { Open|Recover, NoRuntime })
  → commit_plan(app, steps)          (durable, or nothing)
  → coordinator.accept(committed, decision)
  → Action::Spawn { token }          (at most one generation)
  → token stored on the Surface
  → WebRuntime::open (the runtime starts here)
```

Observation (load, crash, window close):

```text
adapter engine check
  → coordinator.observe(&token, state, WebKit, _)   (token current, then engine)
  → commit_plan(app, steps)                         (Err keeps the token)
  → coordinator.accept_for(&token, identity, committed, decision)
  → note(): clear the token on a terminal state
```

| Rule | Implementation |
|---|---|
| one generation per spawn/track | `accept`/`accept_for` allocate inside the coordinator |
| `Idle` keeps the token | no WebKit `Idle` row is produced; the generic rule is unchanged |
| terminal `Unloaded`/`Crashed`/`Error` retires exactly the origin generation | `accept_for` after receipt validation |
| failed persistence preserves token and runtime | `commit_plan` `Err` returns before `accept`; the view stays attached and the next signal retries |
| receipt mismatch mutates nothing | `accept_inner` checks the receipt before allocation/retirement |
| repeated terminal is idempotent | existing coordinator rule, re-exercised |
| old callbacks cannot touch a new generation | token comparison in the closure + `is_current` |

A failed synchronous `WebRuntime::open` has no WebKit `LaunchFailed` in the
matrix, so it is recorded as `RuntimeEnded { clean: None }` from `Launching`:
the launch never produced a runtime, the table writes `Error`, and this token is
retired with no invented identity.

---

## 7. `LastKnownRuntime`

The adapter's verified identity is the actual WebKit object, not a PID
approximation:

```text
RuntimeIdentity { handle = WebView pointer, incarnation = adapter generation }
```

`incarnation` is the process-local runtime counter, so a reused pointer cannot
masquerade as the previous runtime. The identity is supplied on every
`accept_for`; the coordinator stores it only when the plan retires the token,
atomically with retirement. It is process-local and never persisted.

After a terminal plan the record is available through
`last_known_runtime(app_id)` and is cleared when the next spawn is accepted.
Because an embedded runtime cannot outlive its window or NEXUS, there is no
later probe that can re-adopt it; the record is diagnostic evidence, and the
Retry path is the explicit user action that starts a fresh runtime (existing
WebKit policy, unchanged).

---

## 8. Startup reconciliation

`AppContext::build` reconciles Chromium runtimes (M3.3). For WebKit it does not
probe and writes nothing: `decide_reconcile` returns `Nothing` for
`Engine::WebKit`, because NEXUS cannot distinguish its own exit from a crash for
an embedded runtime and the runtime cannot survive the process anyway.

The old false-crash path is gone from the window entry point:
`entry_state(Active|Idle) → [Crashed, Recovering]` is deleted. A row that still
claims `Active`/`Idle` when its window is opened is decided as
`Request + NoRuntime`, which records the provable facts
`Unloading → Unloaded → Launching` (or `Unloaded → Launching` from `Unloaded`)
and never `Crashed`.

The graphical test performs a real context restart on a seeded `Active` row:

* history before and after `AppContext::build` is identical;
* opening the window produces exactly
  `launching, active, unloading, unloaded, launching, active`;
* no `crashed` appears anywhere;
* the new runtime has a current token.

Windowless adoption is not implemented because it cannot exist for this engine:
the window owns the view, and the surface is dropped with it.

---

## 9. Existing persistence and isolation results

The full existing graphical suite was run unmodified:

| Test | Result |
|---|---|
| cookies, `localStorage`, IndexedDB and a service-worker registration across a real two-process restart | ok — `sw_registrations=1` |
| bidirectional profile isolation (cookies, `localStorage`, IndexedDB, service workers) | ok |
| three applications in independent windows, one closes alone | ok |
| activation, unload, reopen with the same profile | ok |
| navigation to `file:` refused; `ftp:` refused at the policy callback | ok |
| resource measurement (prints only, no assertion) | ok |

No persistence assertion was weakened. The measurement prints remain
supplementary, single-page debug-build numbers and are not a memory claim.

---

## 10. New headless and graphical test matrix

### 10.1 Headless (coordinator)

| Test | Asserts |
|---|---|
| `a_webkit_window_close_retires_the_token_and_keeps_the_identity` (new) | spawn → load keeps the token → `WindowClosed` commits `Unloading, Unloaded`, retires exactly that generation, keeps the identity |
| `observation_rows_match_the_contract` (extended) | `WindowClosed` from `Active`/`Idle` → clean end; from `Launching`/`Recovering` → `Error`; from terminal/installed rows → nothing; `WindowGone` for WebKit still nothing |
| `decide_observed_is_total_for_wrong_engine_observations` (extended) | Chromium cannot observe `WindowClosed`; WebKit cannot observe any Chromium fact |
| `observe_rejects_wrong_engine_and_stale_tokens_without_mutation` (extended) | `WindowGone` for WebKit is a checked error; no generation, no token change |
| exhaustive request/observation/reconcile sweeps (existing) | every new row is a legal edge; no observation and no reconcile ever spawns |

### 10.2 Graphical (WebKitGTK, `DISPLAY=:0`)

| Test | Result |
|---|---|
| `reopening_a_stale_active_row_records_the_end_and_reuses_the_profile` (new) | ok — restart leaves history untouched; open records `Unloading, Unloaded, Launching`; no `Crashed`; token current; close retires it with identity retained; second open gets a newer generation |
| `closing_the_window_during_recovery_records_error_and_retires_the_token` (new) | ok — `Crashed → Recovering` on a hanging load; close writes `Error`, retires the token, keeps the identity; history `launching, active, crashed, recovering, error` |
| `a_network_failure_is_recorded_and_retry_recovers_after_the_url_is_fixed` (extended) | ok — `Error` retires the token, leaves the view attached, retains identity; Retry allocates a newer generation |
| `a_crashed_web_process_is_detected_and_recovered_without_losing_the_profile` (extended) | ok — `Crashed` retires the token, `LastKnownRuntime` keeps the identity, a revived process cannot mutate the row, recovery uses a fresh generation |
| all other existing tests (§9) | ok |

10/10 public tests pass (the two `child_*` restart phases run inside the
persistence test). Full run repeated after the final adapter guard.

---

## 11. Chromium regression (read-only)

Command: `DISPLAY=:0 cargo test --locked --test chromium_graphical -- --ignored
--test-threads=1`.

**13/13 PASS**, including process identity and PID-reuse protection, the
singleton-lock fixtures, X11 failure isolation, startup adoption without a false
`Crashed`, the real external `SIGKILL` + restart recovery, and
`LastKnownRuntime` retirement. No Chromium file was modified.

The suite cleaned up its own children (`chromium_graphical: all tests passed`);
`pgrep` found no `WebKitWebProcess` and no `--user-data-dir=/tmp/nexus…` browser
after the runs.

---

## 12. Debug, release and build results

| Check | Result |
|---|---|
| `cargo test --locked` (debug) | **PASS** — 189 tests: 128 lib + 61 integration |
| `cargo test --locked --release` | **PASS** — 188 tests: 127 lib + 61 integration |
| lib growth | 127 → **128** (+1 WebKit close/retirement test) |
| graphical WebKit (debug) | **PASS** — 10/10 |
| graphical Chromium (debug) | **PASS** — 13/13 |
| `cargo check --locked --all-targets` | **PASS** — no warnings |
| `cargo build --locked` | **PASS** |
| `make check` (repo root) | **PASS**, exit 0 |
| `cargo fmt --check` | **NOT RUN** — `rustfmt` is not installed |
| `cargo clippy --all-targets -- -D warnings` | **NOT RUN** — `clippy` is not installed |

The debug/release lib delta (128 vs 127) is the pre-existing
`debug_assertions`-only M2.1 test. `make check` reports `fmt: SKIPPED`,
`clippy: SKIPPED`, `lint: python and bash syntax OK`.

---

## 13. Deviations and unresolved issues

### 13.1 Deviations (documented, not silent)

1. **`Observation::WindowClosed` was added to the coordinator.** M3.4 owns
   `shutdown`, but the M3.2 table has no row for an explicit window close: for
   WebKit the audit says only that shutdown is "an explicit path". Reusing
   `WindowGone` would be a wrong-engine fact, and truncating a spawn plan in the
   adapter would create a second writer. The variant is WebKit-only, the three
   new rows are additive, and no historical row changed.
2. **`AppContext` gained `webkit_coordinator`.** M3.3 deliberately left the
   sharing decision to M3.4. Each engine keeps its own token space (an
   application has one engine), so a Chromium observation can never allocate for
   a WebKit row.
3. **A failed synchronous `WebRuntime::open` is recorded as
   `RuntimeEnded { clean: None }`.** The engine matrix says WebKit never emits
   `LaunchFailed`; the evidence is "the launch produced no runtime", which the
   launch rows map to `Error`.
4. **Retry from `Error` rebuilds the runtime.** This is the existing WebKit
   recovery policy (`docs/MEMORY.md`: crash recovery rebuilds the runtime), not
   a new cleanup rule. The retired identity stays in `LastKnownRuntime`; the old
   view is destroyed only on the explicit user retry, never automatically.
5. **A startup probe cannot exist for WebKit.** `decide_reconcile` returns
   `Nothing` for the engine by contract. Startup leaves WebKit rows untouched;
   the first write is the window's own request, which records the provable end.

### 13.2 Mission text versus operative contract (bounded interpretation)

Mission §4 and §9 ask for `LiveWindow`/`LiveWindowless`/`Uncertain` presence and
existing-runtime adoption for WebKit. `M3_1_CONTRACT_AMENDMENT.md` §6 makes any
WebKit presence other than `NoRuntime` an adapter contract violation, and §9
assigns WebKit no probe. The two cannot both hold. Because the mission states
that M3.1 supersedes conflicting text, the M3.1 WebKit row is implemented
exactly; the mission's presence/adoption rows are recorded here as structurally
inapplicable to an embedded runtime (the window owns the view; the process owns
the window). No rule was weakened to satisfy a test, and no Chromium taxonomy
was copied.

If a future architecture gives the WebKit runtime an out-of-process lifetime,
that is a new contract, not an M3.4 gap.

### 13.3 Unresolved (carried, none blocks PASS)

* A deleted application's WebKit token is not retired: the row is gone, so no
  terminal plan can commit. The runtime is dropped with the window and the
  process-local entry is replaced by the next accepted request (same class as
  the M3.3 carried item).
* The retained WebKit identity is not used to re-adopt a runtime, because there
  is no probe path and no runtime outlives the window. It is preserved for
  diagnosis and for a future contract.
* WebKit `Idle` is unreachable (no `WindowGone` row), so `Idle`-preserves-token
  is covered by the generic coordinator tests, not a WebKit path.
* `fmt`/`clippy` unavailable; formatting was kept manually consistent.
* The release graphical suite was not run; headless release covers the
  coordinator rows, and the debug graphical suite ran twice.

---

## 14. Prohibited scope confirmation

| Prohibited item | Status |
|---|---|
| Chromium implementation, identity, lock or X11 changes | none (`src/chromium/**` untouched) |
| GTK / dashboard / UI redesign | no structural change; `app_window.rs` routing only, `ui/dashboard.rs` untouched |
| Schema or migration changes | none |
| New dependencies | none (`Cargo.toml`/`Cargo.lock` untouched) |
| Tokio / async runtime | none; still the GLib main context |
| Automatic runtime unloading | none; a view is dropped only by the window or an explicit retry |
| Terminating WebKit processes outside existing rules | none; `Drop` still calls `terminate_web_process` as before |
| Changing session/profile isolation | none (`ProfileStorage` untouched) |
| External browser for WebKit | none |
| Branch/commit/stash/rebase/reset/push | none |

---

## 15. Final Git state

Same branch and HEAD as baseline: `feat/phase-1-foundation`,
`263a7e8cd44f26f1ae7a1367f7ea69d518321545`. Nothing staged; no commits, amend,
rebase, reset, stash, push or branch change.

| Kind | Files |
|---|---|
| Modified (this phase) | `src/ui/app_window.rs`, `src/application.rs` (coordinator field), `tests/webkit_graphical.rs` |
| Modified (untracked M3.2 file, this phase) | `src/core/coordinator.rs` (`WindowClosed` only) |
| Modified (untracked audit, this phase) | `research/phase-2b.4/M3_ARCHITECTURE_AUDIT.md` (additive §12) |
| New (this phase) | `research/phase-2b.4/M3_4_EXECUTION_REPORT.md` |
| Untouched by this phase | `src/chromium/**`, `src/webkit.rs`, `src/ui/**` except `app_window.rs`, schema, repositories, `Cargo.*` |

`docs/STATUS.md` and `docs/MEMORY.md` were not updated: the phase deliverables
are this report and the additive contract clarification; the handoff docs remain
for the commit step.

---

## 16. Verdict

**PASS.**

* Every WebKit request and observation uses the approved coordinator path with a
  token, a durable commit and receipt validation; there is no direct lifecycle
  write and no adapter-local token counter left.
* A terminal plan retires exactly the generation that produced it; a stale or
  replaced callback is dropped before the decision table, proven by a physically
  revived web process leaving a `Crashed` row unchanged.
* `LastKnownRuntime` keeps the WebView identity across terminal plans, and a
  retry allocates a fresh process-local generation.
* Startup writes nothing for WebKit, and reopening a stale `Active` row records
  the provable end instead of a `Crashed` event.
* Existing persistence, isolation, navigation and crash/recovery tests remain
  green (10/10 graphical), Chromium remains green (13/13), and the debug,
  release and `make check` gates pass.

M4 has not been started.
