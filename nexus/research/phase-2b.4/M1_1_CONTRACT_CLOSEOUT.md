# NEXUS Phase 2B.4 / M1.1 — Coordinator Contract Closeout

**Status:** review only. No source, test, schema, dependency or documentation file
was modified except this report. Nothing was committed, amended, stashed or
pushed. M2 was not started.

**Verdict:** `CONDITIONAL`. The decision model is sound and the two presence
policies are correct, but they are *unrecorded* contract amendments, and the
`Committed` seam is not structurally closed. Two prerequisites must be folded
into M2's scope before it writes code (§7).

---

## 1. Baseline

Recorded before any inspection or command, from `/home/derka/Documents/Proj/light`:

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (M0-B C5) |
| Staged | none |
| Unstaged | `nexus/src/core/mod.rs` (+1 line) |
| Untracked | `nexus/src/core/coordinator.rs`, `nexus/research/phase-2b.4/M1_IMPLEMENTATION_REPORT.md`, `nexus/research/phase-2b.4/M0_B_EXECUTION_REPORT.md` |
| M1 source present | 1712 lines, 21 `#[test]` functions |
| M1 report present | `M1_IMPLEMENTATION_REPORT.md`, 409 lines |

This matches the M1 report §1 and §11 exactly, so the tree is unchanged since M1.
`coordinator.rs` is **untracked**, so `git diff` cannot review it; every finding
below is from reading the working-tree file, not from a diff.

Observed during this review (not from the M1 report):

```
$ CARGO_HOME=/home/derka/freebuff4/.cargo CARGO_NET_OFFLINE=true \
  cargo test --locked --lib core::coordinator
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 64 filtered out
```

Offline mode fails under the default `CARGO_HOME` (`no matching package named
chrono`), so the `freebuff4` registry is required on this host. The full suite
(53 integration tests, both graphical suites) was **not** run in this task.

---

## 2. Source locations inspected

| File | What was read |
|---|---|
| `nexus/src/core/coordinator.rs` | whole file: types 33–180, `Committed` 184–212, coordinator 216–325, `decide` 344–352, request rows 354–492, observation rows 494–592, reconcile 594–641, tests 737–1712 |
| `nexus/src/core/lifecycle.rs` | `AppState` 16–39, `allowed_next` 92–107, `check_transition` 118–127 |
| `nexus/src/core/app_registry.rs` | `transition` 195–230, `state` 186–190, `insert_new` 67–78 |
| `nexus/src/core/events.rs` | `LifecycleEvent` |
| `nexus/src/database/connection.rs` | `configure` 34–48 (foreign keys, 5 s busy timeout, WAL) |
| `nexus/src/chromium/mod.rs` | existing-runtime branch 352–384 |
| `nexus/src/chromium/process.rs` | profile match 294, `main_process` 306, executable check 277–294 |
| `nexus/src/error.rs` | `NexusError` variants |
| `nexus/tests/common/mod.rs` | in-memory-only registry helper 17–23 |
| `PHASE2B_4_ARCHITECTURE_AUDIT.md` | §4.1, §8.2–§8.9, §8.13.3, §8.13.4, §8.13.6, §8.13.9, §8.13.10, §10 |
| `M0_A_1_CONTRACT_REVIEW.md` | §7.1, §7.2, §8 |

No call site exists for the coordinator: `grep -rn "coordinator\|LifecycleCoordinator\|Committed"`
outside `coordinator.rs` returns only the `pub mod coordinator;` declaration at
`core/mod.rs:2`.

---

## 3. Question A — `Launching` / `Recovering` + `LiveWindowless`

### 3.1 What the state machine allows

`lifecycle.rs:92-107`:

```
Launching  → Active, Error
Recovering → Active, Error
```

`Idle` is not in either list, and `check_transition` rejects anything absent
(`lifecycle.rs:118-127`), returning `NexusError::InvalidTransition` without a
write (`app_registry.rs:202-214` validates before opening the transaction).

**`Idle` is not a legal destination from either state.** Self-transitions are
also rejected, so `Recovering → Recovering` is illegal too.

### 3.2 What M1 does

`coordinator.rs:411-433`, specifically the `LiveWindowless` arm at `426-432`:

* `refused_tracking(Vec::new(), problem(WINDOWLESS_RUNTIME, …))` →
  `Decision { transitions: [], intent: Intent::Track, problem: Some(..) }`
  (`coordinator.rs:718-724`).
