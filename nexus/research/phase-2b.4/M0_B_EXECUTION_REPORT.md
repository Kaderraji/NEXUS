# NEXUS Phase 2B.4 / M0-B — Checkpoint Execution Report

**Date:** 2026-12-10
**Branch:** `feat/phase-1-foundation`
**Starting HEAD:** `44482a0db8d44de06b00e6c7c1132705542d121b`
**Final HEAD:** `263a7e8` (six commits)
**Scope:** execution of the C0–C5 sequence approved in
`M0_A_CHECKPOINT_AUDIT.md` §6, with the M0-A.1 contract clarification folded
into C5. No lifecycle coordinator work (M1–M4) was started.
**Result:** **all six commits created; every checkpoint gate executed and
passed where the host permits; nothing pushed; no history rewritten.**

---

## 1. Commits created

| # | Hash | Subject | Files | +/− |
|---|---|---|---|---|
| C0 | `57aac67` | `docs(research): add the Phase 2A runtime architecture report` | 1 A | +1346 |
| C1 | `4b474dc` | `feat(db): enforce profile ownership with schema v2 and v3` | 6 A, 9 M | +2436 −43 |
| C2 | `b11ad2f` | `feat(webkit): embed WebKitGTK 6 with a persistent per-application profile` | 4 A, 7 M | +3149 −93 |
| C3 | `d846df6` | `feat(chromium): run Chrome and Brave as attributed external runtimes` | 19 A, 6 M | +6462 −18 |
| C4 | `af4ba7c` | `docs: document the WebKit and Chromium runtimes` | 5 M | +481 −99 |
| C5 | `263a7e8` | `docs(research): audit the lifecycle and record the M0 checkpoint plan` | 3 A | +3566 |

`git rev-list --count 44482a0..HEAD` = **6**. No merge commits. No commit in the
range deletes or renames a file (`git log --diff-filter=DR --summary` is empty).

Full messages, as committed (no signature, per `AGENTS.md` §4):

```text
57aac67  docs(research): add the Phase 2A runtime architecture report

4b474dc  feat(db): enforce profile ownership with schema v2 and v3

         Phases 2B.1 and 2B.1.1 share one commit: 2B.1.1 corrected the schema
         before anything was committed, and the tests assert version 3 only, so a
         version-2 intermediate exists nowhere.

b11ad2f  feat(webkit): embed WebKitGTK 6 with a persistent per-application profile

         The rewrite of `ui/app_window.rs` and the shared `dialogs::confirm_delete`
         it calls are Phase 2B.3 artefacts that cannot be separated: the window file
         is a full rewrite with no 2B.2-era blob to split against, and the call is
         the five-argument delete dialog. Committing the window without the dialog
         would not compile. They ship here, with the engine they belong to, and are
         disclosed as cross-phase content.

d846df6  feat(chromium): run Chrome and Brave as attributed external runtimes

         Phases 2B.3 and 2B.3.1 are one commit: both live in the same untracked
         module and graphical suite, so no pre-correction blob exists to split
         against. This includes Addendum A's lifecycle correction (Idle
         reconciliation, clean exit after Idle, no duplicate windowless browser),
         which ships with the runtime it corrects.

af4ba7c  docs: document the WebKit and Chromium runtimes

         Also corrects the `docs/STATUS.md` "In progress" paragraph, which still
         claimed the Phase 2B tree was uncommitted.

263a7e8  docs(research): audit the lifecycle and record the M0 checkpoint plan

         Includes the M0-A.1 contract review: the corrected competing-writer test
         and the split between pure intent and coordinator-allocated runtime
         tokens.
```

---

## 2. Starting Git state

Recorded before any Git state changed:

```text
$ git rev-parse --abbrev-ref HEAD
feat/phase-1-foundation
$ git rev-parse HEAD
44482a0db8d44de06b00e6c7c1132705542d121b
$ git diff --cached --stat
(empty)
$ git stash list
(empty)
$ git status --porcelain=v1 | wc -l
40          # 23 " M" + 17 "??" entries
```

23 modified tracked files, 31 untracked phase files in 17 entries (32 including
the M0-A report, 33 including the M0-A.1 review), nothing staged, no stash —
identical to the baseline recorded in `M0_A_CHECKPOINT_AUDIT.md` §2.2.

---

## 3. Files included in each commit

### C0 — `57aac67`

