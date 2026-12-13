# NEXUS Phase 2B.4 / M1.2 — Coordinator Contract Amendment

**Status:** documentation and test-specification only. No source, test, schema,
migration, manifest or dependency file was changed. Nothing was committed,
amended, rebased, reset, stashed or pushed. M2 was not started.

**Verdict:** `PASS` for the amended contract. The two disputed presence rows now
match the frozen state machine, the receipt is structurally closed, and the
empty-plan rule is normative. M2 can implement `AppRegistry::commit_plan`
without deciding new lifecycle policy. Four implementation obligations are
*inside* M2's scope (§6.3); none of them is a contract ambiguity.

---

## 1. Baseline and authority

### 1.1 Recorded before any edit

From `nexus/`, before reading or writing anything:

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (M0-B C5) |
| Staged | none |
| Unstaged | `nexus/src/core/mod.rs` (+1 line: `pub mod coordinator;`) |
| Untracked | `nexus/src/core/coordinator.rs`, `M0_B_EXECUTION_REPORT.md`, `M1_IMPLEMENTATION_REPORT.md`, `M1_1_CONTRACT_CLOSEOUT.md` |
| Coordinator | 1712 lines, 21 `#[test]` functions |
| Audit before edit | 2133 lines |

This is identical to the baseline recorded by `M1_1_CONTRACT_CLOSEOUT.md` §1, so
the tree has not moved since the M1 review.

### 1.2 Documents read

| Document | What was used |
|---|---|
| `M1_1_CONTRACT_CLOSEOUT.md` | the two questions, the receipt findings, prerequisites P1/P2/P3/P4 |
| `M0_A_1_CONTRACT_REVIEW.md` §7.2 | authoritative token-separation rules |
| `M0_A_CHECKPOINT_AUDIT.md` §9 | summary of the §8 clarification and its retained-history convention |
| `PHASE2B_4_ARCHITECTURE_AUDIT.md` §4.1, §8.2–§8.13, §9, §10 | the operative contract and migration sequence |

### 1.3 Source read

| File | What was read |
|---|---|
| `nexus/src/core/coordinator.rs` | whole file: types 33–180, `Committed` 184–212, coordinator 216–325, `decide` 344–352, request rows 354–492, observation rows 494–592, reconcile 594–641, tests 737–1712 |
| `nexus/src/core/lifecycle.rs` | `AppState` 16–39, `allowed_next` 92–107, `check_transition` 118–127 |
| `nexus/src/core/app_registry.rs` | whole file: `new` 29–35, `state` 186–190, `transition` 195–230 |
| `nexus/src/database/repositories.rs` | `AppRepository` 16–115, `LifecycleRepository` 208–275 |
| `nexus/src/database/connection.rs` | `open` 15–23, `configure` 34–48 |
| `nexus/src/error.rs` | `NexusError` variants |
| `nexus/src/chromium/mod.rs` | existing-runtime refusal 352–372 |
| `nexus/src/chromium/process.rs` | attribution 277–306 |

`grep -rn "require_rowcount" nexus/src` returns **no matches**: the audit's
sketch named a method that does not exist, and `AppRepository::touch`
(`repositories.rs:105-111`) discards the affected-row count.

### 1.4 Which document is authoritative where they conflict

This was decided per topic, not by choosing the easiest wording:

| Topic | Authoritative source | Reason |
|---|---|---|
| Legal lifecycle edges | `nexus/src/core/lifecycle.rs:92-107`, restated in audit §4.1 | frozen Phase 1 state machine; every other document describes it |
| Decision content per `(state, probe)` | audit §8.4, **except** the rows amended here | it is the contract table; M1 is evidence of behaviour |
| Token allocation order and purity | audit §8.13.10 + `M0_A_1_CONTRACT_REVIEW.md` §7.2 | the clarification that resolved the purity contradiction |
| Persistence strategy | audit §8.13.6 as amended by M1.2 | it names the lock order that actually serializes |
| Receipt ownership and binding | **new** audit §8.13.11 | no earlier section defined it |
| What M1 *does* | `coordinator.rs` | evidence, not law; it may not override §4.1 or §8.13 |