* No transition is recorded, for either `Launching` or `Recovering`.
* `Track` **is** emitted, so `accept` allocates one generation and returns
  `Plan::Refused { transitions: [], track: Some(token), problem }`
  (`coordinator.rs:262-270`, `298-303`).
* `Refused` has no action field (`coordinator.rs:156-180`), so the plan cannot
  express a start.

The contrast inside the same function is instructive and confirms the cause is
the edge list, not a policy choice: `Crashed + LiveWindowless` **does** record
`Recovering` (`coordinator.rs:401-407`) because `Crashed → Recovering` is a legal
edge.

### 3.3 Can a later request spawn a duplicate?

From `Launching`/`Recovering`, every probe outcome was traced in
`decide_request` (`coordinator.rs:411-433`):

| Probe | Decision | Spawn? |
|---|---|---|
| `LiveWindowless` | none, `Track`, problem | no |
| `LiveWindow` | `Active`, `Track` | no |
| `NoRuntime`, `Gone { Some(_) }` | `Error`, refusal `STALE_LAUNCH` | no |
| `Gone { None }` | none, refusal `UNAVAILABLE_EVIDENCE` | no |

No branch returns `Intent::Spawn`. The subsequent user-facing state is `Error`
(whose only exit is a user-initiated `Error → Launching`), and `Error` is itself
re-evaluated by a probe before spawning: `Error + LiveWindowless` is refused at
`coordinator.rs:382-388`. So **the model cannot produce a duplicate launch** for
as long as the adapter's probe is truthful.

The residual exposure is the adapter trust boundary, not the model: if the
adapter reports `NoRuntime` while the runtime is alive but unattributable, the
model records `Error` and a retry may spawn. No `Presence` variant can express
"a process exists but I cannot prove it is this application's" — see §8 Q1.

### 3.4 Is enough information preserved for reconciliation?

Yes, and verifyably so. `decide_reconcile` (`coordinator.rs:594-641`) evaluates
the request rows and only truncates when the base intent is `Spawn`
(`coordinator.rs:625-641`). For `Launching + LiveWindowless` the base intent is
`Track`, so nothing is truncated and the result is
`Decision { transitions: [], intent: Track, problem: None }` → `Act { action:
Track }`. A restarted NEXUS therefore re-adopts the runtime without spawning.

What is *not* preserved is a truthful persisted label: the row stays `Launching`
(or `Recovering`) while the runtime is alive and windowless, until a window is
attributed (`→ Active`) or the runtime ends (`→ Error`). That is a known
understatement, not a false assertion.

### 3.5 Decision required — resolved

**M1's behavior is correct. The audit row is the inconsistent artifact.**

The audit is internally contradictory on this exact cell:

* §4.1 (`PHASE2B_4_ARCHITECTURE_AUDIT.md:249-268`) states the machine, marks it
  **V** (verified), and lists no `Launching → Idle` or `Recovering → Idle` edge.
* §8.4 (`:892-946`) then asks for `LiveWindowless → Idle` from those same states.
* §8.12 (`:1068-1080`) forbids the coordinator from changing lifecycle semantics
  ("no new states, no removed edges").

All three cannot hold. M1 chose the only option that satisfies the frozen
machine and §8.12.

**Exact contract amendment required (docs only, no code):**

> In §8.4, replace the row
> `| Launching, Recovering (stale) | LiveWindowless | Idle | RefuseWindowless |`
> with
> `| Launching, Recovering (stale) | LiveWindowless | none — Idle is not an edge from Launching/Recovering (§4.1) | RefuseWindowless: Intent::Track, token allocated on acceptance |`
> and add the note: the row remains `Launching`/`Recovering` until further
> evidence; reconcile re-evaluates it and adopts the runtime.

The alternative — adding `Launching → Idle` and `Recovering → Idle` — is a
lifecycle-semantics change that needs its own authorization, and it would weaken
D2: a launch whose window never appears would stop being detectable as a stale
launch and could sit in `Idle` indefinitely.

---

## 4. Question B — `Installed` / `Unloaded` / `Error` + `LiveWindowless`

### 4.1 How presence is attributed