```text
A  nexus/research/phase-2a/PHASE2A_ARCHITECTURE_REPORT.md
```

### C1 — `4b474dc`

```text
A  nexus/data/migrations/002_profile_integrity.sql
A  nexus/data/migrations/003_profile_uniqueness.sql
A  nexus/research/phase-2b.1.1/PHASE2B_1_1_REPORT.md
A  nexus/research/phase-2b.1/PHASE2B_1_REPORT.md
A  nexus/src/profiles.rs
A  nexus/tests/profile_tests.rs
M  nexus/src/core/app_registry.rs
M  nexus/src/core/lifecycle.rs
M  nexus/src/database/migrations.rs
M  nexus/src/error.rs
M  nexus/src/lib.rs                 (partial: one line)
M  nexus/src/models/profile.rs
M  nexus/tests/database_tests.rs
M  nexus/tests/lifecycle_tests.rs
M  nexus/tests/registry_tests.rs
```

### C2 — `b11ad2f`

```text
A  nexus/research/phase-2b.2/PHASE2B_2_REPORT.md
A  nexus/src/webkit.rs
A  nexus/tests/webkit_graphical.rs
A  nexus/tests/webkit_tests.rs
M  nexus/Cargo.lock
M  nexus/Cargo.toml                 (partial: no chromium stanza)
M  nexus/src/application.rs         (partial: visibility only)
M  nexus/src/lib.rs                 (partial: one line)
M  nexus/src/models/app.rs
M  nexus/src/ui/app_window.rs       (2B.3 delete wiring, disclosed)
M  nexus/src/ui/dialogs.rs          (shared `confirm_delete`, disclosed)
```

### C3 — `d846df6`

```text
A  nexus/research/phase-2b.3/PHASE2B_3_REPORT.md
A  nexus/research/phase-2b.3/scripts/measure_chromium.py
A  nexus/research/phase-2b.3/raw/brave-1.json
A  nexus/research/phase-2b.3/raw/chrome-1.json
A  nexus/research/phase-2b.3/raw/chrome-3.json
A  nexus/research/phase-2b.3/raw/chrome-5.json
A  nexus/research/phase-2b.3/raw/nexus-shell.json
A  nexus/research/phase-2b.3/raw/nexus-with-runtime.json
A  nexus/research/phase-2b.3/raw/warm-cold.json
A  nexus/research/phase-2b.3/raw/warm.json
A  nexus/src/chromium/discovery.rs
A  nexus/src/chromium/exec.rs
A  nexus/src/chromium/mod.rs
A  nexus/src/chromium/process.rs
A  nexus/src/chromium/profile.rs
A  nexus/src/chromium/x11.rs
A  nexus/src/ui/launch.rs
A  nexus/tests/chromium_graphical.rs
A  nexus/tests/chromium_tests.rs
M  nexus/Cargo.toml                 (remaining hunk: chromium stanza)
M  nexus/src/application.rs         (remaining hunks)
M  nexus/src/lib.rs                 (remaining hunks)
M  nexus/src/ui/components/app_list.rs
M  nexus/src/ui/dashboard.rs
M  nexus/src/ui/mod.rs
```

All eight raw JSON samples and `measure_chromium.py` are in C3, with the report
that cites them.

### C4 — `af4ba7c`

```text
M  docs/STATUS.md
M  nexus/README.md
M  nexus/docs/ARCHITECTURE.md
M  nexus/docs/DATABASE.md
M  nexus/docs/LIFECYCLE.md
```

### C5 — `263a7e8`

```text
A  nexus/research/phase-2b.4/M0_A_1_CONTRACT_REVIEW.md
A  nexus/research/phase-2b.4/M0_A_CHECKPOINT_AUDIT.md
A  nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md
```

---

## 4. Hunk-staging verification

`git add -p` is interactive, so each partial file was staged by building the
intended index blob from `HEAD:<path>` plus exactly the required lines, then
`git hash-object -w` + `git update-index --cacheinfo 100644,<blob>,<path>`. The
working tree was never modified by this and no `git add .`/`-A` was used
anywhere. Evidence:

```text
$ git show <sha> --numstat -- nexus/src/lib.rs nexus/src/application.rs nexus/Cargo.toml
4b474dc  1   0  nexus/src/lib.rs
b11ad2f  20  0  nexus/Cargo.toml
b11ad2f  5   1  nexus/src/application.rs
b11ad2f  1   0  nexus/src/lib.rs
d846df6  7   0  nexus/Cargo.toml
d846df6  31  2  nexus/src/application.rs
d846df6  6   3  nexus/src/lib.rs
```