The audit's own `§8.13` notice is the precedence rule: marked superseded text is
history, unmarked text is operative. This amendment follows the same convention:
nothing was deleted, and every replaced statement is quoted in a marked block.

Note the one place where M1 already deviated from the audit and was **right**:
`Trigger` is a struct variant carrying `Presence` (`coordinator.rs:95-104`),
because §8.13.2 requires the evidence to travel inside the trigger. That
deviation is recorded in the module header (`coordinator.rs:14-19`) and is not
changed here.

---

## 2. Exact amendments applied

All edits are in `PHASE2B_4_ARCHITECTURE_AUDIT.md`; this report is the second
file. Line numbers refer to the post-edit file.

| # | Location | Amendment |
|---|---|---|
| A1 | §8.4 request table | `Installed`/`Unloaded`/`Error` spawn row narrowed from `any` to `NoRuntime`, `Gone { .. }` |
| A2 | §8.4 request table | new `Installed`/`Unloaded`/`Error` + `LiveWindowless` row: none, `RefuseWindowless`, `Intent::Track`, token on acceptance |
| A3 | §8.4 request table | `Launching`/`Recovering` + `LiveWindowless` changed from `Idle` to `none`, with the §4.1 reason inline |
| A4 | §8.4 note | **M1.2** block: the three changes, the rejected `Idle` edge, the Chromium-only qualifier |
| A5 | §8.5 note | `transition_plan`'s `Result<AppState>` is the legacy wrapper; `commit_plan` returns `Result<Committed>`; `Persisted` = `Committed` |
| A6 | §8.12 never-list | new bullet: never mint for an uncommitted plan or accept a receipt that does not describe the plan |
| A7 | §8.13 notice | **M1.2** notice naming A1–A4, §8.13.3, §8.13.6 and §8.13.11 |
| A8 | §8.13.3 `accept` | signature changed to `accept(committed: Committed, decision: Decision) -> Result<Plan>`; checked mismatch and `Spawn`-empty guards added; old signature recorded as superseded |
| A9 | §8.13.3 note | **M1.2** block: failed commit ⇒ no `accept`; mismatch ⇒ `Err` in every build; `Spawn`-empty rejected; `Spawn + problem` still fails safe |
| A10 | §8.13.6 pseudocode | empty-plan early return added; tuple `steps` used; `touch` only for non-empty plans; `require_rowcount` given the affected count and flagged as non-existent today |
| A11 | §8.13.6 note | **M1.2** block: `require_rowcount` missing, `touch` discards its count, and why the empty return matters |
| A12 | §8.13.9 | new obligations 7 (receipt binding, release mode), 8 (empty plan is zero-write), 9 (the disputed rows and WebKit) |
| A13 | **new §8.13.11** | normative receipt ownership, binding, failure behaviour, allocation ordering, empty-plan semantics, non-changes |

The audit grew from 2133 to 2355 lines. No original finding, defect, trace or
verdict was altered.

---

## 3. Before/after wording

### 3.1 §8.4 — the two disputed rows

**Before (retired).**

```
| `Installed`, `Unloaded`, `Error` | any | `Launching` | `Spawn` |
| `Launching`, `Recovering` (stale) | `LiveWindowless` | `Idle` | `RefuseWindowless` |
```

**After (operative).**

```
| `Installed`, `Unloaded`, `Error` | `NoRuntime`, `Gone { .. }` | `Launching` | `Spawn` |
| `Installed`, `Unloaded`, `Error` | `LiveWindowless` | none | `RefuseWindowless`: `Intent::Track`, token allocated on acceptance; never duplicate or terminate |
| `Launching`, `Recovering` (stale) | `LiveWindowless` | none — `Idle` is not an edge from either state (§4.1) | `RefuseWindowless`: `Intent::Track`, token allocated on acceptance |
```

