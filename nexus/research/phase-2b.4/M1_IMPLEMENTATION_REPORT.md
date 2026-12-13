# NEXUS Phase 2B.4 / M1 — Pure Lifecycle Decision Model

**Status:** complete. The coordinator is implemented, headless-tested and inert.
No runtime, persistence, UI, database or lifecycle behaviour changed. Nothing was
committed or pushed.

**Authority:** `PHASE2B_4_ARCHITECTURE_AUDIT.md` §8.1–§8.12, §8.13.1–§8.13.10,
§9.1.1–§9.1.4 and §10 (M1 row), as amended by `M0_A_1_CONTRACT_REVIEW.md` (§7.2,
§8). Where the two disagree, M0-A.1 is operative.

---

## 1. Starting state

| Item | Value |
|---|---|
| Repository root | `/home/derka/Documents/Proj/light` |
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (M0-B C5) |
| Staged changes | none (`git diff --cached` empty) |
| Unstaged changes | none |
| Untracked | `nexus/research/phase-2b.4/M0_B_EXECUTION_REPORT.md` only |
| Stash | empty |
| Ignored paths | `.freebuff/`, `AGENTS.md`, `docs/MEMORY.md`, `nexus/target/`, the chat transcript; untouched |

All six M0-B commits (`57aac67`, `4b474dc`, `b11ad2f`, `d846df6`, `af4ba7c`,
`263a7e8`) were present on top of `44482a0`. The baseline was understood and
matched the authorization exactly; nothing was reset, cleaned, stashed or
rewritten.

---

## 2. Files created and modified

| File | Change | Lines |
|---|---|---|
| `nexus/src/core/coordinator.rs` | created — types, `decide`, `LifecycleCoordinator`, 21 headless tests | 1712 |
| `nexus/src/core/mod.rs` | modified — one declaration: `pub mod coordinator;` | +1 |

No other file was touched. `M0_B_EXECUTION_REPORT.md` remains untracked and
unmodified.

---

## 3. Public types and ownership

| Type | Shape | Owner / meaning |
|---|---|---|
| `Engine` | `WebKit`, `Chromium` | Caller; `Auto` is resolved before `decide`. |
| `Presence` | `NoRuntime`, `LiveWindow { windows }`, `LiveWindowless`, `Gone { clean: Option<bool> }` | Adapter probe; never invented by the model. |
| `RuntimeToken` | `{ app_id: Uuid, generation: u64 }` | Coordinator. Process-local, never persisted. |
| `Request` | `Open`, `Recover` | UI. |
| `Observation` | `LaunchAccepted`, `LaunchFailed`, `WindowAttributed`, `WindowGone`, `RuntimeEnded`, `LoadFinished`, `LoadFailed` | Adapter. |
| `Trigger` | `Request { request, presence }`, `Observed(Observation)`, `Reconcile { presence }` | Caller; carries the evidence. |
| `Transition` | `{ to: AppState, details: Option<String> }` | Pure data. |
| `Intent` | `None`, `Spawn`, `Track` | Pure obligation; no identity. |
| `Decision` | `{ transitions, intent, problem }` | Pure result; contains no token. |
| `Action` | `None`, `Spawn { token }`, `Track { token }` | Coordinator, after acceptance. |
| `Plan` | `Nothing`, `Act { transitions, action }`, `Refused { transitions, track, problem }` | Coordinator result. |
| `Problem` | `{ title, message }` | Operational failure; never a lifecycle state. |
| `Committed` | `{ app_id, transitions }`, crate-private constructor | Persistence proof for `accept`. |
| `LifecycleCoordinator` | `generations: u64`, `current: HashMap<Uuid, RuntimeToken>` | The single generation owner. |

`LifecycleCoordinator` owns no `WebView`, `Child`, GTK object, window, timer,
thread, connection or clock. `core/mod.rs` declares the module only; there are
no re-exports and no call sites.