| File | C1 staged | C2 staged | C3 staged |
|---|---|---|---|
| `src/lib.rs` | `+pub mod profiles;` | `+pub mod webkit;` | crate-doc rewrite + `+pub mod chromium;` |
| `src/application.rs` | — | 4-line doc comment + `pub fn build` (5/1) | `ChromiumHost` import, field, `new()`, `attach`, `report_problem`, `let context` shape (31/2) |
| `Cargo.toml` | — | `webkit6` dep, `[[test]] webkit_graphical`, `[dev-dependencies]` (20/0) | `[[test]] chromium_graphical` only (7/0) |

Verified before each commit with `git diff --cached --name-status` and
`git diff --cached -- <partial files>`. In particular:

* C1's `lib.rs` diff contains only `+pub mod profiles;` — no doc paragraph, no
  `webkit`, no `chromium`.
* C2's `application.rs` contains no occurrence of `chromium` or `report_problem`;
  its `build` body keeps HEAD's `Ok(Rc::new(Self { … }))`.
* C2's `Cargo.toml` has exactly one `[[test]]` block; the `chromium_graphical`
  target cannot precede its file.
* C3's remaining hunks are exactly the Chromium pieces (`git diff` before staging
  showed only the `ChromiumHost`/`report_problem`/`pub mod chromium`/doc changes
  and the chromium stanza).

---

## 5. Per-checkpoint results

Each checkpoint was validated in a **separate detached worktree** at the commit
under test (`git worktree add --detach /tmp/m0b-cN <sha>`), never in the live
dirty tree. A shared warm `CARGO_TARGET_DIR` was used only as a build cache; the
sources under test were the worktree's. Worktrees were removed afterwards.

| Checkpoint | Commit | Build | Headless tests | lib / integration | `check --all-targets` | clippy | Graphical |
|---|---|---|---|---|---|---|---|
| C0 | `57aac67` | docs only; not rebuilt | — | — | — | NOT RUN | — |
| C1 | `4b474dc` | **ok** (1 m 14 s) | **59** observed | 22 / 37 | **ok** | NOT RUN | not present |
| C2 | `b11ad2f` | **ok** | **72** observed | 27 / 45 | **ok** | NOT RUN | WebKit **8/8 passed** on `:0` |
| C3 | `d846df6` | **ok** | **117** observed | 64 / 53 | **ok** | NOT RUN | Chromium **10/10 passed** on `:0` |
| C4 | `af4ba7c` | **ok** | **117** observed | 64 / 53 | **ok** | NOT RUN | skipped in `cargo test` by design |
| C5 | `263a7e8` | **ok** (`make check`) | **117** observed | 64 / 53 | **ok** | SKIPPED by Makefile | skipped by design |

Observed totals match the audit's derived expectations exactly (59 / 72 / 117).
These are now **observed**, not derived: each was produced in a clean worktree at
the commit under test.

C0 was deliberately not built: it adds one Markdown file and no compilable input,
and the audit's C0 gate asks only that the tree still equals the Phase 1 baseline.
Its file boundary was verified when staging (`git status` no longer listed
`phase-2a/`), not by a test run.

C1 detail (`cargo test --locked`): 22 + 0 + 17 + 8 + 5 + 7 + 0 doc = 59.
C2: 27 + 0 + 17 + 8 + 5 + 7 + 8 + 0 = 72. C3/C4/C5: 64 + 0 + 8 + 17 + 8 + 5 +
7 + 8 + 0 = 117.

### Graphical suites

Both suites are custom `harness = false` binaries that self-skip unless
`--ignored` is passed, so `cargo test` never runs them by accident.

* **C2 WebKit** —
  `DISPLAY=:0 GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1 cargo test --test webkit_graphical --locked -- --ignored --test-threads=1`
  → `8 test(s) passed`, exit 0. Includes activation/unload/reopen, network
  failure and retry, crash recovery with profile retention, local-file refusal and
  the memory measurement test.
