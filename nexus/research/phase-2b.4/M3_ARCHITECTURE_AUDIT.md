# NEXUS Phase 2B.4 / M3 — Runtime Attribution and Token Lifecycle Audit

**Status:** research and design only. No source, test, schema, manifest or
dependency file was modified. Nothing committed, staged, stashed, reset or
pushed. No implementation phase was started.

**Verdict:** `CONDITIONAL` — the design is internally consistent and ready for
staged implementation, but two bounded decisions must be signed off before M3.1
(§10 Q1 native-Wayland launch policy, Q2 stale-lock classification), and the
`Presence` amendment in §3 requires an explicit contract change.

> **Amended by `M3_1_CONTRACT_AMENDMENT.md`.** Q1–Q3 are decided there (§2, §5);
> §3.3.6 is superseded by the identity taxonomy in M3.1 §4; §9 is superseded by
> the four-phase plan in M3.1 §9; the verdict above is historical. This file is
> left otherwise intact so the audit history stays readable.

---

## 1. Baseline

### 1.1 Recorded before analysis

From `nexus/`, before reading anything further:

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged | none |
| Unstaged | `research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md` (M1.2), `src/core/app_registry.rs`, `src/core/mod.rs`, `src/database/repositories.rs`, `src/error.rs`, `tests/registry_tests.rs` (all M2) |
| Untracked | `src/core/coordinator.rs`, `M0_B_EXECUTION_REPORT.md`, `M1_IMPLEMENTATION_REPORT.md`, `M1_1_CONTRACT_CLOSEOUT.md`, `M1_2_CONTRACT_AMENDMENT.md`, `M2_IMPLEMENTATION_REPORT.md`, `M2_1_RELEASE_SAFETY_REPORT.md` |

The M2 working tree is preserved exactly as found.

### 1.2 Documents read

`PHASE2B_4_ARCHITECTURE_AUDIT.md` (§8.4, §8.9, §8.12, §8.13.1–§8.13.11, §9,
§10), `M1_1_CONTRACT_CLOSEOUT.md`, `M1_2_CONTRACT_AMENDMENT.md`,
`M2_IMPLEMENTATION_REPORT.md`, `M2_1_RELEASE_SAFETY_REPORT.md`.

### 1.3 Source inspected

| File | Lines | What was used |
|---|---|---|
| `src/core/coordinator.rs` | 1303 | `Presence` 46–58, `Intent` 118–128, `accept` 217–293, `is_current` 297, `current_token` 302 |
| `src/core/app_registry.rs` | 881 | `Committed`, `commit_plan`, `transition` wrapper |
| `src/core/lifecycle.rs` | 170 | transition table |
| `src/chromium/mod.rs` | 1289 | `Runtime` 227–243, `launch_externally` 314–451, `scan` 454–500, monitor 823–1074, `fail` 1076, `transition` 1105, `classify_exit` 1141 |
| `src/chromium/process.rs` | 556 | identity, `enumerate` 142, `is_alive` 168, attribution 271–312, `singleton_lock_owner` 318 |
| `src/chromium/x11.rs` | 379 | `is_available` 94, `list_windows` 103, `app_windows_of` 143 |
| `src/chromium/discovery.rs` | 481 | browser resolution only |
| `src/chromium/profile.rs` | 336 | `SingletonLock` path, browser record |
| `src/ui/app_window.rs` | 530 | `generation` 45, `entry_state` 216, `launch` 262, `handle_event` 368, `shutdown` 472 |
| `src/webkit.rs` | 632 | `WebRuntime` 265, `open` 278, signals 421/432/445 |
| `src/core/window_manager.rs` | 60 | one window per application |
| `src/application.rs` | 175 | `AppContext`, registry, `ChromiumHost` |

**Verified: the coordinator is inert.** `coordinator.rs` has `decide`, `accept`,
`is_current`, `current_token` and `allocated_generations`; there is no
`request`, `observe` or `reconcile_all` wrapper. No adapter calls `accept`, and
`AppRegistry::commit_plan` is called only by `transition` and its tests. Every
behaviour in §2 is therefore *current adapter* behaviour, not coordinator
behaviour.

---

## 2. Current ownership and token flow (verified)

### 2.1 Chromium attribution chain

```text
application UUID → profile UUID → <profiles>/<uuid>/chromium
  → --user-data-dir marker in /proc/<pid>/cmdline        (process.rs:190)
  → no --type= and /proc/<pid>/exe is the brand binary   (process.rs:271-292)
  → PID + start time identity                            (process.rs:46-52, 168)
  → _NET_WM_PID on an X11 NORMAL window of that PID      (x11.rs:103-151)
```

`find_by_profile` (`process.rs:294-301`) returns every process passing all
three tests. `main_process` (`:306-312`) sorts by PID and returns the **lowest**;
additional candidates are silently discarded. `launch_externally`
(`mod.rs:352-395`) treats the first candidate as the runtime: a window means
adopt, no window means refuse with a message. `scan` (`:454-500`) re-resolves the
process from the profile when no identity is known and filters the X11 list by
PID, `is_app_window` and brand.

### 2.2 WebKit ownership

WebKit is embedded: `WebRuntime::open` (`webkit.rs:278`) builds a
`NetworkSession` and one `WebView` under the profile's `webkit/` directory. There
is no external process to discover, no PID and no window to attribute; the GTK
window and the web process are created and destroyed by NEXUS. `ProfileStorage`
ownership checks (`webkit.rs:126-190`) are the only ownership evidence.