---

## 4. The pure decision function

```rust
pub fn decide(state: AppState, engine: Engine, trigger: &Trigger) -> Decision
```

* Three arguments; the evidence is **inside** `Trigger`. There is no separate
  evidence parameter.
* A free function, not a method, so purity is structural: it has no `&mut self`,
  no registry, no counter, no clock, no filesystem, no UI and no `Uuid`
  allocation.
* `Decision` has no token field, and `Intent` is three unit variants, so no
  decision value can carry runtime identity.
* Total over every `(state, engine, trigger)`: state, engine, presence and
  observation are matched exhaustively; there are no wildcard arms over
  lifecycle states, triggers or observations. `Observation::LaunchFailed.alive`
  and `Observation::LoadFailed.message` are carried but not needed to select a
  row.

Evidence placement:

| Evidence | Carrier |
|---|---|
| Open/recover probe | `Trigger::Request { presence, .. }` |
| Adapter fact | `Trigger::Observed(Observation)` |
| Startup probe | `Trigger::Reconcile { presence }` |

`Request::Open` and `Request::Recover` select the same rows — the audit's table
makes no outcome distinction between them, and §8.8 has an Open on a `Crashed`
row enter `Recovering`. They differ only in the recorded `details` text.

---

## 5. Token-ownership boundary

```rust
impl LifecycleCoordinator {
    fn allocate(&mut self, app_id: Uuid) -> RuntimeToken;              // +1 generation
    pub fn accept(&mut self, committed: Committed, decision: Decision) -> Plan;
    pub fn is_current(&self, token: &RuntimeToken) -> bool;
    pub fn current_token(&self, app_id: Uuid) -> Option<RuntimeToken>;
    pub fn allocated_generations(&self) -> u64;
}
```

`accept` takes a `Committed` value, not a decision and a registry: a token can
only be produced for a plan whose transitions the writer already accepted. The
constructor of `Committed` is `pub(crate)` and, in this phase, has no production
caller; M2's `AppRegistry::commit_plan` will be the only one. A rejected plan
therefore produces no `Committed`, and `accept` is never reached, so no
generation is consumed. This was the only way to express the invariant without
implementing persistence in M1; it is documented here because it is the seam the
audit's `accept(&mut self, app_id, decision)` sketch assumed a registry for.