* **C3 Chromium** —
  `DISPLAY=:0 cargo test --test chromium_graphical --locked -- --ignored --test-threads=1`
  → `chromium_graphical: all tests passed`, exit 0, all 10 tests:
  attribution + normal close, Brave wrapper identity, no second instance, crash
  classification + profile reuse, storage isolation across restarts, restart
  adoption, delete keeps the profile, windowless idle + later kill, clean exit
  after idle, no duplicate windowless browser on restart.

Both ran on `:0` (the session display available on this host), not `:98`. No
suite was counted as passing without its exit status.

### Final gate — `make check`

Run on the clean tree at `263a7e8`: **exit 0**.

```text
harness: cargo build --release --locked     ok (1 m 40 s)
harness: cargo test  --release --locked     ok, 0 tests
app:     cargo build --locked               ok
app:     cargo test  --locked               ok, 117 tests
fmt:    SKIPPED (rustfmt is not installed)
clippy: SKIPPED (clippy is not installed)
lint:   python and bash syntax OK
```

The harness sources were untouched by all six commits
(`git diff --name-only 44482a0..HEAD -- nexus/research/phase-0.5` is empty), so
its result is independent of this task.

---

## 6. Deviations, failures and blocked gates

No commit failed and no gate was blocked. The following are recorded deviations
or limitations, all environmental or explicitly authorized:

1. **clippy: NOT RUN, everywhere.** `cargo clippy` is not installed on this host
   (`error: no such command: clippy`), and `rustfmt` is absent too. The audit's
   clippy gates therefore could not be executed. The repository's own
   `make check` prints `clippy: SKIPPED (clippy is not installed)` and
   `fmt: SKIPPED (rustfmt is not installed)`, so this is a known host condition,
   not a silent pass. As a substitute static gate, `cargo check` was run at C1–C5
   with `--locked --all-targets`; all passed. It is not a lint and is not claimed
   to be one.
2. **Graphical display.** The suites were run on `:0` rather than the `:98` used
   in earlier phases. Both displays are X11-capable here; `:98` is not running.
3. **C4 contains one content edit.** `docs/STATUS.md`'s "In progress" paragraph
   still said the Phase 2B tree was uncommitted (audit R-5). Rule 10 required the
   correction as part of C4, so the paragraph now states that Phases 2B.1, 2B.1.1,
   2B.2, 2B.3 and 2B.3.1 are committed. That is the only prose changed; no other
   documentation was edited.
4. **Residual STATUS wording (observed, not edited).** `docs/STATUS.md` "Next
   steps" item 1 still reads "Review … then commit in small atomic commits". That
   is now historical advice rather than a pending action. It is outside R-5's
   identified statement, and rule 10 forbids unrelated documentation edits, so it
   was left as written. Flagged here for a follow-up decision.
5. **`docs/MEMORY.md` left untouched.** Rule 9 forbids committing it or altering
   `.gitignore`; `AGENTS.md` §5/§8 asks for a memory update at task end. The task
   rule wins; the phase findings remain in this report and the audit.
6. **M0-A.1 not back-ported.** `M0_A_CHECKPOINT_AUDIT.md` §9 item 5 still
   summarises the retired concurrency sketch as a "deterministic concurrency
   proof". C5 committed it verbatim, as authorized (three reports, no edits). The
   operative text is `PHASE2B_4_ARCHITECTURE_AUDIT.md` §8.13.6.
7. **Deliverable is untracked by design.** This report postdates C5 and is the
   only working-tree entry after the six commits. Committing it would require a
   seventh commit, which the authorization does not include.

---

## 7. Final state

```text
$ git rev-parse --abbrev-ref HEAD
feat/phase-1-foundation

$ git log --oneline -7
263a7e8 docs(research): audit the lifecycle and record the M0 checkpoint plan
af4ba7c docs: document the WebKit and Chromium runtimes
d846df6 feat(chromium): run Chrome and Brave as attributed external runtimes
b11ad2f feat(webkit): embed WebKitGTK 6 with a persistent per-application profile
4b474dc feat(db): enforce profile ownership with schema v2 and v3
57aac67 docs(research): add the Phase 2A runtime architecture report
44482a0 docs: record the Phase 1.1 validation

$ git status --porcelain=v1
?? nexus/research/phase-2b.4/M0_B_EXECUTION_REPORT.md
```

**No source modification** was performed by this task. Every staged file was the
working tree's existing content; the only file content edited by hand was the
authorized `docs/STATUS.md` paragraph, and no file was deleted. The tree after C5
therefore contains exactly the pre-task content plus that paragraph, with the six
commits recording it.