**Question A — why `none`, not `Idle`.** `lifecycle.rs:92-107` permits
`Launching → {Active, Error}` and `Recovering → {Active, Error}` only;
`check_transition` rejects everything else (`lifecycle.rs:118-127`), and
`transition` validates before opening its transaction (`app_registry.rs:202-214`).
`Idle` is not a legal destination, and self-transitions are rejected too.

Three statements in the audit could not all hold: §4.1 lists no
`Launching/Recovering → Idle` edge, §8.4 asked for one, and §8.12 forbids
changing lifecycle semantics ("no new states, no removed edges"). M1 chose the
only option compatible with §4.1 and §8.12: record nothing, keep tracking, report
`WINDOWLESS_RUNTIME` (`coordinator.rs:426-432`). Adding the two edges would need
its own authorization and would weaken D2 — a launch whose window never appears
would stop being detectable as a stale launch and could sit in `Idle` forever.
It is therefore **not** part of this amendment, and the rejection is written into
the audit note rather than left for a future reader to rediscover.

**Question B — the split row.** The old `any` row was already not literal: the
table's last row carved `LiveWindow` out of it, and §8.9 forbids duplicating a
windowless runtime. M1 refuses instead of spawning (`coordinator.rs:382-388`),
which also avoids recording a `Launching` for a launch that will not happen.
Splitting the row makes the table say what the model already does.

**Consistency with reconciliation and token replacement.**

* `decide_reconcile` (`coordinator.rs:594-641`) evaluates the request rows and
  truncates only when the base intent is `Spawn`. For `Launching`/`Recovering` +
  `LiveWindowless` the base intent is `Track`, so nothing is truncated:
  `Decision { transitions: [], intent: Track, problem: None }` →
  `Plan::Act { action: Track }`. A restarted NEXUS re-adopts the runtime, writes
  nothing, spawns nothing, and allocates a fresh generation on acceptance.
* `Installed`/`Unloaded`/`Crashed`/`Error` are outside the reconcile probe set
  (`coordinator.rs:604-607`), so the new `Installed + LiveWindowless` row is
  request-triggered only. Startup never evaluates it.
* Replacement is unchanged: `accept` overwrites `current[app_id]`
  (`coordinator.rs:266-270`), so the token minted for an adoption invalidates the
  previous one, and `is_current` rejects the old identity before any read or
  write.

### 3.2 §8.13.3 — `accept`

**Before (superseded, quoted in the audit note).**

```rust
fn accept(&mut self, app_id: Uuid, decision: Decision) -> Result<Plan> {
    let committed = self.registry.commit_plan(app_id, &decision.transitions)?;
    debug_assert_eq!(committed, decision_states);
    ...
}
```

**After (operative).**

```rust
fn accept(&mut self, committed: Committed, decision: Decision) -> Result<Plan> {
    if committed.steps() != planned_steps(&decision) {
        return Err(NexusError::CommittedDecisionMismatch { .. });
    }
    if decision.intent == Intent::Spawn && committed.steps().is_empty() {
        return Err(NexusError::CommittedDecisionMismatch { .. });
    }
    let app_id = committed.app_id();
    let committed = committed.into_states();
    ...
}
```

The old form was "split": `accept` took an `app_id` and called the writer itself.
That cannot enforce ownership, because the receipt type then has to be public and
the writer's caller is the coordinator. The operative form receives a receipt
that only the writer can build. The mismatch check is an `if`, not
`debug_assert!`, because release builds must reject it (the M1 hole: a release
`accept(Committed::new(app, []), spawn_decision)` returned
`Plan::Act { transitions: [], action: Spawn }`).

### 3.3 §8.13.6 — empty plans

**Before (retired sketch, offending lines).**

```rust
AppRepository::new(&tx).touch(app_id, &now)?;          // unconditional
AppRepository::new(&tx).require_rowcount(app_id, 1)?;  // method does not exist
```

**After (operative).**

```rust
if steps.is_empty() {
    self.require_app(app_id)?;            // missing → NotFound, no receipt
    return Ok(Committed::new(app_id, Vec::new())); // no event, no touch, no allocation
}
...
for (to, details) in steps { ... }
AppRepository::new(&tx).touch(app_id, &now)?;          // non-empty plans only
AppRepository::new(&tx).require_rowcount(touched, app_id, 1)?;
```

