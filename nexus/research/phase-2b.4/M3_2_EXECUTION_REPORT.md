# NEXUS Phase 2B.4 — M3.2 Execution Report

**Scope:** coordinator ownership-uncertainty semantics, verified absence versus
incomplete observation, engine-specific observation filtering, terminal token
retirement after successful persistence, runtime identity preservation after
terminal `Error`, deterministic headless regression tests.

**Operative contract:** `research/phase-2b.4/M3_1_CONTRACT_AMENDMENT.md`
(superseding conflicting text in `M3_ARCHITECTURE_AUDIT.md` and
`PHASE2B_4_ARCHITECTURE_AUDIT.md`).

**Verdict:** **PASS** — with the forward routing conditions listed in §8.4.

---

## 1. Baseline Git state

Recorded before any edit.

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged | none |
| Unstaged | `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md`, `nexus/src/core/app_registry.rs`, `nexus/src/core/mod.rs`, `nexus/src/database/repositories.rs`, `nexus/src/error.rs`, `nexus/tests/registry_tests.rs` |
| Untracked | `M0_B_EXECUTION_REPORT.md`, `M1_1_CONTRACT_CLOSEOUT.md`, `M1_2_CONTRACT_AMENDMENT.md`, `M1_IMPLEMENTATION_REPORT.md`, `M2_1_RELEASE_SAFETY_REPORT.md`, `M2_IMPLEMENTATION_REPORT.md`, `M3_1_CONTRACT_AMENDMENT.md`, `M3_ARCHITECTURE_AUDIT.md`, `src/core/coordinator.rs` |

All pre-existing changes belong to M0–M2.1 and were left untouched. No file was
staged, committed, amended, rebased, reset, stashed, pushed, or switched.

Toolchain: `rustc 1.93.1`, `cargo 1.93.1`. `rustfmt`/`clippy` are not installed
(see §6). Build environment: `CARGO_HOME=/home/derka/freebuff4/.cargo`,
`CARGO_NET_OFFLINE=true`.

---

## 2. Files changed and why

| File | Change | Why |
|---|---|---|
| `nexus/src/core/coordinator.rs` | +977 lines (1303 → 2280): `Presence::Uncertain`, `Uncertainty`, `RuntimeIdentity`, `LastKnownRuntime`, origin-bound acceptance/retirement, `observe`, engine guard, amended §5.5 rows, 16 new tests | The M3.1 ownership, retirement and filtering contract |
| `nexus/src/error.rs` | +12 lines: `StaleRuntimeToken`, `UnsupportedObservation` | Checked rejection of a retired/replaced token and of an impossible engine/observation pair |
| `nexus/src/core/app_registry.rs` | +14 lines: `#[cfg(test)] Committed::for_test` | Lets coordinator unit tests present a receipt without a database; production constructor stays private and the type stays non-`Clone` |
| `nexus/research/phase-2b.4/M3_2_EXECUTION_REPORT.md` | new | This report |

No other production file was touched. `src/core/mod.rs` already exported
`coordinator`/`Committed` from M1.2 and needed no change.

Key locations:

| Item | Location |
|---|---|
| `Uncertainty` taxonomy | `coordinator.rs:66` |
| `RuntimeIdentity` (opaque) | `coordinator.rs:87` |
| `LastKnownRuntime` | `coordinator.rs:103` |
| `accept_for` / `accept_inner` | `coordinator.rs:287`, `:297` |
| Admission + retirement | `accept_inner`, `coordinator.rs:297-435` |
| `last_known_runtime` | `coordinator.rs:450` |
| `observe` entry point | `coordinator.rs:476` |
| `observation_is_supported` | `coordinator.rs:504` |
| `is_terminal` | `coordinator.rs:537` |
| §5.5 re-bind rows | `coordinator.rs:632` |
| `decide_observed` guard | `coordinator.rs:762` |
| `decide_reconcile` | `coordinator.rs:869` |
| `uncertainty_problem` | `coordinator.rs:1011` |
| `StaleRuntimeToken` / `UnsupportedObservation` | `error.rs:41`, `:46` |
| `Committed::for_test` | `app_registry.rs:68` |

---

## 3. Implemented contract behavior

### 3.1 Presence and uncertainty

`Presence` now has `Uncertain { reason: Uncertainty }`; `NoRuntime` keeps its
meaning of positively established absence. The six M3.1 reasons exist verbatim:

- `CandidateUnproven { count }` (E5)
- `MultipleCandidates { count }` (E2)
- `SingletonOwnerUnverified { pid }` (E5)
- `EvidenceUnavailable` (E4)
- `AttributionUnavailable` (E4, no X11 capability)
- `ConflictingIdentity` (E3)