### 2.3 Tokens today

`accept` (`coordinator.rs:217-293`) allocates on `Spawn`/`Track` and inserts the
token into `current` (`:260-265`). Nothing removes it. The adapters use their
own counters instead:

| Layer | Counter | Line |
|---|---|---|
| `ChromiumHost` | `generation: Cell<u64>` incremented per `open` | `mod.rs:522`, `:609-611` |
| `Runtime` | stores that number | `mod.rs:229` |
| launch/scan messages | carry it; results compared before apply | `mod.rs:870-881`, `:953-960` |
| WebKit `Surface` | `generation: Cell<u64>` incremented per `launch`, captured by the event closure | `app_window.rs:45`, `:293-304` |

These counters are per host/surface, start at 0 in every build and are unrelated
to `RuntimeToken`. M3 must replace them, not duplicate them.

### 2.4 Gaps found (each a design input)

| # | Finding | Evidence | Consequence |
|---|---|---|---|
| F1 | `NoRuntime` conflates absence with unreadable evidence | `enumerate` skips unreadable `/proc` entries (`process.rs:142-157`); `is_main_process` returns `false` when `exe` is unreadable (`:277-286`); `list_windows` failure becomes an empty window list (`mod.rs:455-458`) | A live runtime NEXUS cannot inspect is reported as "nothing running" → duplicate launch is possible |
| F2 | Multiple verified main processes are silent | `main_process` takes the lowest PID (`process.rs:306-312`) | Wrong runtime may be adopted; the extra is neither reported nor tracked |
| F3 | Unreadable `/proc` is "dead" | `is_alive` compares `start_ticks` to `None` (`process.rs:168-173`) | A transient read failure is classified as process exit → `Crashed`/`Unloaded` |
| F4 | X11 failure looks like window closure | `scan` sets `windows = Vec::new()` on any `X11Error` (`mod.rs:455-458`); `apply_observation` increments `empty_polls` and reaches `Idle` after two scans (`:997-1006`) | A missing `DISPLAY`, missing `x11-utils` or a slow tool records `Idle` while the window may still exist |
| F5 | Launch does not require attribution to be possible | `launch_externally` never calls `x11::is_available` (`mod.rs:314-451`); `--ozone-platform=x11` is passed regardless (`:180`) | On a native-Wayland session NEXUS can start a browser it can never attribute |
| F6 | Generation is adapter-local | see §2.3 | Stale-callback protection exists twice, with different identity spaces; coordinator tokens protect nothing yet |
| F7 | `SingletonLock` is used only for clean/abrupt classification | `classify_exit` (`mod.rs:1141-1175`), `singleton_lock_owner` (`process.rs:318-327`) | The lock is not used to detect "a runtime may be starting", so the scan→spawn race is unguarded |
| F8 | `decide_observed` has no engine guard | `coordinator.rs:494-592` branches on engine only for `Active`/`Idle` `WindowGone` and `RuntimeEnded` | A WebKit-only or Chromium-only observation is recorded if an adapter emits it |
| F9 | Tokens are never retired | `accept` only inserts (`:262`); no `current.remove` exists | `current_token` still reports a dead runtime; M1.2 Q2 |
| F10 | Runtime map removal is the de facto retirement | `mod.rs:637, 864, 928, 1054, 1063`; `app_window.rs:497-500` | Database state and runtime-map state are currently ordered by accident, not contract |

---

## 3. Ownership-evidence taxonomy and model

### 3.1 Required distinctions

The six cases in the mission map onto five distinct coordinator behaviours and
one non-case:

| Case | Evidence available | Coordinator behaviour | Representation |
|---|---|---|---|
| 1. No runtime | complete inspection, no candidate | may spawn | `NoRuntime` |
| 2. Attributed runtime with a window | main process (exe + profile + start time) + `_NET_WM_PID` NORMAL window | adopt, never spawn | `LiveWindow { windows }` |
| 3. Attributed runtime without a window | verified main process, complete window scan, zero NORMAL windows | track, never spawn, never kill | `LiveWindowless` |
| 4. Candidate, ownership unproven | a process with the profile marker but failing exe/child/start-time checks, **or** `SingletonLock` naming a live PID with no verified process, **or** any incomplete inspection | refuse, never adopt, never kill, never treat as absence | **`Uncertain { reason }` (new)** |
| 5. Foreign runtime | a process that is not this profile's main process (another app's profile, the user's browser, a wrapper shell, a child/zygote) | must never be surfaced for this application | no coordinator value: the probe excludes it |
| 6. Inspection failed | `/proc` unreadable, X11 unavailable, tool timeout, permission error | same refusal as case 4, different reason | `Uncertain { reason: EvidenceUnavailable }` |

Foreign runtime needs no variant because scope is the profile marker: a process
that does not carry *this* application's `--user-data-dir` is, by definition, not
a candidate for this application. Adding `Presence::Foreign` would create a value
the coordinator can never receive without first knowing which app it belongs to,
and it would tempt an adapter to report "some browser exists" — the exact
conflation this audit removes.

### 3.2 Proposed amendment to `Presence` (normative if approved)