The unconditional `touch` contradicted §8.13.9.1 ("`Act` with empty transitions
performs no write") and made every adoption a database write. The tuple mismatch
(`step.to` against a `(AppState, Option<&str>)` signature) is fixed at the same
time. `require_rowcount` is flagged as a method M2 must add, or `touch` must
return the count; today a deleted row makes the `UPDATE` succeed with 0 rows.

---

## 4. Normative receipt and empty-plan semantics

These are §8.13.11 in the audit, restated here as the M2 contract.

### 4.1 Ownership

`Committed` lives with the writer (`core/app_registry.rs`, or a `core/commit.rs`
used only by it). Fields private; constructor not `pub` and not `pub(crate)`;
public surface limited to `app_id()`, `steps()`, `into_states()`. It is **not**
`Clone` and `accept` consumes it, so one receipt authorises at most one
allocation. No module outside the writer can name a constructor.

### 4.2 Binding

The receipt binds `app_id` and the exact ordered committed sequence of
`(AppState, Option<String>)` — states **and** `details`, because `details` is
persisted with the event. It does not bind a decision identity: `decide` is a
pure free function and `Decision` carries no identity, no app id and no token,
and cannot without breaking §8.13.10. Structural equality of the committed plan
is the exact representation; two decisions with the same transition list are the
same plan and produce the same persisted effect.

### 4.3 Failure behavior

`accept` returns `Result<Plan>`. A mismatch, a receipt for another application,
or a receipt for a plan the writer rejected returns a distinguishable error
(`NexusError::CommittedDecisionMismatch`), never a `Plan`, never a panic, never a
token, never a `current` update. `Intent::Spawn` with an empty receipt is the
same error: it would start a runtime that no `Launching` row claims, and the
table never produces it.

### 4.4 Allocation table

| Path | Rows written | Generation |
|---|---|---|
| `commit_plan` returns `Err` | none | **0** — no receipt, `accept` not called |
| mismatch / `Spawn` with empty receipt | none (rejected) | **0** |
| `Nothing` (empty plan) | none | **0** |
| `Act { Action::None }` | 0..n, committed | **0** |
| `Refused` non-tracking | 0..n, committed | **0** |
| `Act { Action::Spawn }` | ≥1, committed | **1** |
| `Act { Action::Track }` | 0..n, committed | **1** |
| `Refused { track: Some }` | 0..n, committed | **1** |

Generations are strictly increasing, process-local and never persisted. A
replacement runtime receives a fresh generation and the previous token becomes
stale before any observation can use it.

### 4.5 Empty-plan rules

`commit_plan(app_id, &[])` must: verify the row exists; return a receipt for
exactly that empty plan; write no event; not update `updated_at`; open no write
transaction; return `Err(NotFound)` when the row is missing (so no token can be
minted for a deleted app); allocate nothing itself.

This is what makes tracked refusals and adoption decisions legitimate: both have
zero lifecycle transitions but still need a token to keep observing a verified
runtime. The existence check is not serialized against a concurrent delete and
does not need to be — the receipt authorises no write, the row is unchanged, and
the first observation fails closed on the `lifecycle_events.app_id →
applications.id` foreign key. Taking `BEGIN IMMEDIATE` to prove a negative would
serialize every adoption against every writer for no state change; that
trade-off is recorded in §8.13.11.5 rather than left implicit.

---

## 5. Test specification

No test was added, changed or run for this task. The existing 21 coordinator
tests were run by M1.1 (`cargo test --lib core::coordinator`: 21 passed), and
that result is **not** re-claimed here; the tree is unchanged in source, and this
task changed no code.

Phase ownership: **M2** = headless coordinator/registry tests; **M3** (Chromium)
and **M4** (WebKit) = evidence production and graphical tests; **M5** = startup
reconciliation integration.

### 5.1 Disputed decision rows (M2, headless)

For each row, assert the **exact** `Decision`, then the exact `Plan` after
acceptance, then the generation delta and the absence of a write.

| Row | Transitions | Intent | Problem | Plan after accept | Δgen | Rows written |
|---|---|---|---|---|---|---|
| `Launching` + `LiveWindowless` | `[]` | `Track` | `WINDOWLESS_RUNTIME` | `Refused { [], Some(token), problem }` | 1 | 0 |
| `Recovering` + `LiveWindowless` | `[]` | `Track` | `WINDOWLESS_RUNTIME` | `Refused { [], Some(token), problem }` | 1 | 0 |
| `Installed` + `LiveWindowless` | `[]` | `Track` | `WINDOWLESS_RUNTIME` | `Refused { [], Some(token), problem }` | 1 | 0 |
| `Unloaded` + `LiveWindowless` | `[]` | `Track` | `WINDOWLESS_RUNTIME` | `Refused { [], Some(token), problem }` | 1 | 0 |
| `Error` + `LiveWindowless` | `[]` | `Track` | `WINDOWLESS_RUNTIME` | `Refused { [], Some(token), problem }` | 1 | 0 |
| `Crashed` + `LiveWindowless` (contrast) | `[Recovering]` | `Track` | `WINDOWLESS_RUNTIME` | `Refused { [Recovering], Some(token), problem }` | 1 | 1 |

Additional obligations for these rows:

* `token.app_id == app`; `token` is `is_current`; any previous token for the app
  is no longer current.
* No `Plan` value in these cases carries a start action: `Refused` has no action
  field, and the plan is assertion-checked as `Refused`, not merely "not Spawn".
* `state(app)` and `history(app).len()` are unchanged; `updated_at` is
  bit-identical (use a sentinel value the clock cannot produce, as §8.13.6 does).
* `decide_reconcile(Launching | Recovering, Chromium, LiveWindowless)` →
  `Decision { [], Track, None }`; after accept → `Act { [], Track }`, Δgen 1,
  zero rows.
* `decide_reconcile(Installed | Unloaded | Error, Chromium, LiveWindowless)` →
  `Decision { [], None, None }`; accept → `Nothing`, Δgen 0.
* A `Launching`/`Recovering` decision never emits `Idle`, and the table's `Idle`
  edge absence is asserted through `AppState::check_transition`.

### 5.2 Engine-specific evidence (M2 decision tests; M3/M4 evidence tests)

WebKit must not accept Chromium-shaped evidence. For every state, with
`Presence::LiveWindow { windows: 1 }`, `LiveWindowless`, `Gone { Some(true) }`,
`Gone { Some(false) }` and `Gone { None }`:

| Assertion | Expected |
|---|---|
| `decide(state, WebKit, Request{Open, presence})` | `{ transitions: [], intent: None, problem: UNSUPPORTED_EVIDENCE }` |
| after accept | `Refused { [], track: None, problem }`, Δgen **0** |
| `decide(state, WebKit, Reconcile{presence})` | `Nothing`, Δgen 0 |

Observation rows, exact per engine (M2 asserts the pure decision):

| State | Observation | Chromium | WebKit |
|---|---|---|---|
| `Launching`, `Recovering` | `LaunchAccepted { windows: 0 }` | `[]` | `[]` |
| `Launching`, `Recovering` | `LaunchAccepted { windows: 1 }` | `[Active]` | `[Active]` |
| `Launching`, `Recovering` | `WindowAttributed { .. }` | `[Active]` | `[Active]` |
| `Launching`, `Recovering` | `LoadFinished { url_ok: true }` | `[Active]` (tolerated) | `[Active]` |
| `Launching`, `Recovering` | `LoadFinished { url_ok: false }` | `[]` (tolerated) | `[]` |
| `Launching`, `Recovering` | `LoadFailed` | `[Error]` (tolerated) | `[Error]` |
| `Launching`, `Recovering` | `LaunchFailed { alive: true }` | `[Error]` | `[Error]` |
| `Launching`, `Recovering` | `RuntimeEnded { .. }` | `[Error]` | `[Error]` |
| `Launching`, `Recovering` | `WindowGone` | `[]` | `[]` |
| `Active` | `WindowGone` | `[Idle]` | `[]` |
| `Active` | `RuntimeEnded { Some(true) }` | `[Unloading, Unloaded]` | `[Crashed]` |
| `Active` | `RuntimeEnded { Some(false) }` | `[Crashed]` | `[Crashed]` |
| `Active` | `RuntimeEnded { None }` | `Problem(UNCLASSIFIED_END)`, `[]` | `[Crashed]` |
| `Idle` | `WindowGone` | `[]` | `[]` |
| `Idle` | `RuntimeEnded { Some(true) }` | `[Unloading, Unloaded]` | `[Crashed]` |

The table above is the implemented behaviour; the test obligation is that each
cell is asserted, not merely reachable. `LoadFinished`/`LoadFailed` are
WebKit-only **observations** by contract, but `decide_observed` does not filter
them by engine — unlike `decide_request`, which rejects any non-`NoRuntime`
WebKit presence. A Chromium adapter emitting one would therefore be recorded.
That is an adapter obligation today, not an enforced invariant; it is recorded
as Q4 rather than presented as a guarantee.

Adapter-side cases — a window disappearing after debounce, a load failure
surfaced by the engine, a runtime termination observed by the monitor — are
owned by **M3** (Chromium) and **M4** (WebKit), and the graphical regressions in
audit §9.2–§9.3.

### 5.3 Commit boundary (M2)

| # | Test | Exact assertion | Phase |
|---|---|---|---|
| C1 | empty plan, existing app | `Ok(receipt)`; `receipt.app_id == app`; `receipt.steps().is_empty()`; history length unchanged; `updated_at` sentinel unchanged | M2 |
| C2 | empty plan, missing app | `Err(NotFound)`; no receipt; no rows; `accept` not reached | M2 |
| C3 | empty plan preserves `updated_at` | sentinel value survives byte-for-byte (second-granular clock cannot produce it) | M2 |
| C4 | empty plan creates no history | `history(app).len()` equal before/after; no `Launching`, no `Active` | M2 |
| C5 | receipt/decision mismatch | same app, different states → `Err(CommittedDecisionMismatch)`; Δgen 0; history and `updated_at` unchanged; **also run under `--release`** | M2 |
| C6 | receipt/decision `details` mismatch | same states, different `details` → `Err` | M2 |
| C7 | `Spawn` with empty receipt | `Err`, Δgen 0, no runtime action | M2 |
| C8 | successful `Spawn` | Δgen exactly 1; `Action::Spawn { token }`; token current | M2 |
| C9 | successful `Track` | Δgen exactly 1; `Action::Track { token }`; token current | M2 |
| C10 | `Nothing` and non-tracking `Refused` | Δgen 0 | M2 |
| C11 | failed commit | invalid second step → `Err(InvalidTransition)`; Δgen 0; history unchanged | M2 |
| C12 | competing writer, stale plan | audit §8.13.6 corrected test: `Err(InvalidTransition)`, history length unchanged, `updated_at` sentinel intact | M2 |
| C13 | held write lock | audit §8.13.6 held-lock test: busy error, no partial history, no timestamp mutation, same plan succeeds after release | M2 |
| C14 | single writer | `AppRegistry::transition` routes through `commit_plan` (one call per transition) | M2 |
| C15 | receipt is single-use | `accept` takes the receipt by value and `Committed` is not `Clone` (compile-time; verified by inspection) | M2 |
| C16 | receipt construction is inaccessible | **no runtime test is honest here.** Privacy is a compiler property. Verify by inspection that the constructor is not `pub`/`pub(crate)`; an automated compile-fail test needs `trybuild` or equivalent, which is a new dev-dependency and is explicitly **not** authorized (audit §10 has no M2 slot for it) | M2 (manual), tooling decision deferred |

C16 is specified because the closeout asked for it: claiming a passing test for
privacy without a compile-fail harness would be false. The manual check is the
honest maximum under the no-dependency rule.

---

## 6. M2 readiness

### 6.1 Checklist

M2 can implement `AppRegistry::commit_plan` without deciding new lifecycle
policy. Every row below is answered by the amended audit.

| Requirement | Contract answer | Ready |
|---|---|---|
| Atomic persistence | one `BEGIN IMMEDIATE` transaction; validation, every event, one `touch`, commit; any invalid step rolls back (§8.13.6) | Yes |
| Exact plan/receipt binding | `app_id` + ordered `(AppState, Option<String>)`, structural equality (§8.13.11.2) | Yes |
| Empty-plan semantics | seven normative rules; no event, no touch, no write transaction, `NotFound` on a missing row (§8.13.11.5) | Yes |
| Release-safe mismatch rejection | `Result<Plan>` + `if` check; no `debug_assert!`; one `--release` run of C5 (§8.13.11.3) | Yes |
| Token allocation after commit only | allocation is the third step, after receipt checks; failed commit never reaches `accept` (§8.13.11.4) | Yes |
| Rollback guarantees | no partial history, no timestamp mutation (§8.13.6, C13) | Yes |
| Competing-writer behavior | OS file lock; second writer validates against committed state or gets busy (§8.13.6) | Yes |
| No runtime spawning | M2 adds a writer; it does not call `accept` from any adapter | Yes |
| No UI changes | unchanged | Yes |
| No WebKit/Chromium adapter integration | unchanged; M3/M4 | Yes |

### 6.2 What M2 must not decide

The two presence rows, the `Idle` question, the token ordering, and the
empty-plan rule are now closed. If M2 finds itself choosing between two readings
of any of them, this amendment has failed; the correct action is to reopen the
contract, not implement a preference.

### 6.3 Implementation obligations inside M2's scope

These are not blockers to *starting* M2; they are part of its work, and none
requires a new policy decision:

1. **Move `Committed` to the writer's module** and make its constructor private
   to that module; remove `Clone`; remove
   `#[cfg_attr(not(test), allow(dead_code))]` (`coordinator.rs:192`) once the
   production caller exists.
2. **Add `NexusError::CommittedDecisionMismatch`** (or an equivalently
   distinguishable variant). The current enum has no variant for this, and
   `Data`/`Config` would conflate it with real data or configuration failures.
3. **Add `require_rowcount` to `AppRepository`, or make `touch` return the
   affected-row count.** Without it, a plan can be committed for a row deleted by
   a competing writer, because `UPDATE ... WHERE id = ?1` succeeds with 0 rows.
4. **Relocate M1's `accept` tests** that construct `Committed::new` from
   `coordinator.rs` into the writer's module, or add a `#[cfg(test)]` constructor
   there. This is test-code change owned by M2, not by this task. Expect the
   `accept` signature change to touch every one of those tests.

### 6.4 Residual risk

The contract is M2-ready; the *implementation* will not be until obligations 1–4
land, because until then the crate still contains the release-mode construction
hole it is supposed to close. That is a statement about M2's exit criteria, not
about the contract's completeness.

---

## 7. Open questions

**Q1 — ownership-unproven candidate (M3, not M2).** `Presence` has no variant for
"a process exists but I cannot prove it is this application's". The model forces
`NoRuntime` or `LiveWindowless`, and both can be wrong. The amendment distinguishes
four cases that must not be conflated:

| Case | Representation | Policy |
|---|---|---|
| Positively attributed live windowless runtime | `Presence::LiveWindowless` | track, no transition, no spawn, no kill |
| Candidate process, ownership unproven | **no representation** | must be reported `NoRuntime` **and** the adapter must refuse to launch; that double obligation is the current mitigation |
| Foreign runtime (a different profile, or no `/proc` match) | never surfaced for this app — probe answers `NoRuntime` | NEXUS must not adopt, track, kill or focus it |
| No runtime | `Presence::NoRuntime` | normal spawn rows |

Attribution is already implemented in Phase 2B.3: exact `--user-data-dir` marker
on `/proc/<pid>/cmdline`, non-`--type=` process, executable check, start-time
check (`chromium/process.rs:277-306`). A fifth variant, or an explicit adapter
contract section, is required before M3 routes probes. This amendment does not
invent either; it records the gap as an adapter-design requirement.

**Q2 — token retirement on terminal plans (M3).** `accept` never removes
`current[app_id]` when a plan ends `Unloaded`/`Error`/`Crashed`
(`coordinator.rs:545-560`). A late observation carrying the old token still
passes `is_current`, and §8.6's "the old one can never write again" is only
enforced on replacement. Harmless today (no observation row exists for those
states) but it must be settled before M3's stale-event path. Two candidate
readings: retire on terminal commit, or leave retirement to `observe`. This
amendment deliberately does not choose; it is not an M2 concern.

**Q3 — `Committed` for `Nothing`.** `accept` needs a receipt even when nothing
happens. With the empty-plan rule this is a harmless read-only receipt, but
"proof of a successful no-op commit" remains a slightly odd concept. M2 may keep
`accept(receipt, nothing_decision) -> Nothing`; no alternative is proposed.

**Q4 — WebKit-only observations are not engine-filtered (M3/M4).**
`decide_observed` records `LoadFinished`/`LoadFailed` for either engine
(`coordinator.rs:452-478`), while `decide_request` rejects any non-`NoRuntime`
presence for WebKit (`coordinator.rs:368-373`). The asymmetry is safe (a
spurious `LoadFinished{url_ok:true}` can only set a truthful `Active` for a
runtime that really loaded) but it means "WebKit only" is a contract statement,
not a type-level one. M3/M4 own the adapter side; enforcing it in the table
would need a rule and a test, and is not required for M2.

**Q5 — `Spawn` with a problem.** The decision model treats this as an invariant
violation and downgrades to `Intent::None` with a `debug_assert!`
(`coordinator.rs:253-260`). In release it fails safe (no spawn, no token), so no
contract change is required. It is listed so a future reader does not mistake it
for a receipt-strength gap: the receipt cannot cause it, and the downgrade cannot
start anything.

---

## 8. Verdict

`PASS`.

The contract is internally consistent and M2-ready:

* both disputed presence rows now match the frozen state machine and the
  behaviour M1 already implements;
* the `Idle` alternative is explicitly rejected with its authorization
  requirement stated, not silently dropped;
* the receipt has a defined owner, a defined binding, a release-safe failure
  path, and a single-use rule;
* empty plans are normatively zero-write, which is what makes tracked refusals
  and adoptions legitimate;
* the test specification names exact expected values and an owning phase for
  every assertion, including the two that cannot be automated under the current
  no-dependency rule;
* no remaining item requires M2 to choose lifecycle policy.

The amendment changes only `PHASE2B_4_ARCHITECTURE_AUDIT.md` and adds this
report. M2 may begin once its scope includes §6.3's four obligations.

---

## 9. Scope compliance

* No source file modified: `coordinator.rs`, `lifecycle.rs`, `app_registry.rs`,
  `repositories.rs`, `error.rs` and `mod.rs` are byte-identical to the baseline.
* No test added, removed or changed; no test claimed beyond the M1.1 run, which
  is attributed to M1.1 and not re-executed here.
* No schema, migration, `Cargo.toml` or `Cargo.lock` change; no tool or package
  installed.
* No UI, WebKit, Chromium, runtime or persistence implementation.
* No commit, amend, rebase, reset, stash or push.
* M2 was not started.
* Documentation touched: `PHASE2B_4_ARCHITECTURE_AUDIT.md` (the operative
  contract, by design) and this report. No other report was edited; superseded
  wording was retained and marked in every case.

**Final Git state:** branch `feat/phase-1-foundation`, HEAD
`263a7e8cd44f26f1ae7a1367f7ea69d518321545`, staged empty, unstaged
`nexus/src/core/mod.rs`, `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md`;
untracked `nexus/src/core/coordinator.rs`,
`M0_B_EXECUTION_REPORT.md`, `M1_IMPLEMENTATION_REPORT.md`,
`M1_1_CONTRACT_CLOSEOUT.md`, and this file.