`Uncertainty` is `Copy` with no strings, so `Presence` stays `Copy` and the pure
table keeps taking presence by value. Diagnostic detail (which path failed)
belongs to the adapter log; the coordinator emits one fixed, actionable problem
per reason.

`decide_request` handles uncertainty **before** the state match and after the
WebKit guard, so for every lifecycle state it produces:

- zero transitions,
- `Intent::None`,
- no token (allocation happens only in `accept`, and only for `Spawn`/`Track`),
- exactly one problem,
- no retained-record mutation.

`decide_reconcile` leaves `Installed`, `Unloaded`, `Crashed` and `Error`
untouched (`nothing()`), matching M3.1 §6 "not probed". For the five probed
states it propagates the uncertainty problem and still writes nothing.

### 3.2 Engine filtering, both layers

`observation_is_supported` is the exported engine/observation matrix:
WebKit → `LoadFinished`, `LoadFailed`, `RuntimeEnded`; Chromium →
`LaunchAccepted`, `LaunchFailed`, `WindowAttributed`, `WindowGone`,
`RuntimeEnded`.

Layer 1 (adapter emission): exposed as a predicate adapters must consult before
emitting. M3.3 wires it into Chromium/WebKit; M3.2 cannot edit those adapters.

Layer 2 (coordinator): `LifecycleCoordinator::observe(token, state, engine,
observation)` rejects, in order:

1. a token that is not current → `NexusError::StaleRuntimeToken`;
2. an observation the engine cannot produce → `NexusError::UnsupportedObservation`.

Both checks precede `decide_observed`, which performs no reads or mutations.
`decide_observed` itself starts with the same support check and returns
`nothing()`, so a direct caller still cannot create a transition, intent,
problem, token or write from an impossible pair.

### 3.3 Token lifecycle

`accept` keeps its M1.2 signature and never retires a token: it has no
generation to retire. `accept_for(origin, identity, receipt, decision)` is the
runtime-bound path and implements the normative order:

1. validate the receipt against the plan (`CommittedDecisionMismatch`);
2. reject a `Spawn` whose plan does not end in `Launching`/`Recovering`;
3. normalize a `Spawn`-with-problem to a non-tracking plan;
4. admit `origin` as the current generation, or reject it;
5. allocate exactly one generation for `Spawn`/`Track`, or retire `origin` for a
   committed terminal plan (`Unloaded`, `Crashed`, `Error`) with
   `intent == None`;
6. construct the `Plan`.

Retirement removes only `origin`, never whatever token happens to be current:
a token for a newer generation cannot be retired by an older plan. `Idle` is
not terminal and preserves the token. A repeated terminal retirement of the
**same retired generation** is an idempotent no-op (`Plan::Act` with
`Action::None`, no generation consumed, record unchanged). Any other stale
generation → `StaleRuntimeToken`, no mutation.

Failures (receipt mismatch, stale token, failed commit before `accept`) leave
the token, the generation counter and the retained record untouched, so the
observation can be retried.

### 3.4 `LastKnownRuntime` and terminal `Error`

A committed terminal plan retires authorization, not existence. On retirement
the coordinator stores:

```rust
LastKnownRuntime {
    app_id,
    retired_generation,
    identity: Option<RuntimeIdentity>,
}
```

`RuntimeIdentity { handle, incarnation }` is adapter-defined and opaque: M3.3
maps Chromium's `(pid, start_ticks)` into it, and `incarnation` is what rules
out PID reuse. Storing the record inside `accept_for` makes retirement and
identity retention atomic: there is no window in which the token is gone but
the identity is not recorded.

The record is visible only while no token is current (`last_known_runtime`
returns `None` under a live binding) and is cleared when a new runtime is
tracked. `clear_retained` lets an adapter discard it after classifying the
process as adopted/dead/foreign.

A later **request** probe on `Error`/`Unloaded` with a positively attributed
window re-binds through `[Launching, Active]` + `Intent::Track`; no process is
started or killed, and a fresh generation is allocated. Uncertainty on the same
row refuses, starts nothing and leaves the record intact. Verified death maps to
the existing spawn/recovery rows.

### 3.5 Startup reconciliation

The coordinator half of §7 is structural: `decide_reconcile` requires a
`Presence` before it can decide, never spawns, truncates any spawn tail, and
adopts a positively attributed runtime with a **zero-step** plan. That makes
"probe first" enforceable at the call site: there is no plan that writes
`Crashed` (or any recovery state) without evidence. An empty/uncertain/failed
probe produces no transitions and no generation.

---

## 4. Mapping to M3.1 requirements