In M1 **nothing produces `LiveWindowless` yet** — there is no producer at all.
The attribution the future adapter must perform already exists in Phase 2B.3:
`process::find_by_profile` matches the exact `--user-data-dir` marker on raw
`/proc/<pid>/cmdline` (`chromium/process.rs:294`), requires a non-`--type=`
process whose `/proc/<pid>/exe` is the browser binary (`:277-294`), and
`main_process` adds the start-time check (`:306`). A windowless answer is that
verified main process with `x11::app_windows_of(...)` returning an empty list —
exactly the branch at `chromium/mod.rs:352-372`.

`Presence::LiveWindowless` is documented "Chromium only"
(`coordinator.rs:48-49`), and `decide_request` makes it unreachable for WebKit
(`coordinator.rs:368-373`).

### 4.2 What M1 does

`coordinator.rs:382-388`:

```rust
Presence::LiveWindowless => refused_tracking(
    Vec::new(),
    problem(WINDOWLESS_RUNTIME, "a live windowless runtime already exists …"),
),
```

No transition, `Intent::Track`, one problem. After acceptance:
`Plan::Refused { transitions: [], track: Some(token), problem }`.

This replaces the audit's broad `Installed/Unloaded/Error + any → Launching,
Spawn` row (`:892-902`). That row was already known not to be literal: the same
table's last row carves out `LiveWindow` from it (`:944`), and §8.9 mandates
no-duplication for the windowless case (`:1034-1044`).

Production code already behaves this way, only with a worse label:
`chromium/mod.rs:359-370` refuses to start a second instance and does not stop
the running process; the difference is that the current path reports
`LaunchFailed`, which the UI records as `Error` (`Error` asserts a failure that
did not happen). M1's version keeps the truthful `Unloaded`/`Installed` row and
tracks the runtime.

### 4.3 Can foreign or ambiguous processes enter this path?

**Not through the model — only through a careless adapter.** The model treats
`LiveWindowless` as proof that a *verified* runtime exists; it cannot verify
anything. The concrete risk is an M3 adapter that answers `LiveWindowless` for
"some browser process with a matching profile path" without the executable and
start-time checks — e.g. Brave's surviving `bash` wrapper, which keeps the
`--user-data-dir` argument (`MEMORY.md`, "Gotchas"). That would bind a foreign
process, and a later `WindowAttributed` could then adopt a window NEXUS does not
own.

Mitigation is contractual, not type-level: `Presence::LiveWindowless` must only
be produced by the Phase 2B.3 verification, and unverified candidates must be
reported as `NoRuntime` (with no automatic spawn) rather than guessed at. There
is no `Presence` variant for "candidate seen, ownership unproven" — see §8 Q1.

### 4.4 Does it prevent duplication and false `Active`?

* **Duplication:** yes, structurally. The intent is `Track`, and `Plan::Refused`
  has no action field (`coordinator.rs:156-180`). There is no value shape in
  which a `Refused` starts something.
* **False `Active`:** yes — `transitions` is empty, asserted directly by
  `request_rows_match_the_contract` (`coordinator.rs:914-922`). It also avoids
  the generic row's false `Launching`, which would claim a launch that is not
  happening.

### 4.5 Cross-engine consistency

Consistent in outcome, deliberately asymmetric in mechanism:

| Engine | `LiveWindowless` on `Installed`/`Unloaded`/`Error` | Token |
|---|---|---|
| Chromium | none, `Track`, `WINDOWLESS_RUNTIME` (`:382`) | one, on acceptance |
| WebKit | none, `Intent::None`, `UNSUPPORTED_EVIDENCE` (`:368-373`) | none |

This is correct: a WebKit runtime is created and destroyed inside the NEXUS
process, so `LiveWindowless` is not merely rare, it is impossible; answering it
is an adapter contract violation. Refusing to track anything for WebKit is the
safe reading, and it is documented as deviation 7 in the M1 report.

### 4.6 Decision required — resolved

**Accept as a deliberate safety refinement.** It prevents a duplicate runtime,
avoids a false `Launching`/`Active`, and matches the behaviour already encoded in
`chromium/mod.rs:352-372` and §8.9.

**Exact contract amendment required (docs only):**

> In §8.4, replace the row
> `| Installed, Unloaded, Error | any | Launching | Spawn |`
> with two rows:
> `| Installed, Unloaded, Error | NoRuntime, Gone{..} | Launching | Spawn |`
> and
> `| Installed, Unloaded, Error | LiveWindowless | none | RefuseWindowless (track only; never duplicate or terminate) |`,
> keeping the existing `LiveWindow` "foreign runtime" row.

---

## 5. The `Committed` boundary

### 5.1 Implementation

| Element | Location | Shape |
|---|---|---|
| `Committed` | `coordinator.rs:184-187` | `{ app_id: Uuid, transitions: Vec<AppState> }`, both fields private |
| Constructor | `coordinator.rs:189-198` | `pub(crate) fn new`, dead-code-allowed outside tests |
| `accept` | `coordinator.rs:240-302` | `pub fn accept(&mut self, committed: Committed, decision: Decision) -> Plan` |
| Generation owner | `coordinator.rs:216-219`, `230-238` | `generations: u64`, `current: HashMap<Uuid, RuntimeToken>` |
| `Decision`/`Intent` | `coordinator.rs:113-133` | token-free by type |
| `Action` | `coordinator.rs:143-154` | the only token carrier |

`decide` is a free function (`:344-352`) with no receiver, so it structurally
cannot allocate.

### 5.2 Point-by-point

| # | Requirement | Result |
|---|---|---|
| 1 | Only the persistence boundary can construct a valid `Committed` | **No.** `pub(crate)` makes `Committed::new` callable from every module in the crate (`src/chromium`, `src/ui`, `src/webkit`, future M3–M6 code). This is a real loophole, not a theoretical one. |
| 2 | A rejected persistence operation cannot produce one | **By convention only.** `commit_plan` returning `Err` produces no value, but nothing stops another module calling `Committed::new` after an error. |
| 3 | `accept` cannot allocate for an uncommitted decision | **Mostly.** No `Committed`, no allocation. But a fabricated `Committed` is enough, and the receipt/decision match is a `debug_assert_eq!` (`:242-250`) that **release builds skip**. |
| 4 | `Nothing` consumes no generation | **Yes.** `Intent::None → None` at `:262-265`; test `nothing_consumes_no_generation` (`:1367`). |
| 5 | Non-tracking `Refused` consumes no generation | **Yes.** `:262-265`; test `a_non_tracking_refusal_consumes_no_generation` (`:1385`). |
| 6 | Failed commit consumes no generation | **Yes in design, weakly tested.** The only test models failure as `let committed: Option<Committed> = None` (`:1448-1467`), i.e. it tests the absence of a value, not an error path. There is no `commit_plan` yet to fail. |
| 7 | `Spawn`/`Track` allocate exactly one after acceptance | **Yes.** `:266-270`; tests `a_spawn_allocates_exactly_one_generation` (`:1312`), `a_track_plan_allocates_exactly_one_generation` (`:1341`), `a_tracking_refusal_allocates_one_generation_and_starts_nothing` (`:1416`). |
| 8 | Reconciliation never spawns | **Yes.** `decide_reconcile` forces `Intent::None` and truncates the launch tail (`:625-641`); proven for all 9×2×6 combinations by `reconciliation_never_spawns_and_records_no_launch` (`:848`). |
| 9 | Replacement and scoping | **Yes.** `:266-270` overwrites `current[app_id]`; tests `replacement_tokens_are_strictly_newer_and_invalidate_the_previous_one` (`:1470`), `tokens_belong_to_their_own_application` (`:1513`), `generation_values_strictly_increase_across_applications` (`:1545`). |

### 5.3 The release-mode hole, concretely

`accept` only `debug_assert_eq!`s that the receipt's transitions equal the
decision's (`:242-250`). It then uses `committed.transitions` for the plan
(`:252`) and the *decision* for the intent. In a release build this call is
accepted:

```rust
coordinator.accept(Committed::new(app, Vec::new()), spawn_decision);
// → Plan::Act { transitions: [], action: Action::Spawn { token } }
```

A runtime is started with **no `Launching` row written**. M2 can avoid it by
construction, but nothing in the type system or in release assertions prevents
it. Per the authorization, M2 "must be able to call the acceptance boundary only
with a genuine successful-commit proof and the decision associated with that
commit" — today the second half of that sentence is a debug-only guarantee.

### 5.4 Token retirement (minor, not M2-blocking)

`accept` updates `current[app_id]` for `Spawn`/`Track` but never removes it for a
terminal plan. After `Active + RuntimeEnded(clean)` the token stays current while
the row is `Unloaded` (`coordinator.rs:545-560`). A late observation carrying
that token would still pass `is_current` (`:304-307`); it happens to be harmless
because the state has no row for the event, but §8.6's "the old one can never
write again" is only enforced on *replacement*, not on *end*. This matters for
M3's `observe`, not for M2.

---

## 6. Test coverage and gaps

Executed: 21/21 coordinator tests pass (`cargo test --lib core::coordinator`).
The gaps below are about *what the tests assert*, not whether they pass.

### 6.1 Question A (`Launching`/`Recovering` + `LiveWindowless`)

| Obligation | Test | Status |
|---|---|---|
| Every transition step is a legal edge | `every_request_combination_is_valid` (`:806`) | covered, but trivially: the sequence is empty |
| Exact transitions (`[]`) | — | **missing** |
| Exact intent (`Track`) | — | **missing** |
| Exact problem (`WINDOWLESS_RUNTIME`) | — | **missing** |
| Token allocation after acceptance | — | **missing** (the generation test uses `Active`, `:1424`) |
| No duplicate spawn | — | **implicit only** (no assertion; unlike `every_observation_combination_is_valid`, which does assert non-`Spawn`, `:840-845`) |
| No false `Active` | — | **implicit only** (empty sequence, no assertion) |
| Reconcile adopts (Track, no write) | — | **missing** (`reconcile_rows_match_the_contract` covers `Active`/`Idle` only, `:1209-1284`) |

`grep -n "LiveWindowless" coordinator.rs` shows the row is never exercised
together with `Launching`/`Recovering` in any test (lines 918, 990, 1226, 1234,
1424 are `Installed`, `Active`, reconcile `Active`, and the accept test).

### 6.2 Question B (`Installed`/`Unloaded`/`Error` + `LiveWindowless`)

| Obligation | Test | Status |
|---|---|---|
| Exact transitions (`[]`), intent (`Track`), problem | `request_rows_match_the_contract` (`:914-922`) | covered for **`Installed` only** |
| `Unloaded` and `Error` behave identically | — | **missing** (same match arm, unasserted) |
| Accepted plan is `Refused` with no action | `plan_shapes_are_reachable_only_in_documented_form` (`:1629`) | shape proven generally, not for this row |
| One generation allocated | — | **missing** for this row |
| No false `Active` | `:922` | covered |
| WebKit returns `UNSUPPORTED_EVIDENCE` for `LiveWindowless` | — | **missing** (only `WebKit + Gone{Some(true)}` is asserted, `:1073-1081`) |

No test asserts `Intent::None` for WebKit + `LiveWindowless` either; the
cross-engine guard is only exercised with one other presence value.

### 6.3 Overall

The exhaustive tests prove **legality**, not **policy**: every combination is
checked for valid edges, but intent, problem and token effect are asserted only
for a hand-picked subset. That is sufficient for the audit's decision-content
claims but not for the two disputed rows, which is precisely why this review was
requested. Tests are still to be added in M2/M3, not here.

---

## 7. M2 readiness

### 7.1 What M2 needs, and whether the API supports it

| Requirement | Supported today? |
|---|---|
| `decide` stays pure and token-free | Yes — free function, no receiver, no I/O (`:344-352`) |
| Token allocation only after successful persistence | Needs the receipt (§5.2 #1–#3) |
| Atomic ordering, no partial history | Yes — `commit_plan` is a new method; `transition` (`app_registry.rs:195-230`) is the only writer to replace |
| Deterministic competing-writer test on two connections | Yes — `database::open` hands back the `Connection` before `AppRegistry::new` (`app_registry.rs:40-42`), WAL and a 5 s busy timeout are on (`connection.rs:34-48`), `common/mod.rs:17-23` is in-memory so file-backed helpers are needed |
| No runtime/UI/engine change in M2 | Yes — `coordinator.rs` and `transition` are the only touch points |

### 7.2 Prerequisites (blocking)

**P1 — Define the empty-plan commit.** Both disputed rows (and every adoption)
produce `Decision { transitions: [] }`. `accept` still requires a `Committed`.
The audit's sketch (`:1409-1450`) unconditionally runs
`touch(app_id, &now)` and `require_rowcount` inside the transaction, which would
write `updated_at` for an empty plan. That contradicts §8.13.9.1 (`:1788`, "`Act`
with empty transitions performs no write") and `Plan::Nothing`'s meaning. M2 must
specify, in code and in the report: an empty step list performs **no write**,
verifies the application row exists (so a token cannot be minted for a deleted
app), and returns `Committed::new(app_id, Vec::new())` without opening a write
transaction. Without this, M2 silently converts adoption into a database write.

**P2 — Move `Committed` behind the writer's module boundary.** `pub(crate)`
(`:193`) is not "the persistence boundary". Put `Committed` (fields and
constructor) in the module that owns `commit_plan` — `core/app_registry.rs`, or a
new `core/commit.rs` used only by it — so no other module can name
`Committed::new`. M2 is the phase that introduces the only legitimate producer,
so this is the cheapest moment to make the invariant structural. If moving the
type is rejected, the minimum is replacing `debug_assert_eq!` at `:242` with a
release `assert_eq!` (one `Vec<AppState>` comparison per plan, no allocation
beyond what already exists) and documenting that pairing a receipt with a
different decision is a caller bug. Either closes §5.3; only the first closes
§5.2 #1.

Also remove `#[cfg_attr(not(test), allow(dead_code))]` (`:192`) when M2 calls the
constructor, or the crate will carry a stale allowance.

