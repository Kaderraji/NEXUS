# NEXUS Phase 2B.4 / M2.1 — Spawn-with-Problem Release-Safety Audit

**Status:** audit complete. One test added; **no production code changed**. Nothing
committed, pushed, rebased, reset or stashed. M3 was not started.

**Verdict:** `PASS` — release safety is enforced independently of `debug_assert!`.

---

## 1. Question

Does `accept(committed, decision)` guarantee that a `Spawn` decision carrying a
problem cannot produce a Spawn action or allocate a token in either debug or
release builds?

**Answer: yes.** The invalid decision is converted to `Intent::None` on the same
match arm that contains the assertion, and every later step — token allocation
and plan construction — uses that downgraded local value. Removing the assertion
in release changes only whether the planner bug is reported loudly, not what the
function returns.

---

## 2. Exact control flow

`src/core/coordinator.rs`, `accept` at line 217. Line numbers are from the
current working tree.

| Step | Lines | Behaviour |
|---|---|---|
| 1. Build the planned sequence | 218–222 | `planned: Vec<(AppState, Option<String>)>` from `decision.transitions` |
| 2. Receipt binding | 223–228 | mismatch → `Err(CommittedDecisionMismatch)`, before anything else |
| 3. Spawn needs a launch row | 232–242 | `has_launch` = last step is `Launching`/`Recovering`; `Spawn` without it → `Err` |
| 4. **The invalid combination** | 248–254 | `(Intent::Spawn, Some(_)) => { debug_assert!(false, …); Intent::None }` |
| 5. Token allocation | 256–259 | matches on the **local** `intent`: `None => None`, `Spawn/Track => allocate` |
| 6. Plan construction | 265–291 | matches on the **local** `intent` |
| 6a. Refusal | 271–275 | `(Intent::None, Some(problem), _) => Refused { track: None, problem }` |
| 6b. Only Spawn producer | 276–279 | `(Intent::Spawn, None, Some(token)) => Act { action: Spawn { token } }` |
| 6c. Dead arms | 280–282 | `(Intent::Spawn, Some(_), _)` etc. are `unreachable!` |

The exact branch (lines 249–253):

```rust
let intent = match (decision.intent, &decision.problem) {
    (Intent::Spawn, Some(_)) => {
        debug_assert!(false, "decide returned Spawn with a problem");
        Intent::None
    }
    (intent, _) => intent,
};
```

Two facts make this release-safe:

1. `debug_assert!(false, …)` expands to nothing when `debug_assertions` is off.
   The arm still evaluates its block, whose value is the following expression,
   `Intent::None`.
2. `token` (line 256) and the plan match (line 265) are computed from the local
   `intent`, not from `decision.intent`. With `intent = Intent::None`, line 258
   (`Some(self.allocate(app_id))`) is not reachable, and line 271 produces
   `Plan::Refused { transitions, track: None, problem }`.

Consequently the `unreachable!` arms at 280–282 are genuinely unreachable in
release as well: a `Spawn` intent can only survive line 248 when
`decision.problem` is `None`.

Contrast with the receipt check, which is a real `if`/`return Err` (lines
223–228): that one must survive release, and it does. The `Spawn + problem` case
does not need a checked error, because the function already has a defined safe
result for it — a non-tracking refusal.

---

## 3. Is safety dependent on `debug_assert!`?

**No.** The assertion is not the enforcement mechanism. It is a diagnostic that
turns a planner bug into a loud debug failure. The enforcement is the arm's
return value plus the fact that allocation is downstream of the downgraded
binding.

If the assertion were the only mechanism, release would fall through to
`Intent::Spawn`, line 258 would allocate, and line 276 would emit
`Action::Spawn` — the exact defect M1.2 closed for forged receipts. That is not
what the code does.

The residual behaviour difference between builds is intentional and limited:

| Build | `accept` outcome for `Spawn + problem` |
|---|---|
| debug | panics (`decide returned Spawn with a problem`), before allocation |
| release | `Ok(Plan::Refused { transitions, track: None, problem })` |

Both allocate zero generations and leave `current` untouched.

---

## 4. Test evidence added

The existing test `a_spawn_with_a_problem_is_a_programming_error`
(`app_registry.rs:787`) is gated on `debug_assertions` and asserts the panic. It
cannot prove release behaviour.

Added `a_spawn_with_a_problem_never_spawns_or_allocates_in_any_build`
(`app_registry.rs:734`). It drives the real `accept` with a valid receipt for a
`Spawn + problem` decision and uses `catch_unwind` so the same test is meaningful
in both profiles:

* debug: the assertion fires; the test asserts the caught panic is only possible
  under `debug_assertions`.
* release: `accept` returns `Ok`, and the test asserts the **exact** plan:
  `Plan::Refused { transitions: [Launching], track: None, problem }`.
* both: `allocated_generations() == 0` and `current_token(app) == None`.

This asserts the safety property, not merely that "something failed".

---

## 5. Results

| Command | Result |
|---|---|
| `cargo test --locked --lib core::app_registry::tests::a_spawn_with_a_problem` | **PASS** — 2 passed (the panic test and the new cross-build test) |
| `cargo test --release --locked --lib core::app_registry::tests::a_spawn_with_a_problem` | **PASS** — 1 passed (the debug-only test is compiled out) |
| `cargo test --locked --lib core::app_registry::tests` | **PASS** — 18 passed (debug) |
| `cargo test --release --locked --lib core::app_registry::tests` | **PASS** — 17 passed, 0 failed |
| `cargo test --locked --lib` | **PASS** — 89 passed, 0 failed |
| `cargo test --locked` | **PASS** — 150 headless tests (89 lib + 61 integration), 0 failed |
| `cargo check --locked --all-targets` | **PASS** — 0 errors, 0 warnings |

Release is the decisive run: 17/17 acceptance tests pass with the assertion
compiled out, including the new test's exact `Refused`/zero-generation
assertions.

`rustfmt` and `clippy` remain **NOT RUN** (not installed); no claim is made about
them.

---

## 6. Files changed

| File | Change |
|---|---|
| `nexus/src/core/app_registry.rs` | test module only: added the cross-build test (+52/−1) |
| `nexus/research/phase-2b.4/M2_1_RELEASE_SAFETY_REPORT.md` | this report |
| `nexus/research/phase-2b.4/M2_IMPLEMENTATION_REPORT.md` | one cross-reference line in §11.1 |

No lifecycle policy, transaction, schema, adapter, UI, error type or production
function was modified.

---

## 7. Final Git state

```
$ git status --porcelain
 M nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md
 M nexus/src/core/app_registry.rs
 M nexus/src/core/mod.rs
 M nexus/src/database/repositories.rs
 M nexus/src/error.rs
 M nexus/tests/registry_tests.rs
?? nexus/research/phase-2b.4/M0_B_EXECUTION_REPORT.md
?? nexus/research/phase-2b.4/M1_1_CONTRACT_CLOSEOUT.md
?? nexus/research/phase-2b.4/M1_2_CONTRACT_AMENDMENT.md
?? nexus/research/phase-2b.4/M1_IMPLEMENTATION_REPORT.md
?? nexus/research/phase-2b.4/M2_IMPLEMENTATION_REPORT.md
?? nexus/research/phase-2b.4/M2_1_RELEASE_SAFETY_REPORT.md
?? nexus/src/core/coordinator.rs
```

Staged: empty. HEAD unchanged at
`263a7e8cd44f26f1ae7a1367f7ea69d518321545`. No commit, push, rebase, reset or
stash.

---

## 8. Verdict

`PASS`. The invalid `Spawn + problem` decision cannot produce a Spawn action or
allocate a token in either build; the guarantee is structural and the assertion
is diagnostic only. No production correction was required.