| M3.1 requirement | Implementation | Evidence |
|---|---|---|
| D1 — `Uncertain` is a refusal | early return in `decide_request`; `nothing()` on unprobed reconcile rows | `uncertainty_never_records_spawns_adopts_or_allocates` |
| D2 — `NoRuntime` only from a completed probe | coordinator models the result; adapter must map E4 to `Uncertain` | `only_a_completed_probe_can_mean_absence` |
| D3 — terminal `Error` retires the token, not the identity | `accept_for` retirement + `LastKnownRuntime` | `terminal_commit_retires_only_the_matching_token`, `adoption_after_terminal_error_uses_a_fresh_generation` |
| D4 — uncertainty is never absence | no `Spawn`, no transition, token untouched | same A test; `uncertainty_preserves_retained_identity_and_resolves_later` |
| D5 — engine facts are not interchangeable | `observation_is_supported`, `observe`, total table | `decide_observed_is_total_for_wrong_engine_observations`, `observe_rejects_wrong_engine_and_stale_tokens_without_mutation` |
| D6 — retire only after a successful commit/receipt | ordering inside `accept_inner` | `receipt_mismatch_preserves_the_token_and_allocates_nothing`, `a_failed_commit_never_reaches_accept` |
| §5.2 step 3 retirement in `accept` | `accept_for` (origin-bound) | §8.1 deviation 1 |
| §5.2 step 4 retired callbacks dropped | `is_current` check at the top of `observe` | `observe_rejects_...`, `a_stale_terminal_observation_...` |
| §5.2 step 5 `LastKnownRuntime` | coordinator record; brand/profile adapter-side | §8.1 deviation 2 |
| §5.4 idempotent duplicate retirement | same-generation terminal repeat is a no-op | `repeated_terminal_retirement_is_idempotent` |
| §5.5 `Unloaded`/`Error` + `LiveWindow` | `[Launching, Active]` + `Track`; `Installed` refused with `RUNTIME_NOT_ADOPTED` | `request_rows_match_the_contract`, `a_live_runtime_after_error_is_rebound_not_spawned` |
| §6 matrix, all nine states | uniform uncertainty refusal | first A test |
| §6 WebKit uncertainty is `UNSUPPORTED_EVIDENCE` | guard precedes uncertainty handling | `request_rows_match_the_contract` |
| §6.2 timeouts are `Error`, not `Uncertain` | coordinator consumes the adapter's already-classified observation | no coordinator change needed |
| §7 startup probe order | zero-step reconcile adoption; spawn tails truncated | `reconciliation_probes_before_recovery_and_never_invents_a_crash` |
| §9 M3.2 test obligations A1/A4/B1–B3 | implemented | §5 matrix |

---

## 5. Test matrix

`src/core/coordinator.rs` runs 23 unit tests (7 pre-existing M1, 16 new). All
pass in debug and release.

### A. Uncertainty across all nine states

| Test | Assertion |
|---|---|
| `uncertainty_never_records_spawns_adopts_or_allocates` | 9 states × 2 requests × 6 reasons: zero transitions, `Intent::None`, one problem, plan `Refused` with no track; reconcile: `nothing()` on four unprobed states, problem on five probed states; 0 generations |
| `every_uncertainty_reason_is_actionable_and_distinct` | six distinct titles; every message names NEXUS and promises no start |
| `uncertainty_preserves_retained_identity_and_resolves_later` | identity survives an uncertain probe; a later `LiveWindow` probe tracks |

### B. Verified absence versus incomplete evidence

| Test | Assertion |
|---|---|
| `only_a_completed_probe_can_mean_absence` | `NoRuntime` spawns; four uncertainty reasons never do |

### C. Engine filtering

| Test | Assertion |
|---|---|
| `decide_observed_is_total_for_wrong_engine_observations` | 9 states × 7 impossible pairs → `nothing()` |
| `observe_rejects_wrong_engine_and_stale_tokens_without_mutation` | `UnsupportedObservation` and `StaleRuntimeToken`; generations/token unchanged |

### D. Token retirement

| Test | Assertion |
|---|---|
| `terminal_commit_retires_only_the_matching_token` | retired, record has generation/identity, no allocation |
| `idle_and_non_terminal_plans_keep_the_token` | `Active → Idle` preserves token and record |
| `repeated_terminal_retirement_is_idempotent` | second `[Error]` for the same generation is a no-op |
| `a_stale_terminal_observation_cannot_retire_a_newer_generation` | old token rejected, new token current, 2 generations |
| `receipt_mismatch_preserves_the_token_and_allocates_nothing` | `CommittedDecisionMismatch`; no mutation |
| `empty_and_non_tracking_plans_consume_no_generation` | `Plan::Nothing` and `Refused` consume 0 |
| `a_failed_commit_never_reaches_accept` | simulated `Err` commit leaves token/record/generation intact |