### 7.1 Nothing lost

```text
tracked files at 44482a0 : 185
tracked files at 263a7e8 : 218
files added in range     : 33   (185 + 33 = 218)
files deleted or renamed : 0
```

All 33 pending files are committed: 31 phase files + the M0-A report + the
M0-A.1 review. Spot-check at HEAD:

```text
nexus/data/migrations/002_profile_integrity.sql
nexus/data/migrations/003_profile_uniqueness.sql
nexus/research/phase-2a/PHASE2A_ARCHITECTURE_REPORT.md
nexus/research/phase-2b.1/PHASE2B_1_REPORT.md
nexus/research/phase-2b.1.1/PHASE2B_1_1_REPORT.md
nexus/research/phase-2b.2/PHASE2B_2_REPORT.md
nexus/research/phase-2b.3/PHASE2B_3_REPORT.md
nexus/research/phase-2b.3/scripts/measure_chromium.py
nexus/research/phase-2b.3/raw/{brave-1,chrome-1,chrome-3,chrome-5,
                               nexus-shell,nexus-with-runtime,warm-cold,warm}.json
nexus/research/phase-2b.4/{PHASE2B_4_ARCHITECTURE_AUDIT,M0_A_CHECKPOINT_AUDIT,
                           M0_A_1_CONTRACT_REVIEW}.md
nexus/src/{profiles,webkit}.rs
nexus/src/chromium/{mod,discovery,exec,process,profile,x11}.rs
nexus/src/ui/launch.rs
nexus/tests/profile_tests.rs
nexus/tests/webkit_tests.rs
nexus/tests/webkit_graphical.rs
nexus/tests/chromium_tests.rs
nexus/tests/chromium_graphical.rs
```

### 7.2 Ignored paths

Unchanged and still present:

```text
!! .freebuff/
!! AGENTS.md
!! docs/MEMORY.md
!! freebuff-chat-2026-12-10T11-15-21.745Z.md
!! nexus/research/phase-0.5/target/
!! nexus/target/
```

`git diff 44482a0..HEAD -- .gitignore docs/MEMORY.md AGENTS.md` is empty, so the
ignore rules and the memory file were not touched.

### 7.3 No push, no rewrite

* No `git push`, `--force`, `rebase`, `reset`, `amend`, `filter-branch`, `stash`
  or checkout of existing history was executed at any point.
* `git remote -v` shows `origin` (GitHub); the branch has **no upstream**
  (`git branch -vv` lists `feat/phase-1-foundation` with no tracking ref), so no
  push could have been implicit.
* Remote-tracking refs are unchanged and predate this task:

```text
refs/remotes/origin/HEAD 0c1e0e0
refs/remotes/origin/main 0c1e0e0
```

* All work happened on `feat/phase-1-foundation`; `main` was not touched.

---

## 8. Validation summary

| Requirement | Result |
|---|---|
| Starting state verified before any change | yes — branch, HEAD, empty index, no stash, 23 M / 17 ?? |
| Every pending file preserved | yes — 185 → 218, 0 deletions/renames |
| §6 ownership and hunk boundaries followed | yes — three partial files, verified per commit |
| No broad `git add .`/`-A` | yes — every add used explicit paths |
| `git diff --cached` inspected before each commit | yes |
| No amend/squash/rebase/reset/force | yes |
| No packages or dependency changes | yes — `Cargo.toml`/`Cargo.lock` changes are pre-existing phase content |
| `docs/MEMORY.md` untouched, `.gitignore` untouched | yes |
| R-5 STATUS correction in C4 | yes |
| Three Phase 2B.4 reports in C5 | yes |
| Raw Chromium evidence and script in C3 | yes — 8 JSON + script |
| Intermediate checkpoints validated on clean checkouts | yes — one worktree per checkpoint |
| Clippy gates | **NOT RUN** — tool absent (reported SKIPPED by `make check`) |
| Graphical suites | WebKit 8/8, Chromium 10/10, both on `:0` |
| Final tree clean except the deliverable and ignored paths | yes |
| No push | yes |
| M1–M4 implementation started | no |

---

## 9. What M0-B did not do

No `src/core/coordinator.rs`, no `commit_plan`, no token allocation, no
reconciliation pass, no coordinator-routed adapter. The M0-A.1 contract remains a
specification. M1–M4 are untouched and still gated on their own approvals.