Mapping inside `accept` (matching §8.13.3's table):

| Decision | Plan | Token |
|---|---|---|
| `Intent::None`, no problem, no committed steps | `Nothing` | none |
| `Intent::None`, no problem, committed steps | `Act { action: None }` | none |
| `Intent::None`, problem | `Refused { track: None }` | none |
| `Intent::Spawn`, no problem | `Act { action: Spawn }` | exactly one |
| `Intent::Track`, no problem | `Act { action: Track }` | exactly one |
| `Intent::Track`, problem | `Refused { track: Some }` | exactly one |
| `Intent::Spawn`, problem | `Refused { track: None }` | none (`debug_assert`, downgraded) |

A token is inserted into `current` when allocated, so the previous token for that
application becomes stale. `is_current` is the minimal identity check needed by
the type model; no `observe` workflow and no stale-event persistence path was
implemented (M3/M4).

Proof that `decide` is token-free, in three independent senses:

1. **Type-level:** `Decision`/`Intent` have no variant or field that can hold a
   `RuntimeToken`; `RuntimeToken` is only reachable through `Action`/`Plan`.
2. **Signature-level:** `decide` is a free function over borrowed inputs; it has
   no receiver and no allocator, so there is no counter to increment.
3. **Behavioural:** `decide_never_allocates` runs every request and reconcile
   combination against a fresh coordinator and asserts `generations == 0` and an
   empty `current` map.

---

## 6. Decision-table coverage

### 6.1 Request rows

| State | Presence | Recorded | Intent |
|---|---|---|---|
| `Installed`, `Unloaded`, `Error` | `NoRuntime`, `Gone { .. }` | `Launching` | `Spawn` |
| `Installed`, `Unloaded`, `Error` | `LiveWindow` | none | `None` + foreign-runtime problem |
| `Installed`, `Unloaded`, `Error` | `LiveWindowless` | none | `Track` + windowless problem |
| `Crashed` | `NoRuntime`, `Gone { Some(_) }` | `Recovering` | `Spawn` |
| `Crashed` | `Gone { None }` | none | `None` + unavailable-evidence problem |
| `Crashed` | `LiveWindow` | `Recovering`, `Active` | `Track` |
| `Crashed` | `LiveWindowless` | `Recovering` | `Track` + windowless problem |
| `Launching`, `Recovering` | `NoRuntime`, `Gone { Some(_) }` | `Error` | `None` + "launch never completed" |
| `Launching`, `Recovering` | `Gone { None }` | none | `None` + unavailable-evidence problem |
| `Launching`, `Recovering` | `LiveWindow` | `Active` | `Track` |
| `Launching`, `Recovering` | `LiveWindowless` | none | `Track` + windowless problem |
| `Active` | `LiveWindow` | none | `Track` |
| `Active` | `LiveWindowless` | `Idle` | `Track` + windowless problem |
| `Active` | `NoRuntime`, `Gone { Some(true) }` | `Unloading`, `Unloaded`, `Launching` | `Spawn` |
| `Active` | `Gone { Some(false) }` | `Crashed` | `None` + "stopped unexpectedly" |
| `Active` | `Gone { None }` | none | `None` + unavailable-evidence problem |
| `Idle` | `LiveWindow` | `Active` | `Track` |
| `Idle` | `LiveWindowless` | none | `Track` + windowless problem |
| `Idle` | `NoRuntime`, `Gone { Some(true) }` | `Unloading`, `Unloaded`, `Launching` | `Spawn` |
| `Idle` | `Gone { Some(false) }` | `Crashed`, `Recovering` | `Spawn` |
| `Idle` | `Gone { None }` | none | `None` + unavailable-evidence problem |
| `Unloading` | `LiveWindow`, `LiveWindowless` | none | `None` + "still unloading" |
| `Unloading` | `NoRuntime`, `Gone { Some(_) }` | `Unloaded`, `Launching` | `Spawn` |
| `Unloading` | `Gone { None }` | none | `None` + unavailable-evidence problem |

### 6.2 Observation rows

| State | Observation | Recorded | Notes |
|---|---|---|---|
| `Launching`, `Recovering` | `LaunchAccepted { windows > 0 }`, `WindowAttributed` | `Active` | |
| `Launching`, `Recovering` | `LaunchAccepted { windows: 0 }` | none | a launch without a window is not evidence |
| `Launching`, `Recovering` | `LaunchFailed { alive: false }`, `RuntimeEnded` | `Error` | |
| `Launching`, `Recovering` | `LaunchFailed { alive: true }` | `Error` | process left running, never killed |
| `Launching`, `Recovering` | `LoadFinished { url_ok: true }` (WebKit) | `Active` | |
| `Launching`, `Recovering` | `LoadFinished { url_ok: false }` | none | non-`http(s)` URI |
| `Launching`, `Recovering` | `LoadFailed` (WebKit) | `Error` | |
| `Active` | `WindowGone` (Chromium) | `Idle` | |
| `Idle` | `WindowAttributed` | `Active` | |
| `Active` | `WindowAttributed` | none | `Active -> Active` is not an edge |
| `Idle` | `WindowGone` | none | already `Idle` |
| `Active`, `Idle` | `RuntimeEnded { clean: Some(true) }` (Chromium) | `Unloading`, `Unloaded` | |
| `Active`, `Idle` | `RuntimeEnded { clean: Some(false) }` (Chromium) | `Crashed` | |
| `Active`, `Idle` | `RuntimeEnded { clean: None }` (Chromium) | none | `Refused`, never guess |
| `Active`, `Idle` | `RuntimeEnded { .. }` (WebKit) | `Crashed` | web-process end |
| `Active`, `Idle` | `WindowGone` (WebKit) | none | a window callback is not destruction evidence |
| other states | every observation | none | no documented row |

No observation produces `Intent::Spawn`.

### 6.3 Reconcile rows (Chromium)

Reconcile evaluates the request rows with two restrictions: it never spawns and
never records a launch. `Launching`/`Recovering` are truncated from the plan; the
evidence-derived prefix is kept.

| State | Presence | Recorded | Intent |
|---|---|---|---|
| `Active` | `LiveWindow` | none | `Track` (adopt; D1 unreachable) |
| `Active` | `LiveWindowless` | `Idle` | `Track` |
| `Active` | `NoRuntime`, `Gone { Some(true) }` | `Unloading`, `Unloaded` | `None` |
| `Active` | `Gone { Some(false) }` | `Crashed` | `None` |
| `Active`, `Idle` | `Gone { None }` | none | `None` + unavailable-evidence problem |
| `Idle` | `LiveWindow` | `Active` | `Track` |
| `Idle` | `LiveWindowless` | none | `Track` |
| `Idle` | `NoRuntime`, `Gone { Some(true) }` | `Unloading`, `Unloaded` | `None` |
| `Idle` | `Gone { Some(false) }` | `Crashed` | `None` |
| `Launching`, `Recovering` | `LiveWindow` | `Active` | `Track` |
| `Launching`, `Recovering` | `LiveWindowless` | none | `Track` |
| `Launching`, `Recovering` | `NoRuntime`, `Gone { Some(_) }` | `Error` | `None` |
| `Unloading` | `NoRuntime`, `Gone { Some(_) }` | `Unloaded` | `None` |
| `Unloading` | `LiveWindow`, `LiveWindowless` | none | `None` |
| `Installed`, `Unloaded`, `Crashed`, `Error` | any | none | not probed |
| any | any, `Engine::WebKit` | none | WebKit rows untouched |

Reconcile never spawns (`reconciliation_never_spawns_and_records_no_launch`), and
never records `Launching` or `Recovering` for any state, engine or presence.

---

## 7. Deviation and ambiguity record

The following are deliberate, recorded decisions rather than silent
interpretations. None weakens an invariant; none required touching the lifecycle
state machine, persistence or a runtime.

1. **`Trigger` carries presence.** The audit sketches `Trigger::Request(Request)`
   and `Trigger::Reconcile` as unit variants, but §8.13.2 requires the evidence
   to travel inside the trigger. They are struct variants:
   `Request { request, presence }`, `Reconcile { presence }`. The three-argument
   `decide` and the single evidence channel are preserved.
2. **`Launching`/`Recovering` + `LiveWindowless` cannot record `Idle`.** The
   audit's row asks for `Idle`, but `AppState::allowed_next` gives
   `Launching -> {Active, Error}` and `Recovering -> {Active, Error}`. Rather than
   alter the frozen state machine (forbidden by the authorization and by
   §8.12), the decision records nothing, keeps the live runtime tracked, and
   reports the windowless problem. A later `WindowAttributed` moves the row to
   `Active`.
3. **Spawn plans add the mandatory `Launching` step.** For `Active` + clean
   `Gone`, the audit's row lists `Unloading, Unloaded` with action `Spawn`, and
   for `Unloading` it lists `Unloaded` with action `Spawn`. `Unloaded` and
   `Launching` are separate edges, and a spawned runtime must be recordable, so
   the plans include the `Launching` step the `Idle` rows already list. The
   `Crashed` and `Idle` + abrupt plans end in `Recovering`, the other launchable
   state.
4. **`Installed`/`Unloaded`/`Error` + `LiveWindowless` is a tracked refusal.**
   The table's generic "any probe → `Launching`/`Spawn`" row would duplicate a
   live runtime. The dedicated windowless rows (`Idle`, §8.9) forbid duplication
   and termination, so the same rule is applied here: no transition, one
   `Track`ing token, one problem.
5. **`Installed`/`Unloaded`/`Error` + `Gone { clean: None }` spawns.** Those rows
   already claim no runtime, so the missing cleanliness classification cannot
   change the outcome. For rows that claim a live runtime, `clean: None` still
   writes nothing.
6. **`LaunchAccepted { windows: 0 }` is not evidence.** A launch that reports
   success without a window has not yet produced the window the row needs;
   recording `Error` would assert a failure that has not occurred, and `Active`
   would assert a window that does not exist. Nothing is recorded.
7. **A WebKit presence other than `NoRuntime` is refused.** An embedded runtime
   cannot outlive the process, so any other probe answer is an adapter contract
   violation; the model refuses rather than guessing. This is the only case in
   which `Installed + WebKit` does not launch.
8. **`Committed` is the seam, not a fake database.** `accept` requires proof of a
   successful commit instead of inventing persistence. The constructor is
   `pub(crate)`; until M2 adds `AppRegistry::commit_plan`, only this module's
   tests construct one, so it carries
   `#[cfg_attr(not(test), allow(dead_code))]`.
9. **`Refused` with a `Track` intent records transitions.** This is the audit's
   documented shape (`Idle` entry, `Crashed` with a surviving runtime). The
   `Refused` variant has no action field, so a refusal cannot express a start.

### Unresolved

None requiring review. The two ambiguities encountered (trigger evidence
placement, and the unreachable `Idle` row) were resolved within the stated
constraints and are recorded above; neither required changing lifecycle
semantics, persistence or a runtime.

---

## 8. Test methodology and counts

Tests live in `nexus/src/core/coordinator.rs` (`#[cfg(test)] mod tests`) because
the `Committed` constructor is crate-private. They are deterministic, headless
and use no database, browser, display, network, sleep or external process.

| Test | Obligation |
|---|---|
| `every_request_combination_is_valid` | 9 states × 2 engines × 2 requests × 6 presences |
| `every_observation_combination_is_valid` | 9 states × 2 engines × 12 observations |
| `reconciliation_never_spawns_and_records_no_launch` | 9 × 2 × 6; never `Spawn`, never a launch edge |
| `request_rows_match_the_contract` | documented request rows, including engine-specific and no-write cases |
| `observation_rows_match_the_contract` | documented observation rows, WebKit vs Chromium |
| `reconcile_rows_match_the_contract` | Active/Idle/Gone-clean/Gone-abrupt/unknown evidence |
| `decide_never_allocates` | purity: no generation and no token from `decide` |
| `a_spawn_allocates_exactly_one_generation` | one generation, correct `app_id`, token current |
| `a_track_plan_allocates_exactly_one_generation` | adoption allocates one, writes nothing |
| `nothing_consumes_no_generation` | `Plan::Nothing`, counter unchanged |
| `a_non_tracking_refusal_consumes_no_generation` | `Refused { track: None }`, counter unchanged |
| `a_tracking_refusal_allocates_one_generation_and_starts_nothing` | `Refused.track` is identity only |
| `a_rejected_commit_consumes_no_generation` | no `Committed`, no `accept`, no generation |
| `replacement_tokens_are_strictly_newer_and_invalidate_the_previous_one` | monotonic replacement; old rejected, new accepted |
| `tokens_belong_to_their_own_application` | correct `app_id`; wrong app rejected |
| `generation_values_strictly_increase_across_applications` | one global, strictly increasing counter |
| `a_recorded_state_change_yields_an_act_without_action` | `Act { action: None }` |
| `a_problem_without_an_edge_writes_nothing_and_is_refused` | no write, one problem |
| `a_spawn_with_a_problem_is_a_programming_error` | `debug_assert` fires (§8.13.4) |
| `plan_shapes_are_reachable_only_in_documented_form` | empty `Act`, `Refused` shape |
| `stale_tokens_are_recognisable_after_replacement` | minimal stale-token identity semantics |

Counts (observed):

| Suite | Before | After |
|---|---|---|
| `src/lib.rs` unit tests | 64 | **85** (21 new: 21 coordinator) |
| Integration tests (8+17+8+5+7+8) | 53 | 53 |
| **Headless total** | **117** | **138** |

---

## 9. Validation results

All commands run in `/home/derka/Documents/Proj/light/nexus` except `make check`
(repository root).

| Gate | Result |
|---|---|
| `cargo test --locked` | **PASS** — 138 tests, 0 failed; both graphical suites skipped themselves as designed (8 WebKit, 10 Chromium) |
| `cargo check --locked --all-targets` | **PASS** — exit 0, no warnings |
| `cargo build --locked` | **PASS** — exit 0 |
| `make check` | **PASS** — exit 0; release harness + app tests, `lint: python and bash syntax OK` |
| `cargo fmt --check` | **NOT RUN** — rustfmt is not installed (`error: no such command: fmt`) |
| `cargo clippy --all-targets -- -D warnings` | **NOT RUN** — clippy is not installed (`error: no such command: clippy`) |

`make check` prints `fmt: SKIPPED (rustfmt is not installed)` and
`clippy: SKIPPED (clippy is not installed)`. No tool was installed.
`cargo check` is not claimed as a substitute for clippy.

No graphical test was run or required: M1 changes no runtime behaviour and adds
no call site. No persistence or database test is claimed; `commit_plan` does not
exist yet.

---

## 10. Scope compliance

Confirmed, by diff and by construction:

* **Runtime:** `ChromiumHost`, `WebKit`, `app_window`, `AppContext`, dashboard and
  launch flow are untouched; no process discovery, monitoring, attribution or
  browser launch changed.
* **Persistence:** no `AppRegistry::commit_plan`, no change to
  `AppRegistry::transition`, no SQLite schema or migration change.
* **Lifecycle:** no state added or removed, no edge added, removed or reordered;
  `lifecycle.rs` is unchanged.
* **Wiring:** nothing calls the coordinator; no existing path was routed through
  it; no startup reconciliation, `request`, `observe`, `reconcile_all` or
  `delete` workflow was implemented.
* **Architecture:** no runtime trait, dynamic dispatch, thread, scheduler, Tokio,
  dependency or package. `Cargo.toml` and `Cargo.lock` are unchanged.
* **Graphical tests:** unmodified.
* **Ignored files:** `docs/MEMORY.md`, `.gitignore`, `AGENTS.md` and the agent
  files were not read for modification or touched.
* **Git:** nothing committed, nothing pushed, no history rewritten.

---

## 11. Final Git state

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (unchanged; no commit) |
| Modified | `nexus/src/core/mod.rs` (+1 line, unstaged) |
| Untracked | `nexus/src/core/coordinator.rs`, `nexus/research/phase-2b.4/M1_IMPLEMENTATION_REPORT.md`, `nexus/research/phase-2b.4/M0_B_EXECUTION_REPORT.md` |
| Staged | none |
| Remote | no upstream configured; no push performed |

The working tree contains exactly the two authorized M1 source changes, this
report, and the pre-existing untracked M0-B report.

**Explicit confirmation:** no commit was created and no push occurred.

---

## 12. What M1 did not do

No `AppRegistry::commit_plan` or `BEGIN IMMEDIATE` writer (M2). No adapter
routing, no D1/D2/D3/D4/D5 fix, no startup reconciliation (M3–M6). No
`observe(token, event)` workflow; `is_current` is only the identity predicate the
integration phases will use. No persistence, no stale-event rejection path and no
UI integration.