### E. Terminal `Error` with live identity

| Test | Assertion |
|---|---|
| `terminal_commit_retires_only_the_matching_token` | token retired, identity kept |
| `adoption_after_terminal_error_uses_a_fresh_generation` | fresh generation on `Track`; old callback rejected after re-bind |
| `a_live_runtime_after_error_is_rebound_not_spawned` | `[Launching, Active]`, `Track`, one generation |
| `uncertainty_preserves_retained_identity_and_resolves_later` | uncertain probe refuses without losing identity |

### F. Startup reconciliation

| Test | Assertion |
|---|---|
| `reconciliation_probes_before_recovery_and_never_invents_a_crash` | adopt is zero-step + one generation; no `Crashed`; uncertain reconcile writes nothing |
| `reconciliation_never_spawns_and_records_no_launch` (M1) | exhaustive over states/engines/presences |

No test uses a sleep, a clock, a thread or a real process.

---

## 6. Debug / release and repository validation

| Check | Result |
|---|---|
| `cargo test --locked` | **PASS** — 166 tests: 105 lib + 61 integration across the test targets + 0 doc |
| `cargo test --locked --lib core::coordinator` | **PASS** — 23/23 |
| `cargo test --locked --release` | **PASS** — 165 tests: 104 lib + 61 integration |
| `cargo test --locked --release --lib` | **PASS** — 104/104 |
| `cargo check --locked --all-targets` | PASS (no warnings) |
| `cargo build --locked` | PASS |
| `make check` (repo root) | PASS, exit 0 |
| `cargo fmt --check` | **NOT RUN** — rustfmt not installed |
| `cargo clippy --all-targets -- -D warnings` | **NOT RUN** — clippy not installed |

Debug/release delta (105 vs 104) is the pre-existing M2.1 `debug_assertions`-only
test; it is expected to be absent from the release build.

`make check` reports `fmt: SKIPPED (rustfmt is not installed)`,
`clippy: SKIPPED (clippy is not installed)`, `lint: python and bash syntax OK`.
Formatting was kept manually consistent with the file; it was not machine
verified.

---

## 7. Existing guarantees preserved

| Guarantee | Status |
|---|---|
| M1 pure decision model (`decide` free function, no clock/IO) | unchanged; `decide_never_allocates` still passes |
| M1.2 token-free decisions and receipt binding | unchanged; receipt checks remain the first validation |
| M2 transactional commits / writer serialization | untouched (`app_registry` only gained a `cfg(test)` factory) |
| M2.1 debug/release `Spawn`-with-problem behavior | unchanged (`debug_assert!` path intact) |
| Empty plan = zero writes | unchanged; `Plan::Nothing` and `Refused` allocate nothing |
| Lifecycle transition restrictions | unchanged; every table row still passes `check_transition` |
| Non-tracking refusals allocate nothing | unchanged and re-tested |
| `Committed` remains writer-private and non-`Clone` | unchanged; the test factory is `#[cfg(test)]` only |

All pre-existing tests pass unmodified except the M1 assertion that
`Unloaded + LiveWindow` is foreign, which M3.1 §5.5 explicitly supersedes; that
assertion now covers `Installed` (still refused) and the two new re-bind rows.

---

## 8. Deviations, assumptions and unresolved issues

### 8.1 Deviations (documented, not silent)

1. **Retirement is on `accept_for`, not `accept`.** `accept`'s M1.2 signature has
   no runtime identity, so it cannot know which generation a terminal plan
   belongs to. Retiring whatever is current would let a delayed callback retire
   a newer runtime — exactly what M3.2 §5 forbids. `accept` is now explicitly the
   token-less path (launch from `Installed`/`Unloaded`/`Error` with `NoRuntime`)
   and performs no retirement; all terminal plans must go through
   `accept_for(origin, …)`. M3.3 routing must use it.
2. **`LastKnownRuntime` is coordinator-side and atomic with retirement.**
   M3.1 §5.2 has the adapter write the record after `accept` returns. Doing that
   leaves a window in which the token is retired but the identity is not yet
   stored, and it cannot be tested headlessly. `accept_for` stores it instead.
   Brand/profile are not stored: the coordinator is engine-agnostic and has no
   profile source; they remain adapter fields in M3.3.
3. **Idempotent duplicate retirement returns a no-op plan.** A second terminal
   plan for the generation already in `LastKnownRuntime` returns
   `Plan::Act { action: None }` without mutation. A stale generation that is not
   the retained one returns `StaleRuntimeToken`.
