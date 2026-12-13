# NEXUS Phase 2B.4 / M3.1 — Runtime Ownership and Token Contract Amendment

**Status:** documentation and test-specification only. No source, test, schema,
migration, manifest, dependency or UI file was changed. Nothing committed,
amended, rebased, reset, stashed or pushed. M3.2 was not started.

**Scope of this document:** it amends `M3_ARCHITECTURE_AUDIT.md` (642 lines) and,
through it, the M3 portion of `PHASE2B_4_ARCHITECTURE_AUDIT.md` (§8.4, §8.8,
§8.13.7, §8.13.11). `PHASE2B_4_ARCHITECTURE_AUDIT.md` is not edited by M3.1; the
operative wording here is the proposed M3.2 contract and must be merged into
§8.4/§8.13 before M3.2 code is written.

**Verdict:** `PASS`. The ownership taxonomy, stale-lock gate, native-Wayland
refusal, `Uncertain` semantics, terminal-`Error` retirement sequence, the two
regression contracts and the revised migration plan are internally consistent and
ready for M3.2. One contract row must change to make Q3 implementable (§5.5); it
is stated as an amendment, not slipped in.

---

## 1. Baseline

### 1.1 Recorded before this edit

From `nexus/`:

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged | none |
| Unstaged | `research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md` (M1.2), `src/core/app_registry.rs`, `src/core/mod.rs`, `src/database/repositories.rs`, `src/error.rs`, `tests/registry_tests.rs` (M2) |
| Untracked | `src/core/coordinator.rs`, `M0_B_EXECUTION_REPORT.md`, `M1_IMPLEMENTATION_REPORT.md`, `M1_1_CONTRACT_CLOSEOUT.md`, `M1_2_CONTRACT_AMENDMENT.md`, `M2_IMPLEMENTATION_REPORT.md`, `M2_1_RELEASE_SAFETY_REPORT.md`, `M3_ARCHITECTURE_AUDIT.md` |

Identical to the baseline M3 recorded; the tree did not move during review.

### 1.2 Documents read in full

| Document | Lines | Use |
|---|---|---|
| `M3_ARCHITECTURE_AUDIT.md` | 642 | the audit being amended |
| `PHASE2B_4_ARCHITECTURE_AUDIT.md` | 2355 | §8.4 (892–965), §8.6 (1009–1028), §8.8 (1039–1061), §8.13.6–§8.13.11 (1487–2103), §9 (2105–2202), §10 (2203–2222) |
| `M1_2_CONTRACT_AMENDMENT.md` | 565 | receipt closure, empty-plan rule |
| `M2_IMPLEMENTATION_REPORT.md` | 408 | `commit_plan` shape, one writer |
| `M2_1_RELEASE_SAFETY_REPORT.md` | 181 | `Spawn + problem` downgrade |

### 1.3 Source re-inspected for this amendment

| File | Ranges | Fact used |
|---|---|---|
| `src/chromium/process.rs` | 120–179, 260–330 | `read` returns `None` when cmdline/stat unreadable; `enumerate` skips silently; `is_alive` compares start ticks; `SingletonLock` is `<hostname>-<pid>`; `main_process` returns only the lowest PID |
| `src/chromium/x11.rs` | 60–109 | `is_available()` is only `DISPLAY` set; `list_windows` returns `NoDisplay`/`Tool`/`Failed` |
| `src/chromium/mod.rs` | 196–243, 314–403, 880–1015, 1136–1175 | `entry_transitions(Active) = [Crashed, Recovering]`; launch refusal for an existing windowless process returns `LaunchFailed`; scan overwrites `runtime.windows` before phase logic; `classify_exit` uses child status then lock |
| `src/core/coordinator.rs` | 44–130, 217–293 | `Presence`, `Intent`, `accept`, `current` |
| `src/core/lifecycle.rs` | 72–110 | legal edges (`Error → Launching` only) |

Two verified facts worth stating plainly because earlier text was imprecise:

1. `main_process` (`process.rs:306-312`) documents that extra candidates are
   "reported by the caller", but its signature returns `Option<Process>`; the
   caller cannot see them. M3.3 must expose the count.