### 7.3 Required, but not blocking M2 code

**P3 — Record the contract amendments.** The audit text must be updated (in a
documentation change authorized separately, since this task is review-only) for:
the two rows in §3.5 and §4.6; `accept`'s signature split
(`accept(Committed, Decision) -> Plan` in place of the internal
`commit_plan` call shown at `:1284-1330`); and the `Observation` token claim at
`:818-820` ("every variant carries the token"), which the implementation does not
follow — stale rejection belongs in `observe(token, event)` per rule 5
(`:1829`), so the comment is superseded, not the code.

**P4 — Add the row tests in §6** when the coordinator is first still exercised
(M2 can add the two headless rows without touching a runtime; M3/M4 need them
before routing).

### 7.4 Verdict

`CONDITIONAL`: the M1 model is architecturally correct and both disputed
behaviours are the right call, but M2 must not begin until P1 and P2 are inside
its scope. P3 is a documentation obligation to schedule; P4 is test debt with a
named owner phase.

---

## 8. Unresolved questions

**Q1 — No `Presence` variant for ambiguous ownership.** The model forces the
adapter to answer `NoRuntime` or `LiveWindowless`; a candidate process whose
ownership cannot be proven fits neither. Choosing `NoRuntime` risks a duplicate
launch (if the adapter also drops the "do not spawn" guard), choosing
`LiveWindowless` risks tracking a foreign process. Needed before M3, not before
M2: either a documented rule ("unverified ⇒ `NoRuntime` **and** the adapter must
refuse to launch") or a fifth variant. This report does not propose a type change
now.

**Q2 — Token retirement on terminal plans.** §5.4. Whether `accept` should drop
`current[app_id]` when the committed plan ends `Unloaded`/`Error`/`Crashed`, or
whether `observe` alone is responsible, is a contract question that must be
settled before M3's stale-event path.

**Q3 — `Committed` and `Plan::Nothing`.** `accept` requires a receipt even when
the decision is `Nothing` and nothing will happen. M2 can pass an empty receipt,
but "proof of a successful no-op commit" is a slightly odd concept; if P1's
no-write rule is adopted this is harmless, and it is recorded here only so it is
not rediscovered as a defect.

**Q4 — Details loss.** `Committed` stores `Vec<AppState>` (`:186`), so the
`Transition.details` strings (`:105-110`) never reach the plan and cannot be
verified against what was written. The transition reason is persisted by
`commit_plan` itself, so this is a proof-strength limitation, not a correctness
one.

---

## 9. Scope compliance

* No source file modified. The only file written is this report.
* No test added, removed or changed; no test output claimed beyond the one
  command quoted in §1.
* No `Cargo.toml`/`Cargo.lock` change; no tool or package installed.
* No schema, migration, UI, WebKit, Chromium or runtime change.
* No commit, amend, rebase, reset, stash or push.
* M2 was not started.
* The audit and M0-A.1 contract were not edited; the amendments they need are
  quoted above for a future authorized documentation change.

**Final Git state:** branch `feat/phase-1-foundation`, HEAD
`263a7e8cd44f26f1ae7a1367f7ea69d518321545`, staged empty, unstaged
`nexus/src/core/mod.rs`, untracked `nexus/src/core/coordinator.rs`,
`M0_B_EXECUTION_REPORT.md`, `M1_IMPLEMENTATION_REPORT.md`, and this file.