```rust
pub enum Presence {
    NoRuntime,                              // absence established by complete inspection
    LiveWindow { windows: usize },          // verified main process + attributed window(s)
    LiveWindowless,                         // verified main process, complete scan, no window
    Gone { clean: Option<bool> },           // a runtime existed and ended
    Uncertain { reason: Uncertainty },      // cannot decide; must not spawn/adopt/kill
}

pub enum Uncertainty {
    /// A process carries the profile marker but is not provably the main process.
    CandidateUnproven { count: u8 },
    /// More than one verified main process exists for the profile.
    MultipleCandidates { count: u8 },
    /// A `SingletonLock` names a live PID that is not a verified main process.
    SingletonOwnerUnverified { pid: u32 },
    /// Inspection could not complete (`/proc`, X11, tool timeout).
    EvidenceUnavailable,
}
```

`Uncertainty` stays `Copy` (no `String`), so `Presence` keeps its `Copy`
contract and `decide_request(state, engine, request, presence)` keeps taking it
by value. The diagnostic detail (which path failed, which tool errored) is logged
by the adapter at probe time; the pure table reports a fixed problem code, as it
does for every other refusal.

> **Extended by M3.1 §2/§4.** Two reasons are added:
> `AttributionUnavailable` (the X11 capability itself is missing, distinct from a
> transient tool failure) and `ConflictingIdentity` (a PID's start ticks changed
> during one inspection). The variant count stays one; the reason count grows.

Why one variant with a reason rather than four variants: the coordinator's
*behaviour* is identical for all four (refuse, no transition, no token, one
problem), and a distinct reason is what the user-facing `Problem` needs. Splitting
the enum would multiply match arms without changing a single decision. The
reason is also what selects the user-facing message
(`CANDIDATE_UNPROVEN`, `MULTIPLE_CANDIDATES`, `SINGLETON_OWNER_UNVERIFIED`,
`EVIDENCE_UNAVAILABLE`). Splitting `NoRuntime` is the change that matters: `NoRuntime` must now mean "absence was
established", never "we did not look" or "we could not look".

### 3.3 Probe contract (adapter obligation)

1. A probe must be **complete** before it may answer `NoRuntime`: `/proc` was
   enumerable, every candidate's `/proc/<pid>/exe` was readable, and the window
   scan succeeded (Chromium only).
2. Any incomplete step yields `Uncertain { EvidenceUnavailable }`.
3. A process with the exact profile marker that fails only the executable test
   (`exe` unreadable, or `exe` is a wrapper) is `Uncertain { CandidateUnproven }`,
   not `NoRuntime`. This is the Brave-wrapper and permission-denied case.
4. Two or more processes pass every test → `Uncertain { MultipleCandidates }`.
   NEXUS does not pick one.
5. `SingletonLock` whose owner PID is alive but has no verified main process →
   `Uncertain { SingletonOwnerUnverified { pid } }`. The lock is written early in
   Chromium startup, so this is the cheapest guard against the scan→spawn race.
6. ~~`SingletonLock` whose owner PID is dead, or whose PID belongs to a process
   without the profile marker, is **stale** and does not block a launch.~~
   **Superseded by `M3_1_CONTRACT_AMENDMENT.md` §3.1/§4.** Only a *verified dead
   owner* is stale: the PID is absent, or its start ticks differ from the sample
   NEXUS recorded when it first saw the lock. A live owner without a verified
   marker is `Uncertain`, never stale, because it may be a browser in early
   startup or a wrapper.
7. WebKit never probes: `Presence` is not produced for it at all. Reconcile
   leaves WebKit rows untouched (§8.8).

### 3.4 Safety properties, mapped

| Property | Mechanism |
|---|---|
| unproven never adopted | `Uncertain` has no `LiveWindow`/`LiveWindowless` shape |
| unproven never terminated | NEXUS never signals a discovered PID: the only kills are the tool runner's own child (`chromium/exec.rs:107,116`) and its own `WebView` (`webkit.rs:358,394`); `process.rs` only reads `/proc` |
| unproven is not absence | `NoRuntime` now requires completeness (§3.3.1) |
| no duplicate while a plausible process exists | `Uncertain` refuses `Spawn`; `SingletonLock` guard |
| later observation resolves, revalidated | every probe re-runs the full attribution; nothing is cached as ownership |
| evidence scoped to the application | exact `--user-data-dir` match (`process.rs:190`) and profile UUID in the path |
| PID-reuse defenses preserved | `ProcessIdentity { pid, start_ticks }` (`process.rs:46, 168`) unchanged |

---

## 4. State-by-state behaviour for ambiguous ownership

Applies to `Trigger::Request { .. }` and `Trigger::Reconcile { .. }` with
`Presence::Uncertain`. In all cells: **no transition, `Intent::None`, no token,
one problem**, and nothing is written.

| Current state | Request Open/Recover | Reconcile | Why |
|---|---|---|---|
| `Installed` | refuse | not probed (no runtime claimed) | an ordinary first launch will not duplicate |
| `Unloaded` | refuse | not probed | a restart will not duplicate |
| `Error` | refuse | not probed | a retry will not duplicate |
| `Crashed` | refuse; do **not** record `Recovering` | not probed | recovery is a spawn; unproven candidate forbids it |
| `Launching` | refuse; keep the row | probe → refuse, no write | the row already claims a launch; inventing `Error` would be a guess |
| `Recovering` | refuse; keep the row | refuse, no write | same |
| `Active` | refuse; keep `Active` | refuse, no write | never crash a runtime that may be alive (D1) |
| `Idle` | refuse; keep `Idle` | refuse, no write | never unload what may be running |
| `Unloading` | refuse ("still unloading") | refuse, no write | unchanged from §8.4 |