2. `launch_externally` refuses an existing windowless process by returning
   `LaunchFailed` (`mod.rs:360-392`), and `apply_launch_failure` removes the
   runtime and calls `fail(..., crashed=false)` (`mod.rs:919-931`). The process
   stays alive, is no longer tracked, and the row says `Error` — exactly the Q3
   case, and the only source-level evidence for it.

---

## 2. Policy decisions

D1–D6 are normative for M3.2 and later.

### D1 — Native Wayland: refuse, never run unmanaged

NEXUS **must refuse to launch a Chromium runtime when it cannot reliably
attribute the resulting window to the application.** There is no
unmanaged-launch fallback. Process creation is not runtime attribution.
`Active` is unreachable without positive attribution.

The capability test is not `DISPLAY` alone (`x11.rs:94-96` returns true for a
`DISPLAY` that does not answer). Before a `Spawn` is accepted, the probe must
succeed at an actual enumeration (`list_windows` returning `Ok`, even with zero
windows). `NoDisplay`, `Tool` and `Failed` all produce
`Uncertain { AttributionUnavailable }` and a refusal.

### D2 — Stale lock only on verified dead ownership

A live owner PID without a verified profile marker is **not** stale evidence. It
is `Uncertain`. Only a **verified dead owner** authorises stale-lock recovery and
a new launch (§4).

### D3 — Terminal `Error` retires the token, not the identity

A committed `[Error]` plan retires the callback token even when the process is
still alive. Retirement does not erase process identity, does not imply
termination, and does not authorise a duplicate launch. The full sequence is §5.

### D4 — `Uncertain` is a refusal, never a fact about absence

`Uncertain` means: no transition, no `Spawn`, no adoption, no token allocation or
retirement, one problem, identity retained, future probe allowed. Exact
per-state behaviour is §6.

### D5 — Engine filtering

Unchanged from `M3_ARCHITECTURE_AUDIT.md` §6: adapters never emit a
wrong-engine observation; `observe` rejects it with a checked error before any
read; `decide_observed` stays total and returns no transition as defense in
depth.

### D6 — Migration

Four implementation phases: M3.2 coordinator (headless), M3.3 Chromium
(attribution, stale lock, adoption, routing), M3.4 WebKit. §9.

---

## 3. Before / after wording

### 3.1 Stale lock

**Before** (`M3_ARCHITECTURE_AUDIT.md` §3.3.6):

> `SingletonLock` whose owner PID is dead, or whose PID belongs to a process
> without the profile marker, is **stale** and does not block a launch.

**After (normative):**

> `SingletonLock` is stale only when the owner recorded by the lock is
> **verified dead**: the lock's PID does not exist, or the process now holding
> that PID has a different start time than the owner identity NEXUS recorded at
> its first observation of the lock. A live owner PID without a verified profile
> marker is `Uncertain`, never stale. A live owner whose marker matches but whose
> executable is unreadable or is not the expected browser is
> `Uncertain { CandidateUnproven }`. A stale lock never by itself authorises a
> launch: the full probe must also establish `NoRuntime` under D4.

Rationale: a live owner without a marker may be a browser in early startup, a
wrapper, or a permission-denied read. Treating any of these as stale recreates
the duplicate-launch race the lock was introduced to close.

### 3.2 Native Wayland

**Before** (`M3_ARCHITECTURE_AUDIT.md` §10 Q1): two options, A (refuse) and B
(allow unmanaged), with "Decision required before M3.2".

**After (normative):** option A only, strengthened:

> A Chromium launch requires a successful attribution-capability probe
> (`x11::list_windows()` returns `Ok`). If attribution is unavailable, the plan
> is `Refused` with problem `ATTRIBUTION_UNAVAILABLE`, no transition, no token
> and no process. The message names the missing capability and says that native
> Wayland needs a separate architecture decision. NEXUS never starts a Chromium
> process it could not attribute, and never treats "we cannot look" as "nothing
> is running". A later probe may resolve an existing runtime normally.

Option B is withdrawn.

### 3.3 Audit erratum introduced by D2