4. **Reconcile propagates the problem for probed rows.** M1 suppressed all
   reconcile problems (`problem: None`). M3.1 §6 requires one problem per
   `Uncertain` cell, so the base request problem is preserved; the adapter logs
   it. Unprobed rows still return `nothing()`.
5. **`Uncertainty` count fields are `u8`.** A probe reporting more than 255
   candidates would saturate at the adapter boundary. It cannot change a
   decision (all counts > 1 are `MultipleCandidates`); the adapter should cap the
   diagnostic value.

### 8.2 Assumptions

- The adapter maps a **completed** probe with zero candidates to `NoRuntime` and
  any incomplete probe (E4), unproven candidate (E5), conflict (E3) or
  multi-main (E2) to the corresponding `Uncertain` reason. The coordinator
  cannot inspect `/proc`; B-tests prove the decision consequence, not the probe.
- "Positively attributed" is the adapter's classification; `LiveWindow` already
  means ownership is proven, which is why §5.5 can re-bind it.
- `Idle` means the process is alive; `RuntimeEnded` on `Idle` is handled by the
  existing table.

### 8.3 Unresolved (carried from M3.1, not regressions)

- **O1** uncertainty problem deduplication at scan frequency (1 Hz) is not
  implemented; no UI/scan loop exists in scope.
- **O2** `LastKnownRuntime` lifetime: kept until superseded by a new `Track` or
  cleared explicitly; no app-deletion hook exists in the coordinator.
- **O3** `Uncertain` blocks `Recover` indefinitely, by policy.
- **O4** `Installed + LiveWindow` remains refused (`RUNTIME_NOT_ADOPTED`).
- **O5** `Error + LiveWindowless` tracks at once; a later window is picked up by
  the next request/observation, as before.

### 8.4 Forward routing conditions for M3.3

- All runtime observations must go through `observe`, and all terminal plans
  through `accept_for`; plain `accept` must not be used for a bound runtime.
- Adapters must consult `observation_is_supported` before emitting (layer 1).
- The adapter must keep its runtime entry after a failed commit (M3.2 proves the
  coordinator half; the map is adapter-owned).
- Real SQLite commit failure, Chromium probing and adoption remain M3.3.

---

## 9. Scope confirmation

Not changed in M3.2:

- `src/chromium/**` (adapters, process probing, X11, singleton lock)
- `src/webkit/**`
- GTK/UI files
- database schema, migrations, repositories
- `Cargo.toml` / `Cargo.lock`, dependencies
- async runtime, processes, timers, threads

No installs, no commits, no staging, no branch operations.

---

## 10. Final Git state

Same branch and HEAD as baseline. Working tree:

| Kind | Files |
|---|---|
| Staged | none |
| Unstaged (pre-existing M0–M2.1) | `research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md`, `src/core/app_registry.rs` (M2 + M3.2 test factory), `src/core/mod.rs`, `src/database/repositories.rs`, `src/error.rs` (M2 + M3.2 variants), `tests/registry_tests.rs` |
| Untracked (M0–M2.1 reports) | `M0_B_EXECUTION_REPORT.md`, `M1_1_CONTRACT_CLOSEOUT.md`, `M1_2_CONTRACT_AMENDMENT.md`, `M1_IMPLEMENTATION_REPORT.md`, `M2_1_RELEASE_SAFETY_REPORT.md`, `M2_IMPLEMENTATION_REPORT.md`, `M3_1_CONTRACT_AMENDMENT.md`, `M3_ARCHITECTURE_AUDIT.md` |
| Untracked (M3.2) | `src/core/coordinator.rs`, `research/phase-2b.4/M3_2_EXECUTION_REPORT.md` |

`src/core/coordinator.rs` was already untracked at baseline (M1/M1.2 created
it); M3.2 edited it in place. Nothing unrelated was staged or overwritten.

---

## 11. Verdict

**PASS.**

The coordinator enforces the M3.1 contract: `Uncertain` is a uniform refusal
with one problem, no transition, no token and no write; `NoRuntime` remains
established absence; engine-impossible observations are rejected at the entry
point and inert in the table; terminal retirement is generation-bound,
idempotent, post-receipt and preserves `LastKnownRuntime`; adoption after
`Error`/`Unloaded` uses a fresh generation without spawning. All 16 new
regression tests and the full pre-existing suite pass in debug and release, and
`make check` exits 0. The two format/lint checks could not run because those
tools are not installed.

The forward conditions in §8.4 are obligations for M3.3, not defects in this
phase. M3.3 has not been started.