Distinctions the mission asks for:

* **Ordinary initial launch** (`Installed`): `Uncertain` is a refusal, i.e. NEXUS
  tells the user a process already looks like this application and does not
  start a second one. This is the safe outcome even for a stale wrapper.
* **Restart reconciliation** (`Active`/`Idle` + `Uncertain`): nothing is written.
  The row keeps its claim; the user sees a problem. A later complete probe
  resolves to `LiveWindow` (adopt), `LiveWindowless` (track) or `Gone` (record
  the end). This is the property that makes a slow startup safe: a browser that
  has written its lock but not its window is never mistaken for "gone".
* **Recovery after a crash** (`Crashed` + `Uncertain`): refused, and `Recovering`
  is **not** recorded, because recording it would assert a recovery that is not
  happening. The row stays `Crashed`, from which an explicit retry remains legal.

WebKit: these rows do not apply. A WebKit row is never probed (`decide_reconcile`
returns `Nothing` for WebKit, `coordinator.rs:604-607`), and a WebKit request
  always carries `NoRuntime` (`decide_request` rejects every other presence,
  `:356-372`). `Uncertain` for WebKit is an adapter contract violation → §6.

---

## 5. Token lifecycle and retirement contract (proposed)

### 5.1 Separation of facts

| Fact | Owner | Storage |
|---|---|---|
| Lifecycle state | coordinator + `AppRegistry` | `lifecycle_events` |
| Runtime identity | coordinator | `current: HashMap<Uuid, RuntimeToken>` |
| Runtime process/window facts | adapter | `ChromiumHost.runtimes` / `Surface.runtime` |