The same "without the profile marker ⇒ stale" sentence also appears as the
justification in `M3_ARCHITECTURE_AUDIT.md` §10 Q2 ("fall back to … only while
the owner PID is alive"). That fallback is superseded by §4 and §8; keeping the
lock owner's start-time sample is what makes the distinction possible.

---

## 4. Normative process-identity evidence taxonomy

The unit is one **candidate observation** of one process, produced by a complete
or incomplete probe. `ProcessIdentity { pid, start_ticks }` (`process.rs:46-52`)
is the only identity NEXUS trusts across time; a PID alone never is.

| # | Class | Required evidence (all of it) | `Presence` | Launch allowed |
|---|---|---|---|---|
| E1 | **Verified owner** | PID exists; start ticks equal the recorded identity; `/proc/<pid>/exe` readable and basenames match the brand; cmdline carries this application's exact `--user-data-dir`; not a `--type=` child | `LiveWindow { n }` if an attributed NORMAL window exists, else `LiveWindowless` | no (adopt/track) |
| E2 | **Verified dead owner** | the recorded identity's start ticks no longer match (or `/proc/<pid>` is absent), and no verified owner exists | `Gone { .. }` for the app; for a lock, stale | yes, if the rest of the probe establishes `NoRuntime` |
| E3 | **Reused / conflicting identity** | two different start ticks were observed for the same PID **inside one inspection**, so the snapshot is internally inconsistent | `Uncertain { ConflictingIdentity }` | no |
| E4 | **Incomplete / inaccessible** | `/proc` enumeration failed; cmdline, exe, stat or the window enumeration was unavailable; the inspection was interrupted | `Uncertain { EvidenceUnavailable }` or `{ AttributionUnavailable }` | no |
| E5 | **Live owner, marker unverified** | PID exists; start ticks recorded; the marker could not be read, or the process carries this profile's marker but fails the executable test | `Uncertain { CandidateUnproven }` / `{ SingletonOwnerUnverified }` | no |
| E6 | **Verified foreign** | the process belongs to another profile, another user, is a `--type=` child, or is a lock owner whose marker names another profile | not a candidate for this app; excluded from counts | it does not authorise or block this app's launch by itself |

### 4.1 PID reuse during inspection

A snapshot is taken per candidate: `read(pid)` returns
`ProcessIdentity { pid, start_ticks }` plus cmdline and exe
(`process.rs:132-138`). Every later read of the same PID re-reads
`/proc/<pid>/stat` and compares `start_ticks`. Two cases are distinct:

* **Within one inspection**, if two reads disagree about the same PID, the
  snapshot is internally inconsistent. The candidate is discarded and the probe
  returns `Uncertain { ConflictingIdentity }`; no decision is derived from
  either half-snapshot, and the adapter re-runs on the next tick (no retry loop,
  no sleep).
* **Between inspections**, a changed start time means the identity being tracked
  is dead (E2). The old identity is never adopted and never counted as alive;
  the process now holding the PID is classified from scratch as a new candidate
  under E1/E5/E6. This is the lock-reuse case in §4.2.

The same rule applies to the lock owner. Because a lock file carries only
`<hostname>-<pid>` (`process.rs:314-327`), the adapter samples the owner's start
ticks the first time it sees the lock and stores
`SingletonOwner { pid, start_ticks }` in memory for that application. Without
that sample the owner can never be classified E2, so no stale recovery is
possible for the rest of the session. This is deliberate and is the conservative
direction.

### 4.2 The lock through the taxonomy

| Lock state | Classification | `Presence` |
|---|---|---|
| lock path absent | no owner | not applicable |
| owner PID absent | verified dead (E2) | stale; launch allowed if otherwise `NoRuntime` |
| owner PID exists, start ticks differ from the recorded sample | verified dead owner, PID reused (E2) | the old owner is dead, so the lock is stale; the *new* process is classified independently — `E1` if it matches this app, excluded otherwise — and is never adopted on the strength of the lock alone |
| owner PID exists, no marker, no sample | live owner, unverified (E5) | `Uncertain { SingletonOwnerUnverified }` |
| owner PID exists, marker matches, exe readable | verified owner (E1) | `LiveWindow`/`LiveWindowless` |
| owner PID exists, marker matches, exe unreadable | unproven (E5) | `Uncertain { CandidateUnproven }` |
| `/proc` or the lock unreadable | incomplete (E4) | `Uncertain { EvidenceUnavailable }` |

No row lets an unreadable marker authorise a launch.

### 4.3 Multiple candidates

`find_by_profile` returns every verified process; the adapter must use the whole
slice, not `first()` (`mod.rs:352-359` currently uses `first()`). Two or more E1
candidates → `Uncertain { MultipleCandidates }`; none is adopted, none is
killed, and no launch is permitted. `main_process` may remain for legacy callers
but must not be the basis of a decision.

---

## 5. Terminal `Error` and token retirement

### 5.1 Four independent facts

| Fact | Owner | Lifetime | May be false while another is true |
|---|---|---|---|
| **Callback-token validity** | coordinator `current` | until the terminal plan is accepted | yes — token retired, process alive |
| **Runtime-map membership** | adapter | until the adapter drops its entry | yes — entry kept after the process died, to retry a failed commit |
| **Process existence** | OS | until the process is reaped | yes — token retired, process alive |
| **Database lifecycle state** | `lifecycle_events` | durable | yes — `Error` while the process runs |

No rule may derive one from another. In particular: `Error` does not mean the
process is gone; a dropped map entry does not mean the token is invalid; a
retired token does not mean the process is gone.

### 5.2 Sequence (normative)

1. The adapter obtains terminal evidence (`LaunchFailed`, `RuntimeEnded`,
   process exit, or the startup timeout).
2. `commit_plan(app, steps)` runs. Only `Ok(Committed)` proceeds.
3. `accept(receipt, decision)` validates the receipt and decision, then retires
   `current[app]` for a committed terminal plan (`Unloaded`, `Crashed`, `Error`)
   with `intent == None`.
4. Every subsequent callback carrying the retired generation is dropped by
   `is_current` before any read, write, problem or allocation.
5. The adapter removes the runtime from the monitored map **after** `accept`
   returns, and writes a `LastKnownRuntime { identity: Option<ProcessIdentity>,
   brand, profile, retired_generation }` record for the application. If no
   identity was ever observed (spawn failure before a PID existed), the record
   holds `None`; nothing is invented.
6. The record survives until the app is deleted, superseded by a new tracked
   runtime, or replaced by a later probe's verified identity.
7. The next **request** probe (`Open`/`Recover`) revalidates PID, start ticks,
   executable and marker (§4) against the record. `E1` → adopt (fresh generation
   via `Track`); `E3`/`E4`/`E5` → `Uncertain`, refuse duplicate launch; `E2` →
   normal recovery/launch policy. `decide_reconcile` deliberately returns
   `nothing()` for `Error`/`Unloaded`/`Crashed` (`coordinator.rs:594-597`), so
   startup never re-adopts a terminal row silently; the re-bind is always a user
   action.
8. Adoption after `Error`/`Unloaded` is the one amended table row (§5.5).

### 5.3 Persistence failure

A failed `commit_plan` returns `Err`, produces no receipt, and never reaches
`accept`: the token stays current and the runtime entry stays in the map, even
when the process is already dead. The next scan re-forms the same evidence and
retries the terminal plan. If the entry were removed, the retry would have no
token and no identity. No second write path, no timer, no backoff.

### 5.4 Duplicate terminal handling

* Repeated retirement is idempotent: `remove` on an absent key is a no-op, and
  no generation is consumed.
* A duplicate terminal event after retirement is dropped by `is_current`.
* A duplicate before retirement finds the state already terminal
  (`Unloaded → Unloaded`) and commits nothing; `commit_plan` returns
  `Err(InvalidTransition)` for a non-empty illegal plan and the caller reports
  it as a programming error.
* A duplicate `[Error]` when the row is already `Error` is not a legal edge and
  likewise writes nothing.

### 5.5 Amended decision row (required by step 7)

`PHASE2B_4_ARCHITECTURE_AUDIT.md` §8.4 currently ends with:

> `Unloaded`, `Installed`, `Error` | `LiveWindow` | no | `Refused` with a
> distinct "foreign runtime" problem

`LiveWindow` is by definition **positively attributed**, so "foreign" cannot be
true for that presence. Q3 step 7 requires re-adoption after `Error`. Amendment:

| Current `S` | Presence | Recorded states | Action |
|---|---|---|---|
| `Unloaded`, `Error` | `LiveWindow { n }` | `Launching`, `Active` | `Track` — re-adopt a positively attributed runtime; no process started, no kill |
| `Installed` | `LiveWindow { n }` | none | `Refused` with `RUNTIME_NOT_ADOPTED` — NEXUS has no lifecycle claim to repair, so it reports and leaves it alone |
| `Unloaded`, `Installed`, `Error` | `LiveWindowless` | none | `Refused` + `Track` (unchanged, M1.2) |

`Unloaded → Launching → Active` and `Error → Launching → Active` are legal
(`lifecycle.rs:92-107`). The `Launching` step is bookkeeping for the re-bind, not
a claim that a process was spawned; the plan's intent is `Track`, which cannot
spawn. The adapter inserts the probed identity and does **not** emit a second
`LaunchAccepted` for it.

On `Crashed`, the existing table already does exactly this shape with
`[Recovering, Active]` and `Intent::Track` (`coordinator.rs:388-395`); the
amendment only supplies the equivalent for the two states that had no adoption
path.

`Installed` stays refused because there is no prior runtime claim and no user
flow that expects adoption; the problem text is changed from "foreign runtime"
to "a positively attributed runtime exists but NEXUS did not start it" so the
message is true. This is recorded as open question O4 if adoption is wanted
there too.

---

## 6. `Uncertain` semantics for every lifecycle state

Every cell: **no transition, `Intent::None`, no token allocated or retired, one
problem, nothing written.** "Probe later" is always allowed.

| State | `Request::Open` | `Request::Recover` | `Reconcile` |
|---|---|---|---|
| `Installed` | refuse | refuse | not probed |
| `Unloaded` | refuse | refuse | not probed |
| `Error` | refuse | refuse | not probed |
| `Crashed` | refuse; no `Recovering` | refuse; no `Recovering` | not probed |
| `Launching` | refuse; row unchanged | refuse; row unchanged | refuse; row unchanged |
| `Recovering` | refuse; row unchanged | refuse; row unchanged | refuse; row unchanged |
| `Active` | refuse; stays `Active` | refuse; stays `Active` | refuse; stays `Active` |
| `Idle` | refuse; stays `Idle` | refuse; stays `Idle` | refuse; stays `Idle` |
| `Unloading` | refuse ("still unloading") | refuse | refuse; row unchanged |

WebKit: `Uncertain` is an adapter contract violation. `decide_request` rejects
any WebKit presence other than `NoRuntime`
(`coordinator.rs:356-372`), and `decide_reconcile` leaves WebKit rows untouched
(`:604-607`). It is reported as `UNSUPPORTED_EVIDENCE` (§M3 §6), never a
transition.

### 6.1 How `Uncertain` differs from its neighbours

| Presence | Claim it makes | Spawn | Adopt | Token |
|---|---|---|---|---|
| `NoRuntime` | absence was **established** by a complete probe | yes | no | none |
| `LiveWindowless` | a runtime is **positively ours**, alive, complete scan, no window | no | yes (track) | minted on accept |
| `Uncertain` | we **cannot decide** whether one exists, or whether it is ours | no | no | none |

`Uncertain` also differs from `Gone { clean: None }`: `Gone` says a runtime
existed and ended with unknown cleanliness; `Uncertain` says existence itself is
unproven.

### 6.2 Launch timeouts are not `Uncertain`

The 15 s startup / 25 s request timeouts (`mod.rs:823-868`) are evidence about a
launch NEXUS performed and holds a `Child` for. They are unaffected by an
inconclusive scan: the timeout records `Error`, retires per §5, retains the
child/identity, and never kills. A later probe follows §5.2.7.

---

## 7. Regression contracts for the two reported defects

Both are normative tests named now; they are implemented in the phase named in
§9.

### 7.1 A — X11 attribution failure must not become `Idle`

**Current behaviour (verified).** `scan` converts every `X11Error` into an empty
window vector (`mod.rs:455-458`). `apply_observation` writes
`runtime.windows = observation.windows` and then, in `Phase::Running`, increments
`empty_polls`; at `EMPTY_POLL_LIMIT` it records `Idle`
(`mod.rs:990-1006`). A failed query is therefore indistinguishable from a closed
window.

**Test A1 — coordinator (headless, M3.2).**
Fixture: `Active` row, current token, fake adapter deposits
`Uncertain { AttributionUnavailable }` on `Trigger::Reconcile`, ten times.
Assert after every call: `Nothing`, no transition, token identical (`current_token` unchanged, `allocated_generations` unchanged), one
problem `ATTRIBUTION_UNAVAILABLE` in each Decision (presentation deduplication is
O1 and is not part of the pure contract), identity record unchanged.
Assert no `Spawn`, `Active`, `Idle`, `Unloaded` or `Crashed`.

**Test A2 — adapter (headless, M3.3).**
Fixture: scan report with `x11_error = Some(..)` for a `Phase::Running` runtime
whose main process is alive.
Assert: zero `Observation`s emitted for that app; `phase` remains `Running`;
`empty_polls` unchanged; no transition; the runtime keeps its identity.

**Test A3 — empty is not error (headless, M3.3).**
Same runtime, scan report `window_evidence = Complete(vec![])` and main alive.
Assert: `empty_polls` increments; after two complete empty scans the plan is
`Idle`; identity preserved. The two fixtures must produce different results; a
shared helper that collapses them is the bug.

**Test A4 — later success resolves (headless, M3.2/M3.3).**
Sequence: `Uncertain` × 3, then `Complete(vec![])` with main alive.
Assert: the first three write nothing; the fourth produces exactly one `Idle`
plan; no duplicate `Idle`; token unchanged.

### 7.2 B — Startup adoption must not write a false crash

**Current behaviour (verified).** `entry_transitions(Active)` returns
`[Crashed, Recovering]` (`mod.rs:205-210`) and the launch path records them
before probing. D1.

**Test B1 — coordinator/reconcile ordering (headless, M3.2).**
Fixture: persisted history `[Installed, Launching, Active]`; fake probe returns
`LiveWindow { 1 }` carrying a `ProcessIdentity`; recording registry and probe
both log their call order.
Assert:
1. the probe is called before any `commit_plan` in the reconcile run;
2. the only committed plan has **zero** lifecycle steps (adoption is a track);
3. no `Crashed` and no `Recovering` event is created;
4. `state` after reconcile is still `Active`;
5. the history is byte-identical to the seed;
6. exactly one generation was allocated by the **new** coordinator
   (`allocated_generations() == 1`), it is current, and `is_current` is true; the
   pre-restart token value is not compared, because the counter is process-local
   and restarting at 0 is the contract (§8.13.10);
7. `commit_plan` was called exactly once.

**Test B2 — uncertain probe at startup (headless, M3.2).**
Same seed, probe returns `Uncertain`. Assert: zero commits, zero tokens, row
unchanged, no `Spawn`, one problem.

**Test B3 — failed probe (headless, M3.2).**
Probe returns `Err`. Assert: same as B2, plus no problem that claims a crash.

**Test B4 — no pre-probe transition (headless, M3.3).**
Assert `entry_transitions(Active)` is deleted (preferred) or returns `None`, and
assert with the recording registry that the first write of a restart run is the
adoption plan: no `[Crashed, Recovering]` is ever committed before the probe's
result is known.

**Graphical gate (M3.3).** Existing restart-adoption test plus: start a second
`AppContext` while a browser is alive, assert the history contains `Active` and
no `Crashed`, and that a later crash still records `Crashed` (monitor resumed).

---

## 8. Stale-lock fixture and real-validation gates

### 8.1 Deterministic fixtures (M3.3, headless, no browser)

Each fixture supplies a synthetic `/proc` view, a lock target string and a
`ProcessIdentity` sample. `Presence`, problem code and launch permission are
asserted exactly.

| Fixture | `/proc` view | Lock owner | Expected |
|---|---|---|---|
| dead owner, unchanged PID | PID absent | `<host>-4242` | `NoRuntime` + stale; launch allowed |
| dead owner, marker on old sample | PID absent, sample recorded | same | same |
| PID reuse by unrelated process | PID present, start ticks differ, no marker | same PID | old owner verified dead → lock stale; launch allowed if the rest of the probe is complete and `NoRuntime` |
| PID reuse by a candidate | PID present, start ticks differ, marker present, exe unreadable | same PID | `Uncertain { CandidateUnproven }`; no launch, no adoption |
| live owner, no marker | PID present, cmdline without marker, sample recorded | same PID | `Uncertain { SingletonOwnerUnverified }`; no launch |
| `/proc` inaccessible | enumeration `Err` | any | `Uncertain { EvidenceUnavailable }`; no launch |
| executable unreadable | marker present, `exe = None` | owner or candidate | `Uncertain { CandidateUnproven }`; no launch |
| marker mismatch | another profile's dir | owner pid | foreign; excluded; `NoRuntime` only if the rest is complete |
| two verified mains | two E1 processes | — | `Uncertain { MultipleCandidates }`; no adoption |
| exit between reads | first read `Some`, second `None` | — | `NoRuntime` if the probe completed; else `Uncertain` |
| identity changes mid-inspection | same PID, two start ticks | — | `Uncertain { ConflictingIdentity }`; nothing written |

Assertions common to all: no token allocated or retired, no lifecycle write, no
`Spawn` action, and the sample/identity is retained.

### 8.2 Real crash/restart validation (M3.3 acceptance, not M3.1)

Procedure, on an isolated profile under temporary `XDG_*` directories:

1. Launch the test browser; record PID, start ticks, executable path and the
   exact `--user-data-dir`.
2. Confirm the lock target names that PID.
3. Kill the browser with `SIGKILL` (a real abrupt termination).
4. Without restarting NEXUS, run one probe: assert `Gone`/stale classification
   and that the recorded identity is dead by start-tick comparison.
5. Start a second `AppContext`; run `reconcile_all`; assert no adoption, no
   `Crashed` write for a row that was already terminal, and that Open may spawn
   exactly once.
6. Assert no unrelated process on the host was adopted, tracked or signalled.

This validation is **not performed during M3.1**. Stale-lock recovery cannot be
promoted until it passes in M3.3 and is repeated once after a real Brave crash
(wrapper case).

---

## 9. Revised migration plan

Engine work stays separated. M3.2 is pure and headless; M3.3 and M3.4 each own
one engine.

### M3.2 — Coordinator ownership uncertainty and token lifecycle

| Item | Content |
|---|---|
| Responsibility | `Presence::Uncertain` + `Uncertainty` (`AttributionUnavailable`, `ConflictingIdentity`, `CandidateUnproven`, `MultipleCandidates`, `SingletonOwnerUnverified`, `EvidenceUnavailable`), the problem codes `ATTRIBUTION_UNAVAILABLE`, `CONFLICTING_IDENTITY`, `RUNTIME_NOT_ADOPTED`, the `Uncertain` matrix (§6), retirement in `accept` (§5.2), `observe` engine guard, the §5.5 amended rows |
| Allowed | `src/core/coordinator.rs` and its `#[cfg(test)]` module; `src/error.rs` for the single `UnsupportedObservation` variant |
| Forbidden | `src/chromium/**`, `src/ui/**`, `src/webkit.rs`, `src/application.rs`, `app_registry.rs`, schema, Cargo |
| Tests | §7.1 A1/A4, §7.2 B1–B3, §6 matrix, retirement/idempotency, engine matrix, release run of retirement + mismatch |
| Gate | `cargo test --locked`; `cargo check --locked --all-targets`; one `--release` run of the token tests |
| Graphical | none |
| Depends on | acceptance of this amendment |
| Stop if | a §8.13.11 invariant must change, or a retirement rule needs the registry |

### M3.3 — Chromium attribution, stale lock, adoption and routing

| Item | Content |
|---|---|
| Responsibility | classify E1–E6; whole-slice candidates; lock sampling; capability probe; §5.5 adoption; remove `entry_transitions`/pre-probe crash; route launch/scan/timeouts through `decide`+`commit_plan`+`accept`; retain `LastKnownRuntime`; complete-evidence scan report |
| Allowed | `src/chromium/{process,x11,mod}.rs`, `src/application.rs` (reconcile only), `tests/chromium_graphical.rs` |
| Forbidden | `src/core/coordinator.rs` policy changes, `src/ui/**`, `src/webkit.rs`, schema, Cargo |
| Tests | §8.1 fixtures, §7.1 A2–A4, §7.2 B4, graphical 14, real crash/restart §8.2 |
| Gate | headless suite; graphical suite; §8.2 validation; release classification tests |
| Graphical | required — stop on any failure |
| Depends on | M3.2 |
| Stop if | adoption needs a pre-probe write, or a timing assumption is required for correctness |

### M3.4 — WebKit observation and token integration

| Item | Content |
|---|---|
| Responsibility | route `entry_state`/`handle_event`/`shutdown`; `Surface` stores `token.generation`; retire on `Unloaded`/`Crashed`; WebKit never emits `WindowGone`/`Launch*` |
| Allowed | `src/ui/app_window.rs`, `src/webkit.rs` (token plumbing only), `tests/webkit_graphical.rs` |
| Forbidden | `src/chromium/**`, `src/core/coordinator.rs` policy, schema, Cargo |
| Tests | existing 8 + close-during-`Recovering`; token retirement; wrong-engine rejection |
| Gate | graphical suite; headless coordinator tests still green |
| Graphical | required |
| Depends on | M3.2 |
| Stop if | GTK signal ordering would need a thread |

Out of scope here: delete-while-running (D4) and the cleanup step; they remain in
the §10 sequence as M6/M7 and do not block M3.

---

## 10. Remaining assumptions and open questions

### Assumptions to validate in M3.3

* `xwininfo` is present and a successful empty enumeration is a valid capability
  probe. Not measured; the graphical suite covers normal sessions only.
* Chromium writes `SingletonLock` early enough to close the scan→spawn window.
  Unmeasured; §8.2 is the first real check.
* `/proc/<pid>/exe` is readable for same-user browsers; permission-denied is
  designed but not exercised.

### Open, non-blocking for M3.2

* **O1 — problem deduplication.** `Uncertain` is re-evaluated every scan (1 Hz);
  the table stipulates one problem per decision. Recommend the adapter emit the
  problem only on a transition into `Uncertain` for that app, and once per
  reason, not per poll. M3.2 specifies the plan; the dedupe lives in the adapter.
* **O2 — `LastKnownRuntime` lifetime.** Proposed: until the app is deleted, a
  new runtime is tracked, or a verified dead identity is recorded. Needs a
  decision before M3.3; it is a small map, not persisted.
* **O3 — `Uncertain` blocks Recover indefinitely.** By policy, yes. The user can
  inspect the process manually; NEXUS offers no "force launch" (that would be
  the unmanaged fallback D1 forbids). Confirm this is the desired UX.
* **O4 — `Installed + LiveWindow`.** §5.5 keeps the refusal. If adoption is
  wanted there, the same `Track` row applies; not required by Q3.
* **O5 — `Error + LiveWindowless` then window appears.** M1.2 records no
  transition on adoption, so the row stays `Error` while the runtime may become
  visible. No `Error → Active` edge exists. Recommend, in M3.3, using the same
  `[Launching, Active]` re-bind plan when a tracked windowless runtime later
  attributes a window, or leave it as a display-only staleness. Not a safety
  issue; needs a decision before the retry UX is finished.

None of O1–O5 changes ownership, launch, retirement or engine filtering.

---

## 11. Verdict

`PASS`.

The two policies that kept M3 `CONDITIONAL` are now decided (D1, D2), the
terminal-`Error` sequence is explicit and ordered against the M2 persistence
boundary (D3, §5), `Uncertain` has a total and uniform behaviour table (§6), the
two source defects have exact regression contracts (§7), stale-lock recovery has
deterministic fixtures and a real-process gate that M3.1 does not perform (§8),
and the implementation is split into one headless coordinator phase followed by
one phase per engine (§9).

The only decision-table change beyond the M3 audit is the `Unloaded`/`Error` +
`LiveWindow` adoption row (§5.5), forced by the requirement that a positively
attributed runtime be adoptable after a terminal `Error`. It is stated as an
amendment; if it is rejected, this verdict becomes `CONDITIONAL` and Q3 step 7
has no legal path.

Nothing was implemented, and no file outside this document and the additive
notes in `M3_ARCHITECTURE_AUDIT.md` was modified.