The database state is durable and may lag; the token is process-local; the
runtime map is an adapter cache. A rule that conflates them (e.g. "state is
`Unloaded`, therefore drop the token") is wrong when persistence failed. The
ordering below keeps them independent.

### 5.2 Contract

1. **Becoming current.** A token becomes current exactly when `accept` succeeds
   for a plan whose intent is `Spawn` or `Track`. It is inserted after the commit
   returned `Ok` and after receipt/decision checks (`coordinator.rs:217-265`).
2. **Retirement.** `accept` removes `current[app_id]` when the committed plan is
   terminal and the intent is not token-bearing: the last committed state is
   `Unloaded`, `Crashed` or `Error`, and `intent == None`. This covers
   `Act { None }` with `[Unloading, Unloaded]`, `Refused` with `[Crashed]`, and
   `[Error]`. It is idempotent: a second terminal plan finds no token.
3. **Not retired by `Idle`.** `Idle` means the runtime is alive without a window;
   the token must remain current so the runtime can become `Active` again.
4. **Persistence precedes retirement.** Retirement happens inside `accept`, which
   by construction runs only after `commit_plan` returned `Ok` (§8.13.11). A
   failed commit produces no receipt and never reaches `accept`; the token
   therefore survives a failed persistence operation.
5. **Failed persistence while the runtime is gone.** The adapter must keep the
   runtime entry (even though the process is dead) and retry the end plan on the
   next observation. Keeping the entry is what lets the retry carry the same
   token and the same evidence; the 1 Hz scan is the retry clock, not a sleep.
   If the entry were removed, the token would leak and the next scan could not
   reconstruct which generation ended.
6. **Unexpected process exit.** The adapter forms the end evidence
   (`Gone`/`RuntimeEnded`), the coordinator commits the terminal plan, `accept`
   retires; then the adapter removes its map entry. Ordering is
   commit → accept → map removal.
7. **Staged terminal states.** `Unloading` does **not** retire: the runtime is
   still being torn down and the same plan continues to `Unloaded`. The token is
   retired on the plan that ends in a terminal state, not on each step.
8. **Replacement.** A new `Spawn`/`Track` inserts a fresh token over the old one;
   `is_current` then rejects every callback carrying the old generation. This is
   already true (`coordinator.rs:260-265`, tests in `app_registry.rs`).
9. **NEXUS restart.** No token survives the process. `reconcile_all` adopts a live
   runtime with a freshly allocated token; a callback from the previous process
   cannot exist.
10. **Duplicate terminal events.** After retirement `is_current` is false, so a
    late duplicate is dropped before any read or write — provided the adapter
    checks the token before deciding (§5.3). If the duplicate arrives before
    retirement, the second plan is invalid from the new state
    (`Unloaded → Unloaded`) and writes nothing.
11. **Retirement is not a second write path.** It is pure in-memory mutation in
    `accept`; it never touches SQLite and never allocates.

### 5.3 Adapter obligation

Every callback must carry its `RuntimeToken` and be rejected by `is_current`
**before** reading lifecycle state or writing anything (already the rule in
§8.13.10 rule 5, currently enforced by the local generation comparison,
`mod.rs:870-881`, `app_window.rs:293-304`). M3 replaces the local counter with
`token.generation`; the comparison shape does not change.

### 5.4 API surface

No new coordinator method is needed for the happy path:

```rust
if !coordinator.is_current(&token) { return; }               // drop stale
let decision = decide(state, engine, &Trigger::Observed(event));
let receipt  = registry.commit_plan(app_id, &steps)?;        // Err ⇒ keep token
let plan     = coordinator.accept(receipt, decision)?;       // retires if terminal
adapter.apply(plan);                                         // remove map entry
```

A `retire` helper is not proposed; retirement inside `accept` keeps the invariant
"no token exists for a committed terminal plan" single-sourced.

---

## 6. Engine-observation compatibility matrix

`Observation` (`coordinator.rs:77-102`) carries no engine. `decide_observed`
(`:487-585`) branches on engine only in `Active`/`Idle` for `WindowGone` and
`RuntimeEnded`.

| Observation | WebKitGTK | Chromium | Required rejection behaviour |
|---|---|---|---|
| `LaunchAccepted { windows }` | never emitted (embedded; `open` is synchronous) | valid from `apply_launch` | `observe` → `Err(UnsupportedObservation)`; `decide` → no transitions |
| `LaunchFailed { .. }` | never emitted (returns `Err` from `open`) | valid | same |
| `WindowAttributed { .. }` | never emitted (no X11 attribution) | valid | same |
| `WindowGone` | not emitted; a window close is `shutdown`, an explicit path | valid | WebKit: no-op at `decide` today (`:524`); still rejected by `observe` |
| `LoadFinished { url_ok }` | valid (`webkit.rs:421`) | **never emitted** | `observe` → `Err`; `decide` currently accepts it for Chromium (`:514-520`) — must be neutralised |
| `LoadFailed { .. }` | valid (`webkit.rs:432`) | **never emitted** | same |
| `RuntimeEnded { clean }` | valid (web process end, `webkit.rs:445`) | valid (process exit) | engine-specific rows unchanged |
| stale-token observation | n/a | n/a | dropped by `is_current` before `decide`; no read, no write, no problem |

**Where the filter belongs: both layers.**

1. **Adapter emission** is the primary rule. A wrong-engine observation is a
   programming error, and the adapter is where it can be prevented.
2. **Coordinator `observe`** (added in M3) validates `(engine, observation)` and
   returns `Err(NexusError::UnsupportedObservation { engine, observation })`
   before `decide`, before any registry read and before any token operation.
3. **`decide_observed` stays total** (§8.13.2): wrong-engine cells return
   `Decision { transitions: [], intent: None, problem: None }`. This is defense in
   depth if the table is called directly, and it cannot mutate anything.

A wrong-engine observation must not: alter lifecycle state, allocate or consume
a token, or touch another application's runtime. The checked error guarantees
the first two; the observation carries its own `app_id` only after the token
check, so cross-application mutation is impossible by construction.

**Effect on `RuntimeEnded`.** `Active + RuntimeEnded` is legitimate for both
engines but means different things (`Crashed` on WebKit, `Unloading→Unloaded` /
`Crashed` / problem on Chromium). The engine guard must not reject this row; it
is in the matrix as valid for both.

---

## 7. Cross-cutting ordering and races

### 7.1 Precedence

When evidence conflicts, the highest rule that applies decides:

1. **Runtime identity** — a token that is not current suppresses the event
   entirely (no read, no write, no problem).
2. **Process identity** — a `Gone`/dead process outranks any window evidence:
   a window list showing a window for a dead PID is stale.
3. **Evidence completeness** — `Uncertain` outranks both "window gone" and
   "no process", and produces no transition.
4. **Terminal beats `Idle`** — a scan that shows both no window and no process is
   one end, never `Idle` then an end.
5. **First terminal wins** — after the plan commits, the token is retired (or the
   state is terminal); a duplicate terminal is a no-op.
6. **Debounce is observation policy only** — two empty polls distinguish a
   background window close from a shutdown (`mod.rs:997-1006`); it must never be
   the basis of ownership or token safety.

### 7.2 Race table

| Race | Current outcome (verified) | Required outcome |
|---|---|---|
| window closes, process exits in the same scan | `!main_alive` is checked before `empty_polls`, so the end wins (`mod.rs:997-1010`) | keep |
| window closes, process stays alive | `Idle` after `EMPTY_POLL_LIMIT` | keep — but only when the window scan succeeded |
| X11 query fails, process alive | `Idle` after two scans (F4) | **no phase change**; `Uncertain { EvidenceUnavailable }` |
| process exits during `enumerate` | entry skipped; may look like `NoRuntime` | `Uncertain` if any candidate could not be fully inspected; otherwise absence is genuine |
| PID reused | `is_alive` false via start ticks (`process.rs:168`) | keep |
| `/proc` unreadable | `is_alive` false → end | `Uncertain { EvidenceUnavailable }`, no end recorded |
| browser starts between scan and spawn | unguarded (F7) | `SingletonLock` with a live unseen owner → `Uncertain`, no spawn |
| launch timeout and exit race | `enforce_timeouts` checks the generation before failing (`mod.rs:858-868`) | keep; token check replaces generation |
| `Launched` arrives after `LaunchFailed` for the same generation | first removes the runtime, second finds no match | keep (idempotent by generation) |
| scan response arrives after runtime removal | `apply_observation` returns when no runtime exists (`mod.rs:955-958`) | keep (token check makes it explicit) |
| WebKit load fails, then web process terminates | `Error` is terminal for both handlers (`app_window.rs:400-420`) | keep; first terminal wins |
| WebKit window close during launch | `Error` (`app_window.rs:484-490`) | keep |
| NEXUS restart with a live browser | `entry_transitions(Active)` records `Crashed, Recovering` before looking (`mod.rs:207-210`) | **must change**: reconcile first; adopt without writing `Crashed` |
| duplicate delayed callback after replacement | generation compare drops it | keep with token |
| terminal commit fails | adapter has already removed the runtime in some paths (F10) | **must change**: keep entry, retry end evidence (§5.2.5) |

### 7.3 Two implementation consequences

* `Observation`/`Presence` must distinguish "no window because the scan was
  complete" from "no window because the scan failed". The smallest change is for
  the adapter's internal scan report to carry `window_evidence: Complete(Vec<_>) |
  Unavailable(reason)` and convert to `Uncertain` before `decide`.
* Startup must not write `Crashed` before probing. `entry_transitions(Active)`
  (`mod.rs:207-210`) is the current pre-reconcile behaviour and conflicts with
  D1/§8.13.7; M3.5 removes it.

---

## 8. Deterministic test specification

Fakes are closures/fixtures at the probe boundary; no new dependency, no sleeps.

### 8.1 Ownership (headless)

| Test | Fixture | Expected |
|---|---|---|
| no candidate | complete probe, empty list | `NoRuntime` → `Spawn` from `Installed` |
| attributed with window | one verified main process + one NORMAL window | `LiveWindow { 1 }` → `Track` |
| attributed windowless | verified main, complete empty window scan | `LiveWindowless` → `Track`, no spawn |
| ambiguous candidate | marker matches, `exe` unreadable | `Uncertain`, Delta-gen 0, no transition, no spawn |
| foreign process | marker differs / user profile | not a candidate; probe of *this* app returns `NoRuntime` |
| exits during inspection | first read `Some`, second `None` | either `NoRuntime` (complete) or `Uncertain` (incomplete); never a panic |
| PID reuse | `ProcessIdentity` with wrong start ticks | not alive; no adoption |
| multiple candidates | two verified mains | `Uncertain { MultipleCandidates }`, no adoption |
| inaccessible metadata | `/proc` enumeration error injected | `Uncertain { EvidenceUnavailable }` |
| X11 unavailable | `DISPLAY` absent / tool error | `Uncertain`; Active row keeps `Active` |
| no duplicate while unresolved | `Installed` + `Uncertain` | `Refused`, history unchanged |
| later resolution | `Uncertain` then `LiveWindow` | second probe adopts; first wrote nothing |

These live in `core::coordinator` tests (pure) plus `chromium::process` /
`chromium::x11` unit tests for classification. `x11` tests use captured fixtures
(already the style at `x11.rs:294-340`).

> **Refined by M3.1 §4.** The "foreign process" row is only true for a process
> that does not own this application's `SingletonLock`. A live lock owner with a
> different marker is `Uncertain { SingletonOwnerUnverified }`, not `NoRuntime`;
> otherwise the lock would authorise a duplicate launch.

### 8.2 Tokens (headless)

| Test | Expected |
|---|---|
| normal retirement | terminal plan → `accept` returns plan, `current_token(app) == None`, `is_current(old) == false` |
| duplicate retirement | second `accept` of a terminal plan with the old receipt is impossible (not `Clone`); a later observation with the old token is dropped |
| terminal persistence failure | `commit_plan` `Err` → token still current, runtime entry retained |
| unexpected exit | end plan commits → retired in the same call |
| replacement generation | new token > old; old rejected |
| stale callback after replacement | dropped before state read (no registry call counted) |
| callback after restart | new coordinator has no token; reconcile mints a fresh one |
| failed launch then retry | failed plan retires; retry allocates a new generation |
| app-scoped isolation | token for A never matches B |

### 8.3 Engines (headless)

| Test | Expected |
|---|---|
| every observation for its engine | table cell from §6 applied |
| wrong-engine observation | `observe` → `Err(UnsupportedObservation)`; history/state/token unchanged |
| wrong-engine through `decide` | `Decision { [], None, None }` |
| stale token | no read, no write, no problem |
| delayed observation after terminal | dropped |
| duplicate/reordered terminal | second write attempted → `InvalidTransition`, history unchanged |

### 8.4 Graphical (gated per engine)

* Chromium: adopt existing window without writing `Crashed` (D1); windowless
  non-duplication; crash classification; stale lock after a real crash; window
  close → `Idle`.
* WebKit: close window during `Recovering`; web-process crash; load failure.
These are the existing suites (`tests/chromium_graphical.rs`,
`tests/webkit_graphical.rs`) extended, and are the gate for M3.3/M3.4.

---

## 9. Bounded implementation sequence

> **Superseded by `M3_1_CONTRACT_AMENDMENT.md` §9.** The M3.0 amendment is this
> document and M3.1; implementation is now M3.2 (coordinator, headless), M3.3
> (Chromium attribution + adoption + routing), M3.4 (WebKit). The phase sketches
> below are retained as history; their gates and stop conditions are restated
> and tightened in M3.1.

Each phase is independently committable and leaves the tree green.

### M3.0 — Contract amendment (documentation only)
* **Responsibility:** add `Presence::Uncertain` + `Uncertainty`, the completeness
  rule, token retirement in `accept`, and the engine-validation rule to
  `PHASE2B_4_ARCHITECTURE_AUDIT.md`.
* **Modules:** the audit only.
* **Tests:** none (documentation), but the amendment must specify the items in
  §8.1–§8.3 as obligations.
* **Acceptance:** §3.2/§3.3/§5.2/§6 text is normative and internally consistent.
* **Depends on:** sign-off of Q1/Q2 (§10).
* **Stop if:** either question is answered differently; re-derive §4 first.

### M3.1 — Coordinator semantics (headless)
* **Responsibility:** `Presence::Uncertain` behaviour, retirement in `accept`,
  engine guard in a new `observe` wrapper.
* **Modules:** `src/core/coordinator.rs` (and its tests) only.
* **Tests:** §8.1–§8.3 headless.
* **Acceptance:** every new row asserted with exact transitions/intent/token;
  `cargo test --locked` green; release run of the retirement and mismatch tests.
* **Depends on:** M3.0.
* **Graphical:** not required.
* **Stop if:** any existing pure-table invariant (§8.13) must change.

### M3.2 — Chromium evidence adapter (headless)
* **Responsibility:** classify the process/window/lock evidence into the new
  presence values; add completeness and `SingletonLock` guards. No routing.
* **Modules:** `src/chromium/process.rs`, `src/chromium/x11.rs`,
  `src/chromium/mod.rs` (scan/launch classification only).
* **Tests:** §8.1 fixtures; PID reuse; multiple candidates; inaccessible metadata;
  X11 unavailable.
* **Acceptance:** `launch_externally` refuses on `Uncertain`; no new spawn path;
  existing Chromium headless tests green.
* **Depends on:** M3.1.
* **Graphical:** not required, but the existing suite must still build.
* **Stop if:** the adapter would have to cache ownership across scans.

### M3.3 — Chromium routing (graphical gate)
* **Responsibility:** replace `entry_transitions`, local generations and direct
  `registry.transition` calls with `decide` + `commit_plan` + `accept`.
* **Modules:** `src/chromium/mod.rs`, `src/core/coordinator.rs` (no policy).
* **Tests:** graphical 10 existing + adopted-without-crash, windowless, crash.
* **Acceptance:** D1/D2/D5 scenarios pass; no `Crashed` on adoption; token
  retirement observed.
* **Depends on:** M3.2.
* **Graphical:** required — stop on any failure.
* **Stop if:** the graphical suite needs timing assumptions.

### M3.4 — WebKit routing (graphical gate)
* **Responsibility:** route `app_window::{entry_state, handle_event, shutdown}`.
* **Modules:** `src/ui/app_window.rs`, `src/core/coordinator.rs` (no policy).
* **Tests:** graphical 8 existing + close-during-recovering.
* **Acceptance:** D3 fixed; token retirement on `Unloaded`/`Crashed`; no idle
  events emitted by WebKit.
* **Depends on:** M3.1 (not M3.3).
* **Graphical:** required.
* **Stop if:** GTK signal ordering would require a thread.

### M3.5 — Startup reconciliation (graphical)
* **Responsibility:** `reconcile_all` in `AppContext::build`; adopt live
  Chromium runtimes; remove the pre-probe `Crashed`.
* **Modules:** `src/application.rs`, `src/chromium/mod.rs`.
* **Tests:** graphical restart-adoption; headless reconcile matrix already exists.
* **Acceptance:** D1 unreachable; no spawn during reconcile; WebKit rows untouched.
* **Depends on:** M3.3.
* **Graphical:** required.
* **Stop if:** reconciliation would need to write before probing.

---

## 10. Open questions and rejected alternatives

### 10.1 Open (bounded — both need a decision, not more code reading)

> **Resolved by `M3_1_CONTRACT_AMENDMENT.md`.** Q1 → refuse without an
> attribution capability (D1, M3.1 §3.2); Q2 → verified-dead-only staleness with
> a recorded lock-owner start-time sample (M3.1 §4); Q3 → a committed terminal
> `Error` retires the token and retains identity (M3.1 §5). The text below is the
> question as originally posed.

**Q1 — Native-Wayland launch policy.** Chromium attribution requires X11
(`--ozone-platform=x11`, `x11.rs:1-30`), and `list_windows` returns `NoDisplay`
when `DISPLAY` is unset (`x11.rs:94-96`). Today a launch proceeds anyway
(`mod.rs:314-451`), producing a runtime NEXUS can never attribute (F5). Two
consistent policies:

* **A (recommended):** refuse to spawn when `x11::is_available()` is false, with
  an actionable problem ("Chromium applications need X11/XWayland"). This keeps
  every tracked runtime attributable.
* **B:** allow the launch, register `Uncertain`, and never adopt. The browser
  runs unmanaged; the user is told. This preserves "Open works on Wayland" at the
  cost of a runtime NEXUS cannot observe, and it complicates D5.

A is smaller and preserves the audit's premise that a runtime is observable
evidence. B needs its own justification. **Decision required before M3.2.**

**Q2 — Stale-lock classification.** §3.3.5/.6 proposes: live owner PID without a
verified main process ⇒ `Uncertain`; dead owner (or a PID without the profile
marker) ⇒ stale ⇒ launch allowed. The dead-owner case is safe; the "PID reused by
an unrelated process" case is inferred from the absent profile marker and has not
been observed on this host. **Validate during M3.2 with a synthetic fixture
(lock file + dead PID) and one real Brave crash; if the inference fails, fall
back to "lock present ⇒ `Uncertain` only while the owner PID is alive".**

**Q3 — `Error` retirement.** §5.2.2 retires on `[Error]`. When
`LaunchFailed { alive: true }` leaves a browser running, the token is retired and
the process becomes unmanaged. This is the M1 behaviour (no token for that plan)
made explicit. Accepting it means a later `Uncertain`/`LiveWindow` probe can
re-adopt with a fresh token. **Confirm this is intended**; the alternative is to
retain the token for `Error` when the process is alive, which requires the
adapter to say "alive" in the plan and breaks the "token ⇒ monitored runtime"
simplicity.

### 10.2 Rejected alternatives

| Alternative | Why rejected |
|---|---|
| Treat unproven as `NoRuntime` (current behaviour) | directly violates "unproven must not be treated as proof of absence"; causes duplicate launch |
| Treat unproven as `LiveWindowless` (track it) | adopts a process NEXUS cannot prove it owns; a later window could be attributed across applications |
| Add `Presence::Foreign` | a foreign process is never a candidate for this application; the value would be unreachable without knowing the owning app |
| Two `Presence` variants (`CandidateUnproven`, `EvidenceUnavailable`) | same coordinator behaviour; only the problem code differs, which `Uncertainty` already selects |
| Adopt the lowest PID when several mains exist | fabricates ownership; Chromium's singleton makes the extra a real anomaly worth reporting |
| Persist tokens for restart continuity | §8.13.10 already rejects a persisted counter; no runtime binding survives the process |
| Retire tokens on `Idle` | `Idle` is a live runtime; the next window must be adoptable by the same identity |
| Retire before persistence | a failed commit would lose the identity of a possibly running runtime |
| Engine filter only in adapters | one forgotten emitter silently writes a wrong-engine state; defense in depth is cheap |
| Engine filter only in `decide` | would turn a programming error into a user-facing `Problem` dialog on every event |

### 10.3 Assumptions to verify during implementation

* `SingletonLock` is created early enough in Chromium startup to close the
  scan→spawn window. Not measured here; M3.2 validates with a real launch.
* `/proc/<pid>/exe` is readable for same-user browsers on this host. The
  permission-denied path is designed but not exercised.
* Debounce (`EMPTY_POLL_LIMIT = 2`, 1 Hz scan) is sufficient for a real
  background-window close. The graphical suite already covers the normal case.

---

## 11. Verdict

`CONDITIONAL`.

The ownership model, token retirement rule, engine matrix and event precedence
are internally consistent and implementable, and every phase has a bounded
responsibility and a test gate. Two decisions remain and are genuinely
product/policy choices rather than missing evidence: the native-Wayland launch
policy (Q1) and the stale-lock inference (Q2), with `Error` retirement (Q3) as a
confirmation. Each has a recommended default; approving them converts this audit
to `PASS` and unblocks M3.0.

Nothing in this audit was implemented. `PHASE2B_4_ARCHITECTURE_AUDIT.md` was not
modified; §3.2, §3.3, §5.2 and §6 are proposed amendments for M3.0.

> **Superseded by M3.1.** The verdict of record is `PASS` in
> `M3_1_CONTRACT_AMENDMENT.md` §11, which decides Q1–Q3 and supplies the
> regression contracts and the revised migration plan.

---

## 12. M3.4 additive amendment — explicit WebKit window close

Added during M3.4. This section is additive: the text above is the historical
record and is not rewritten.

The M3.2 observation table has no row for the WebKit path the M3.4 responsibility
names as `shutdown`. A window close is **not** `WindowGone` (Chromium's
"process alive, window gone") and must not be turned into a truncated spawn plan
inside the adapter. The coordinator therefore gains one WebKit-only observation:

```text
Observation::WindowClosed
```

with three additive rows and no change to any existing cell:

| State | Recorded | Intent |
|---|---|---|
| `Launching`, `Recovering` | `Error` — the launch never completed | `None` |
| `Active`, `Idle` | `Unloading`, `Unloaded` — the embedded runtime is gone | `None` |
| `Installed`, `Unloading`, `Unloaded`, `Crashed`, `Error` | nothing | `None` |

`WindowClosed` is in the WebKit engine set only; Chromium's `WindowGone` stays
Chromium-only. Both layers of the engine filter reject the other direction.

**Presence clarification.** M3.1 §6 already makes every WebKit presence other
than `NoRuntime` a contract violation, and §9 gives WebKit no probe. An embedded
runtime is the window's own `WebView`: it cannot exist without the window, cannot
outlive the NEXUS process, and a failed build is a synchronous `Err`. Therefore
`LiveWindow`, `LiveWindowless` and `Uncertain` are not producible for WebKit, and
`decide_reconcile` continues to return `Nothing` for the engine. The M3.4
mission's presence/adoption rows are recorded as inapplicable rather than
implemented against the operative contract.

`LastKnownRuntime.identity` for WebKit is the `WebView` pointer plus the adapter
generation. It is preserved across terminal plans and cleared by the next
accepted spawn; it is never used to re-adopt, because no WebKit probe path
exists.
