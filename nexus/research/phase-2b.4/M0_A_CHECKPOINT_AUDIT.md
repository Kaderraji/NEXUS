# NEXUS M0-A — Git Checkpoint Audit and Coordinator Contract Clarification

**Phase:** M0-A (inspection and report-only correction)
**Branch:** `feat/phase-1-foundation` (unchanged)
**HEAD at start and at end:** `44482a0db8d44de06b00e6c7c1132705542d121b`
**Date:** 2026-12-10
**Authorization:** inspect Git state and history; map pending work to phases; propose a
commit sequence; clarify §8 of the Phase 2B.4 audit. **No implementation, no staging,
no commit, no push.**

---

## 1. Executive summary

1. **The baseline is exactly the state the previous audit recorded.** HEAD is still
   `44482a0` on `feat/phase-1-foundation`; 23 tracked files are modified, 31 files in
   17 untracked directory entries are new, nothing is staged, and there is no stash.
   Porcelain now has **40** entries: 39 from the prior audit plus the new
   `nexus/research/phase-2b.4/` directory. No file outside `phase-2b.4/` has a
   modification time later than the prior audit, so **the working tree did not change
   while this task ran** (§2, §10).
2. **Five completed phases have no commit at all.** Phases 2B.1, 2B.1.1, 2B.2, 2B.3 and
   2B.3.1 exist only in the working tree. HEAD is the Phase 1.1 validation commit, so
   every line of 2B work is uncommitted. The Phase 2A research report is also untracked
   and predates 2B.1.
3. **Phase boundaries are not the same as file boundaries.** Nine files contain work from
   two or more phases (`lib.rs`, `Cargo.toml`, `application.rs`, `app_window.rs`,
   `models/app.rs` indirectly, `migrations.rs`, `database_tests.rs`, and the four
   cumulative documents). Two pairs of untracked files contain 2B.3 *and* 2B.3.1
   together, and untracked files have no history to split against.
4. **A clean one-commit-per-phase sequence is impossible without manufacturing history.**
   Specifically: `app_window.rs` is a whole-file rewrite from a placeholder to the final
   WebKit window *plus* 2B.3's shared delete dialog, and `dialogs.rs`'s `confirm_delete`
   is the function it calls; `migrations.rs` and `database_tests.rs` carry schema v2 and
   v3 as one state; `chromium/mod.rs` and `chromium_graphical.rs` carry 2B.3 and its
   2B.3.1 correction as one artefact. Reconstructing intermediates would require writing
   source that never existed.
5. **Proposed sequence: six commits** — C0 Phase 2A report, C1 schema/profile foundation
   (2B.1 + 2B.1.1), C2 WebKit runtime (2B.2, carrying two 2B.3 UI files), C3 external
   Chromium runtime (2B.3 + 2B.3.1), C4 documentation, C5 Phase 2B.4/M0-A research. Four
   files need hunk-level staging (`lib.rs`, `Cargo.toml`, `application.rs`); every other
   file is committed whole.
6. **Expected headless test totals per checkpoint, computed from the module closure:**
   C1 = 59, C2 = 72, C3 = 117. None of the intermediate checkpoints was built: verifying
   them requires creating the commits, which this task is not authorized to do. The
   counts are derived from the actual `#[test]` inventory (§7), not observed.
7. **The §8 inconsistency is resolved in the audit report** by an addendum, §8.13, that
   replaces operation-based write ownership with a decision/persist/execute/observe
   separation and one serialized persistence boundary using `BEGIN IMMEDIATE`. The
   original §8.3/§8.5 passages are retained and annotated as superseded; no historical
   finding was changed.
8. **Recommendation: READY FOR COMMIT AUTHORIZATION** (§11), with the four-item
   prerequisite list in §8 — chiefly that each checkpoint must be validated on a clean
   checkout of that commit, because the live working tree still contains later phases.

---

## 2. Exact initial and final Git status

### 2.1 Commands run

```bash
git status --short
git status --porcelain=v2
git diff --stat
git diff --name-status
git diff --cached --stat
git diff --cached --name-status
git log --oneline --decorate -20
git branch --show-current
git rev-parse HEAD
git ls-files --others --exclude-standard
git status --short --ignored=matching
git stash list
git branch -a -v
```

### 2.2 Initial state (before any edit in this task)

```
$ git branch --show-current
feat/phase-1-foundation

$ git rev-parse HEAD
44482a0db8d44de06b00e6c7c1132705542d121b

$ git diff --cached --stat
(empty)

$ git stash list
(empty)
```

`git status --short`:

```
 M docs/STATUS.md
 M nexus/Cargo.lock
 M nexus/Cargo.toml
 M nexus/README.md
 M nexus/docs/ARCHITECTURE.md
 M nexus/docs/DATABASE.md
 M nexus/docs/LIFECYCLE.md
 M nexus/src/application.rs
 M nexus/src/core/app_registry.rs
 M nexus/src/core/lifecycle.rs
 M nexus/src/database/migrations.rs
 M nexus/src/error.rs
 M nexus/src/lib.rs
 M nexus/src/models/app.rs
 M nexus/src/models/profile.rs
 M nexus/src/ui/app_window.rs
 M nexus/src/ui/components/app_list.rs
 M nexus/src/ui/dashboard.rs
 M nexus/src/ui/dialogs.rs
 M nexus/src/ui/mod.rs
 M nexus/tests/database_tests.rs
 M nexus/tests/lifecycle_tests.rs
 M nexus/tests/registry_tests.rs
?? nexus/data/migrations/002_profile_integrity.sql
?? nexus/data/migrations/003_profile_uniqueness.sql
?? nexus/research/phase-2a/
?? nexus/research/phase-2b.1.1/
?? nexus/research/phase-2b.1/
?? nexus/research/phase-2b.2/
?? nexus/research/phase-2b.3/
?? nexus/research/phase-2b.4/
?? nexus/src/chromium/
?? nexus/src/profiles.rs
?? nexus/src/ui/launch.rs
?? nexus/src/webkit.rs
?? nexus/tests/chromium_graphical.rs
?? nexus/tests/chromium_tests.rs
?? nexus/tests/profile_tests.rs
?? nexus/tests/webkit_graphical.rs
?? nexus/tests/webkit_tests.rs
```

`git diff --stat`:

```
 docs/STATUS.md                      | 174 +++++++----
 nexus/Cargo.lock                    |  83 ++++++
 nexus/Cargo.toml                    |  27 ++
 nexus/README.md                     |  69 +++--
 nexus/docs/ARCHITECTURE.md          | 163 ++++++++++-
 nexus/docs/DATABASE.md              |  86 +++++-
 nexus/docs/LIFECYCLE.md             |  90 +++++-
 nexus/src/application.rs            |  39 ++-
 nexus/src/core/app_registry.rs      | 135 +++++++--
 nexus/src/core/lifecycle.rs         |  16 +-
 nexus/src/database/migrations.rs    |  83 +++++-
 nexus/src/error.rs                  |   5 +
 nexus/src/lib.rs                    |  11 +-
 nexus/src/models/app.rs             |  11 +-
 nexus/src/models/profile.rs         |  37 ++-
 nexus/src/ui/app_window.rs          | 570 ++++++++++++++++++++++++++++++------
 nexus/src/ui/components/app_list.rs |  27 +-
 nexus/src/ui/dashboard.rs           |  23 +-
 nexus/src/ui/dialogs.rs             |  51 +++-
 nexus/src/ui/mod.rs                 |   1 +
 nexus/tests/database_tests.rs       | 523 ++++++++++++++++++++++++++++++++-
 nexus/tests/lifecycle_tests.rs      |  63 ++++
 nexus/tests/registry_tests.rs       |   8 +-
 23 files changed, 2042 insertions(+), 253 deletions(-)
```

Counts: **23 modified tracked files, 0 staged, 17 untracked directory entries containing
31 files, 40 porcelain lines.**

### 2.3 Repository history

```
$ git log --oneline --decorate -20
44482a0 (HEAD -> feat/phase-1-foundation) docs: record the Phase 1.1 validation
4ac08cb chore: run formatting and lint in make check when available
b9b8ee1 test: cover lifecycle cascade and insertion-order state derivation
5730f3b fix: delete an application without aborting the process
e6af3eb fix: refresh the dashboard through a weak window handle
7d54158 style: apply rustfmt and fix the two clippy findings
640d618 docs: update status for Phase 1
2c9326b chore: extend make check to the application
de9dca5 docs: document the Phase 1 architecture
42072d9 test: cover database, lifecycle and registry
23b09de feat: implement the Phase 1 native foundation
0c1e0e0 (origin/main, origin/HEAD, main) chore: untrack local agent files
2da9496 (docs/agent-guidelines) docs: record the cargo cache merge
78356a3 docs: note cold crate download and cargo cache location
f85f94e chore: ignore local agent files
95ee770 docs: add project status file
b03b80c docs: add agent guidelines and project memory
bbc7ec6 chore: add make check target
2f86bcb chore: initialize repository with NEXUS research artifacts
```

The newest commit is Phase 1.1 (`docs: record the Phase 1.1 validation`). **No commit
mentions Phase 2A, 2B.1, 2B.1.1, 2B.2, 2B.3 or 2B.3.1** — the entire Phase 2B body of
work is uncommitted, and so is the Phase 2A report even though its phase completed first.

### 2.4 Ignored paths relevant to phase work

```
$ git status --short --ignored=matching | grep '^!!'
!! .freebuff/
!! AGENTS.md
!! docs/MEMORY.md
!! freebuff-chat-2026-12-10T11-15-21.745Z.md
!! nexus/research/phase-0.5/target/
!! nexus/target/
```

* `nexus/target/` and `nexus/research/phase-0.5/target/` are build output — correctly ignored.
* `freebuff-chat-*.md` is a local session transcript — correctly ignored.
* **`docs/MEMORY.md` is ignored but is real phase work.** The Phase 2B.2 report lists it
  under "Modified in this phase" as durable findings, and `.gitignore` labels the block
  "Local-only agent files (already tracked by design)" while git reports the file as
  untracked-and-ignored. It cannot be committed without `-f` or a `.gitignore` change.
  Nothing here authorizes either; see §8 R-4.

### 2.5 Final state (after the report-only correction)

**Neither audit report is a modified tracked file.** The whole `nexus/research/phase-2b.4/`
directory is untracked, so `git diff --name-only` lists exactly the same 23 pre-existing
paths as at baseline and neither report appears in it. The number of porcelain entries is
also unchanged (40), because adding a second file inside an already-untracked directory
does not change `git status --short`. Measured:

```text
porcelain lines: 40      (23 modified + 17 untracked entries)
modified tracked: 23     (identical set to baseline; no tracked file edited)
untracked entries: 17    (unchanged)
untracked files: 32      (31 at baseline + M0_A_CHECKPOINT_AUDIT.md)
staged: none
```

`git diff --cached --stat` is still empty and HEAD is still `44482a0`; see §10 for the
verification transcript.

### 2.6 Has the tree changed since the previous audit?

**No (VERIFIED).** Two independent checks:

1. The previous audit recorded 39 porcelain entries before its report and 40 after
   (23 modified + 16 untracked entries + the new `phase-2b.4/`). The current measurement
   is 40 with the same composition.
2. Modification times: every one of the 23 modified files has an mtime at or before
   `2026-12-10 13:43:40`, and every untracked phase file at or before `14:35:49`; the
   newest file in the tree was `PHASE2B_4_ARCHITECTURE_AUDIT.md` at `15:30:23`. Nothing
   outside `phase-2b.4/` was touched during this task (`find -newermt` in §10).

---

## 3. Pending-change inventory

### 3.1 Modified tracked files

| # | Path | +/− | Content | Phase owner |
|---|---|---|---|---|
| 1 | `docs/STATUS.md` | 174 | status of every phase, backlog note | cumulative 2B.1→2B.3.1 |
| 2 | `nexus/Cargo.lock` | 83 | `webkit6`, `webkit6-sys`, `javascriptcore6(-sys)`, `soup3(-sys)` only | 2B.2 |
| 3 | `nexus/Cargo.toml` | 27 | `webkit6` dep; `[[test]]` for `webkit_graphical`; `[[test]]` for `chromium_graphical`; `[dev-dependencies]` | 2B.2 + 2B.3 |
| 4 | `nexus/README.md` | 69 | final-state description (both engines), install/test docs | 2B.3 |
| 5 | `nexus/docs/ARCHITECTURE.md` | 163 | module table incl. `profiles`/`webkit`/`chromium`/`ui::launch`, schema v2/v3 ownership | 2B.1 + 2B.1.1 + 2B.2 + 2B.3 |
| 6 | `nexus/docs/DATABASE.md` | 86 | schema version 3, uniqueness, migration runner | 2B.1 + 2B.1.1 |
| 7 | `nexus/docs/LIFECYCLE.md` | 90 | retry edge, WebKit mapping, Chromium mapping incl. `Idle` | 2B.1 + 2B.2 + 2B.3 + 2B.3.1 |
| 8 | `nexus/src/application.rs` | 39 | `pub fn build`; `ChromiumHost` field + attach; `report_problem` | 2B.2 (visibility) + 2B.3 |
| 9 | `nexus/src/core/app_registry.rs` | 135 | `ProfileStore`, directory create/rollback, engine-change profile, `profile_store()` | 2B.1 |
| 10 | `nexus/src/core/lifecycle.rs` | 16 | `Error → Launching` retry edge + unit test | 2B.1 |
| 11 | `nexus/src/database/migrations.rs` | 83 | migration table, FK-off window, pre-commit `foreign_key_check`, versions 2 and 3 | 2B.1 + 2B.1.1 |
| 12 | `nexus/src/error.rs` | 5 | `NexusError::Profile` | 2B.1 |
| 13 | `nexus/src/lib.rs` | 11 | `pub mod profiles/webkit/chromium`, crate docs | 2B.1 + 2B.2 + 2B.3 |
| 14 | `nexus/src/models/app.rs` | 11 | extracted `validate_web_url`, reused by both engines | 2B.2 |
| 15 | `nexus/src/models/profile.rs` | 37 | ownership/engine-compatibility docs, `matches_engine` | 2B.1 |
| 16 | `nexus/src/ui/app_window.rs` | 570 | placeholder → real WebKit window; delete wired through the shared dialog | 2B.2 + 2B.3 |
| 17 | `nexus/src/ui/components/app_list.rs` | 27 | per-row delete button, engine tooltip | 2B.3 |
| 18 | `nexus/src/ui/dashboard.rs` | 23 | Open dispatches via `ui::launch`; per-row delete | 2B.3 |
| 19 | `nexus/src/ui/dialogs.rs` | 51 | shared `confirm_delete`, engine hint text | 2B.3 |
| 20 | `nexus/src/ui/mod.rs` | 1 | `pub mod launch;` | 2B.3 |
| 21 | `nexus/tests/database_tests.rs` | 523 | v2/v3 upgrades, FK, uniqueness, orphan refusal | 2B.1 + 2B.1.1 |
| 22 | `nexus/tests/lifecycle_tests.rs` | 63 | retry transitions, history assertions | 2B.1 |
| 23 | `nexus/tests/registry_tests.rs` | 8 | asserts the profile directory now exists (v2) | 2B.1 |

### 3.2 Untracked paths (31 phase files in 17 entries; 32 including this report)

| Entry | Files | Kind | Phase |
|---|---|---|---|
| `nexus/data/migrations/` | `002_profile_integrity.sql`, `003_profile_uniqueness.sql` | schema | 2B.1 / 2B.1.1 |
| `nexus/src/profiles.rs` | 1 (591 lines) | source | 2B.1 |
| `nexus/src/webkit.rs` | 1 (632) | source | 2B.2 |
| `nexus/src/chromium/` | `mod.rs` (1289), `discovery.rs` (481), `process.rs` (556), `x11.rs` (379), `profile.rs` (336), `exec.rs` (182) | source | 2B.3 (+2B.3.1 in `mod.rs`) |
| `nexus/src/ui/launch.rs` | 1 (33) | source | 2B.3 |
| `nexus/tests/profile_tests.rs` | 1 (157) | test | 2B.1 (+1 test in 2B.1.1) |
| `nexus/tests/webkit_tests.rs` | 1 (220) | test | 2B.2 |
| `nexus/tests/webkit_graphical.rs` | 1 (1183) | graphical test | 2B.2 |
| `nexus/tests/chromium_tests.rs` | 1 (260) | test | 2B.3 |
| `nexus/tests/chromium_graphical.rs` | 1 (1414) | graphical test | 2B.3 (+2B.3.1) |
| `nexus/research/phase-2a/` | 1 report | report | Phase 2A (predates 2B) |
| `nexus/research/phase-2b.1/` | 1 report | report | 2B.1 |
| `nexus/research/phase-2b.1.1/` | 1 report | report | 2B.1.1 |
| `nexus/research/phase-2b.2/` | 1 report | report | 2B.2 |
| `nexus/research/phase-2b.3/` | report, `scripts/measure_chromium.py`, 8 `raw/*.json` | report + **evidence** | 2B.3 |
| `nexus/research/phase-2b.4/` | audit report + this report | report | 2B.4 / M0-A |

**Raw evidence must be preserved verbatim.** `nexus/research/phase-2b.3/raw/*.json` are
the captured measurement samples (Chrome/Brave warm/cold, NEXUS shell, with-runtime) that
the 2B.3 resource claims cite; `measure_chromium.py` is the harness that produced them.
They are small (10–108 lines each), text, and not build output. They belong with the 2B.3
report in the same commit.

---

## 4. Phase ownership map

Ownership below is assigned from three independent kinds of evidence, not from filenames:
the phase reports' own "Files changed" sections, the diff content, and modification-time
windows (2B.1 ≈ 08:53–09:18, 2B.1.1 report 09:20, 2B.2 ≈ 11:56–12:26, 2B.3 ≈
12:55–14:35, 2B.3.1 ≈ 14:25–14:35).

### 4.1 Phase 2B.1 — profile and database foundation

`data/migrations/002_profile_integrity.sql`, `src/profiles.rs`, `src/database/migrations.rs`
(runner + version 2), `src/core/app_registry.rs` (create/rollback/engine change),
`src/core/lifecycle.rs` (`Error → Launching`), `src/error.rs`, `src/models/profile.rs`,
`src/lib.rs` (`pub mod profiles`), `tests/database_tests.rs`, `tests/lifecycle_tests.rs`,
`tests/profile_tests.rs`, `tests/registry_tests.rs`, `research/phase-2b.1/`.

Independent: yes. It needs no engine module and no new dependency (`Cargo.toml` is not in
2B.1's diff, which the 2B.1 report states explicitly and the diff confirms).

### 4.2 Phase 2B.1.1 — profile ownership uniqueness

`data/migrations/003_profile_uniqueness.sql`, `src/database/migrations.rs` (version 3
entry), `tests/database_tests.rs` (v2 fixture + three tests), `tests/profile_tests.rs`
(retained-profile test), `src/profiles.rs` (one unit test), `research/phase-2b.1.1/`.

**Not separable from 2B.1.** The two phases share four files, and the current tests assert
schema version **3**. A 2B.1-only commit would have to carry a `migrations.rs` with two
entries *and* a `database_tests.rs` whose version expectations are 2 — content that exists
nowhere. The 2B.1.1 audit was a correction of 2B.1's schema, delivered before any commit.
Grouping them is the historical truth; splitting them fabricates a state that never
existed.

### 4.3 Phase 2B.2 — WebKitGTK 6 runtime

`src/webkit.rs`, `src/models/app.rs` (`validate_web_url`), `src/ui/app_window.rs`
(rewrite), `src/application.rs` (`pub fn build` — see 4.8), `src/lib.rs`
(`pub mod webkit`), `Cargo.toml` (`webkit6`, `webkit_graphical` target,
dev-dependencies), `Cargo.lock`, `tests/webkit_tests.rs`, `tests/webkit_graphical.rs`,
`research/phase-2b.2/`.

Dependency: `src/webkit.rs` imports `models::profile`, `profiles` and `validate_web_url`;
`tests/webkit_tests.rs` imports `nexus::profiles` and `nexus::webkit`. **2B.2 cannot build
without 2B.1.**

### 4.4 Phase 2B.3 — external Chromium runtime

`src/chromium/{mod,discovery,exec,process,profile,x11}.rs`, `src/ui/launch.rs`,
`src/ui/mod.rs`, `src/ui/dashboard.rs`, `src/ui/components/app_list.rs`, `src/ui/dialogs.rs`
(shared `confirm_delete`), `src/application.rs` (`ChromiumHost`, `report_problem`),
`src/lib.rs` (`pub mod chromium`), `Cargo.toml` (`chromium_graphical` target),
`README.md`, and the four cumulative docs, `tests/chromium_tests.rs`,
`tests/chromium_graphical.rs`, `research/phase-2b.3/` (report + script + raw evidence).

Dependency: the Chromium adapter calls `registry.profile_store()`
(`chromium/mod.rs:598`) and `validate_web_url` (`chromium/mod.rs:69,174`), so **2B.3 needs
2B.1 and 2B.2**.

### 4.5 Phase 2B.3.1 — Chromium lifecycle correction

Inside `src/chromium/mod.rs` (`Phase::Idle`, `entry_transitions(Idle)` empty,
`EMPTY_POLL_LIMIT` retention, `classify_exit` as the only `Unloaded` source) and
`tests/chromium_graphical.rs` (three added tests). Documented in §17 of the 2B.3 report and
reflected in `docs/LIFECYCLE.md`.

**Not separable from 2B.3.** Both files are untracked, so there is no diff and no earlier
blob to split against. Extracting the pre-correction module would mean rewriting ~1,200
lines of source by hand to recreate a version that was never committed. The correction
ships with the runtime it corrects, and the commit message must say so.

### 4.6 Phase 2B.4 / M0-A — audits

`research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md` (2B.4) and
`research/phase-2b.4/M0_A_CHECKPOINT_AUDIT.md` (this report). No source dependency; can be
committed at any point after C0, and is most useful last.

### 4.7 Phase 2A — earlier, independent

`research/phase-2a/PHASE2A_ARCHITECTURE_REPORT.md`. Its header says Phase 2A, architecture
only. It predates 2B.1 and is referenced by `docs/STATUS.md` as a completed phase. It is
not 2B work and depends on nothing pending.

### 4.8 Shared infrastructure

| Path | Shared by | Split? |
|---|---|---|
| `src/lib.rs` | 2B.1 (`profiles`), 2B.2 (`webkit`), 2B.3 (`chromium` + crate docs) | **yes** — four independent added lines/blocks |
| `Cargo.toml` | 2B.2 (dep, WebKit target, dev-deps), 2B.3 (Chromium target) | **yes** — separate stanzas |
| `src/application.rs` | 2B.2 (visibility of `build`), 2B.3 (`ChromiumHost`, `report_problem`) | **yes** — visibility line vs. field/init hunks |
| `src/database/migrations.rs` | 2B.1 (runner), 2B.1.1 (version 3) | no — see 4.2 |
| `src/ui/app_window.rs` | 2B.2 (WebKit window), 2B.3 (delete via shared dialog) | no — see 5.1 |
| `src/ui/dialogs.rs` | 2B.3 only, but required by `app_window.rs` | no — must travel with `app_window.rs` |
| `docs/*`, `README.md`, `docs/STATUS.md` | 2B.1 → 2B.3.1 | no — cumulative prose, §5.3 |

### 4.9 Unrelated or uncertain

* **None found.** Every pending path maps to a completed phase or to shared
  infrastructure. There is no scratch file, no editor backup, no generated artefact among
  the untracked paths (all 31 files are source, tests, SQL, Markdown, JSON evidence or one
  Python measurement script).
* **Uncertain, low materiality:** `src/models/app.rs` is not named in the 2B.2 report's
  file list, but `validate_web_url` (`models/app.rs:144`) exists only to serve the two
  runtimes and its mtime (09:32) falls between 2B.1.1 and 2B.2. Assigned to 2B.2.
* **`docs/MEMORY.md`** is modified phase work but ignored (§2.4, §8 R-4).

---

## 5. Interleaved-file and dependency analysis

### 5.1 `src/ui/app_window.rs` + `src/ui/dialogs.rs` — inseparable

At HEAD, `app_window.rs` is a 250-line placeholder that renders stored metadata. The
working tree replaces it with a ~700-line real WebKit window. Git therefore shows the file
as one rewrite; there is no hunk boundary between "2B.2 window" and "2B.3 delete".

The 2B.3 part is identifiable by content but not by hunk:

* `Surface.deleted` (`app_window.rs:29-31`),
* the delete button wiring at `:150-153`,
* the tail function `confirm_delete(surface)` at `:641-660`, which calls
  `crate::ui::dialogs::confirm_delete(&window, &name, Rc::clone(&surface.context),
  surface.config.id, move || …)`,
* the `if !surface.deleted.get()` guard in `shutdown` (`:566-580`).

That call is the 2B.3 signature `dialogs.rs:125-166` (five parameters, `on_deleted`
callback). **Consequence: if `app_window.rs` is committed without `dialogs.rs`, the tree
does not compile.** A split would require hand-writing a 2B.2-era `app_window.rs` (~500
lines) and a 2B.2-era local `confirm_delete` (which the diff shows was deleted). That is
manufactured history, so the two files are committed together (C2).

The two candidate groupings and why C2 is chosen over the alternative:

| Grouping | Where the WebKit window lands | Assessment |
|---|---|---|
| **A (chosen)** `app_window.rs` + `dialogs.rs` in C2 (2B.2) | with its engine, as 2B.2's report states | C2 contains two 2B.3-era files; disclosed in the commit message. Bisect attributes a WebKit window regression to WebKit. |
| B: both files in C3 (2B.3) | inside the Chromium commit | C2 would then contain `webkit.rs` and a graphical suite that drives the *placeholder* window, i.e. the WebKit feature would be committed without its UI. Rejected. |

### 5.2 `src/application.rs` — cleanly separable by line

The diff has two independent concerns in one hunk region:

1. `fn build` → `pub fn build` plus the "Public so the graphical integration tests…" doc
   comment. **Required by C2**: `tests/webkit_graphical.rs:77` calls
   `AppContext::build(paths)`, and at HEAD `build` is private. Without this line C2 does
   not compile. The 2B.2 report does not list `application.rs`, but the call site and the
   file's later mtime (12:55, 2B.3) show the visibility change was made for the graphical
   tests and the file was touched again for Chromium.
2. `ChromiumHost` import, field, `ChromiumHost::new()`, `context.chromium.attach(&context)`
   and `report_problem`. **Belongs to C3.**

Split instruction: stage only the `pub fn build` line and its doc comment in C2; the build
body at C2 must remain HEAD's `Ok(Rc::new(Self { … }))` shape (no `chromium` field). This
is a two-line intermediate and compiles.

### 5.3 Documentation — cumulative, not splittable

`nexus/docs/ARCHITECTURE.md` mentions `profiles` (2B.1), schema v3 (2B.1.1), `webkit`
(2B.2), `chromium` and `ui::launch` (2B.3) in one table and adjacent sections.
`docs/LIFECYCLE.md` has the retry edge (2B.1), the WebKit mapping (2B.2) and the Chromium
`Idle` rules (2B.3/2B.3.1). `docs/DATABASE.md` describes v3 as a single state.
`docs/STATUS.md` is the phase ledger for everything. `README.md` describes the final
system.

Splitting them would mean writing four intermediate prose versions. **They are committed
once, in C4.** Consequence: at C1–C3 the docs still describe Phase 1 and an earlier
`docs/STATUS.md`; that is expected and is why C4 exists as a separate checkpoint.

### 5.4 `migrations.rs`, `database_tests.rs`, `docs/DATABASE.md` — v2/v3 are one state

Covered in 4.2. `MIGRATIONS` (`migrations.rs:26-47`) contains versions 1, 2 and 3;
`tests/database_tests.rs:37-40` asserts the resulting version. A v2 intermediate needs a
two-entry array *and* version-2 assertions in a 780-line test file. Grouped in C1.

### 5.5 `Cargo.toml` — three stanzas, two commits

```text
+webkit6 = { version = "0.6", features = ["v2_42"] }        → C2
+[[test]] name = "webkit_graphical" harness = false          → C2
+[[test]] name = "chromium_graphical" harness = false        → C3   (must not precede the file)
+[dev-dependencies] gtk / adw / glib / webkit6               → C2
```

Ordering constraint (VERIFIED from Cargo semantics): a declared `[[test]]` target whose
file is absent makes `cargo test --all-targets` fail with "can't find
`chromium_graphical` test". Hence the Chromium stanza cannot be in C2. Because the added
block is contiguous, staging requires `git add -p` with an `e` (edit) or `git apply
--cached` of a hand-split patch; it is four independent lines of TOML and safe.

`Cargo.lock` contains only the WebKit dependency graph (`webkit6`, `webkit6-sys`,
`javascriptcore6`, `javascriptcore6-sys`, `soup3`, `soup3-sys`), matching 2B.2's claim and
2B.3's "no dependency was added" statement. It goes to C2 whole.

### 5.6 `src/lib.rs` — four independent additions

```text
+ crate-level doc paragraph mentioning both engines                → C3 (needs both)
+pub mod chromium;                                                → C3
+pub mod profiles;                                                → C1
+pub mod webkit;                                                  → C2
```

Each line is independently compilable once its module exists. At C1 the module list is
`application, config, core, database, error, logging, models, profiles, ui`; at C2 add
`webkit`; at C3 add `chromium` and the doc paragraph. Staging is line-level.

### 5.7 Dependency graph of the proposed commits

```text
C0  2A report            (independent)
C1  2B.1 + 2B.1.1        (independent of engines)
C2  2B.2                 requires C1  (profiles, ProfileStore, schema v3)
C3  2B.3 + 2B.3.1        requires C2  (app_window's dialog call, validate_web_url)
C4  docs                 requires C3  (describes the final state)
C5  2B.4 + M0-A          independent of all; placed last
```

Nothing depends on C4 or C5. C1 is a hard prerequisite of C2 and C3; C2 is a hard
prerequisite of C3 because `app_window.rs` (C2) is the file C3's dashboard opens and
because `dialogs::confirm_delete` is defined in C2.

### 5.8 Report inaccuracies discovered while mapping

These matter because the commit messages will cite the reports:

1. **2B.2's "Files changed" omits `src/application.rs`** although `tests/webkit_graphical.rs`
   (written during 2B.2) calls a function that is private at HEAD. INFERRED: either the
   report is incomplete or the visibility change was made during 2B.3 for the second
   graphical suite. Either way C2 must include the visibility line.
2. **2B.3's "Files changed" omits `nexus/README.md`, `nexus/docs/ARCHITECTURE.md`,
   `nexus/docs/LIFECYCLE.md` and `docs/STATUS.md`**, all of which now describe 2B.3 and
   whose mtimes fall inside the 2B.3 window. INFERRED from content + mtime; harmless,
   because C4 commits them.
3. 2B.3's statement "`Cargo.lock` is unchanged by this phase" is **VERIFIED** correct.

---

## 6. Proposed commit sequence

Every commit below is a proposal. Nothing was staged or created. Titles follow the existing
history style (imperative, `type: subject`, no scope prefix beyond an optional noun).

### C0 — Phase 2A research report

* **Title:** `docs(research): add the Phase 2A runtime architecture report`
* **Files (1):** `nexus/research/phase-2a/PHASE2A_ARCHITECTURE_REPORT.md`
* **Hunks:** none.
* **Phase:** 2A.
* **Depends on:** nothing.
* **Why the boundary is safe:** documentation only; zero build impact; removes the oldest
  untracked artefact and makes `docs/STATUS.md`'s Phase 2A entry truthful before C4.
* **Gate:** `git status --short` no longer lists `phase-2a/`; `cargo test --locked` equals
  the HEAD (Phase 1) baseline documented in `README.md` at HEAD (21 integration tests plus
  unit tests). No code changed, so no new expectation.
* **Builds independently:** yes (it is HEAD plus one Markdown file).

### C1 — profile/schema foundation (2B.1 + 2B.1.1)

* **Title:** `feat(db): enforce profile ownership with schema v2 and v3`
* **Files (15):**
  * `nexus/data/migrations/002_profile_integrity.sql` (new)
  * `nexus/data/migrations/003_profile_uniqueness.sql` (new)
  * `nexus/src/database/migrations.rs`
  * `nexus/src/profiles.rs` (new)
  * `nexus/src/core/app_registry.rs`
  * `nexus/src/core/lifecycle.rs`
  * `nexus/src/error.rs`
  * `nexus/src/models/profile.rs`
  * `nexus/src/lib.rs` — **partial:** `+pub mod profiles;` only
  * `nexus/tests/database_tests.rs`
  * `nexus/tests/lifecycle_tests.rs`
  * `nexus/tests/profile_tests.rs` (new)
  * `nexus/tests/registry_tests.rs`
  * `nexus/research/phase-2b.1/PHASE2B_1_REPORT.md` (new)
  * `nexus/research/phase-2b.1.1/PHASE2B_1_1_REPORT.md` (new)
* **Hunk separation:** one — in `src/lib.rs`, stage only the `pub mod profiles;` line. The
  crate-doc block, `pub mod webkit;` and `pub mod chromium;` stay unstaged.
* **Phase:** 2B.1 + 2B.1.1 (grouped; §4.2).
* **Depends on:** C0 (not technically; sequentially).
* **Why the boundary is safe:** the set is closed under its own imports — `profiles.rs`,
  `app_registry.rs`, `models/profile.rs` reference no engine module; `Cargo.toml` is
  untouched; the two migrations and their tests land together so schema version and
  expectations agree.
* **Gate:**
  ```bash
  cargo build --locked
  cargo test  --locked          # expected 59 (22 unit + 37 integration)
  cargo clippy --locked --all-targets -- -D warnings   # if the toolchain ships clippy
  ```
* **Builds independently:** expected yes, **not verified** (§7).

### C2 — WebKitGTK runtime (2B.2)

* **Title:** `feat(webkit): embed WebKitGTK 6 with a persistent per-application profile`
* **Files (11):**
  * `nexus/src/webkit.rs` (new)
  * `nexus/src/models/app.rs`
  * `nexus/src/ui/app_window.rs` (final content — also carries 2B.3's delete wiring)
  * `nexus/src/ui/dialogs.rs` (final content — shared `confirm_delete`)
  * `nexus/src/application.rs` — **partial:** `pub fn build` + doc comment only
  * `nexus/src/lib.rs` — **partial:** `+pub mod webkit;`
  * `nexus/Cargo.toml` — **partial:** `webkit6` dep, `[[test]] webkit_graphical`,
    `[dev-dependencies]`
  * `nexus/Cargo.lock`
  * `nexus/tests/webkit_tests.rs` (new)
  * `nexus/tests/webkit_graphical.rs` (new)
  * `nexus/research/phase-2b.2/PHASE2B_2_REPORT.md` (new)
* **Hunk separation:** three.
  1. `src/application.rs`: stage the doc comment + `pub fn build`; leave the `ChromiumHost`
     import/field/`attach`/`report_problem` unstaged, and keep HEAD's
     `Ok(Rc::new(Self { … }))` body.
  2. `src/lib.rs`: stage only `+pub mod webkit;`.
  3. `Cargo.toml`: stage everything except the `[[test]] chromium_graphical` stanza.
* **Phase:** 2B.2, with two disclosed 2B.3 artefacts (`app_window.rs` delete wiring,
  `dialogs.rs::confirm_delete`) because no intermediate version exists (§5.1). The commit
  body must say this.
* **Depends on:** C1 (hard).
* **Why the boundary is safe:** `app_window.rs` calls `dialogs::confirm_delete`, which is
  in the same commit; `webkit_graphical.rs` calls `AppContext::build`, made public in the
  same commit; the declared test target has its file.
* **Gate:**
  ```bash
  cargo build --locked
  cargo test  --locked          # expected 72 (27 unit + 45 integration)
  # graphical, optional and display-dependent:
  DISPLAY=:98 GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1 \
    cargo test --test webkit_graphical --locked -- --ignored --test-threads=1
  ```
* **Builds independently:** expected yes, **not verified**.

### C3 — external Chromium runtime (2B.3 + 2B.3.1)

* **Title:** `feat(chromium): run Chrome and Brave as attributed external runtimes`
* **Files (25):**
  * `nexus/src/chromium/mod.rs`, `discovery.rs`, `exec.rs`, `process.rs`, `profile.rs`,
    `x11.rs` (new)
  * `nexus/src/ui/launch.rs` (new)
  * `nexus/src/ui/mod.rs`
  * `nexus/src/ui/dashboard.rs`
  * `nexus/src/ui/components/app_list.rs`
  * `nexus/src/application.rs` — **partial:** `ChromiumHost` import/field/`new`/`attach`,
    `report_problem`
  * `nexus/src/lib.rs` — **partial:** `+pub mod chromium;` and the crate-doc paragraph
  * `nexus/Cargo.toml` — **partial:** `+[[test]] chromium_graphical`
  * `nexus/tests/chromium_tests.rs` (new)
  * `nexus/tests/chromium_graphical.rs` (new; 2B.3 + 2B.3.1)
  * `nexus/research/phase-2b.3/PHASE2B_3_REPORT.md` (new)
  * `nexus/research/phase-2b.3/scripts/measure_chromium.py` (new)
  * `nexus/research/phase-2b.3/raw/*.json` (8 new evidence files)
* **Hunk separation:** two — `application.rs` (remaining hunks) and `lib.rs` (module + doc).
  `Cargo.toml`'s remaining line is whole-file at this point.
* **Phase:** 2B.3 + 2B.3.1 (grouped; §4.5). The commit body must record that Addendum A's
  lifecycle correction is included, since it cannot be a separate diff.
* **Depends on:** C2 (hard) — dashboard opens through `ui::launch`, which calls
  `app_window::build`; `dialogs::confirm_delete` must already exist.
* **Why the boundary is safe:** every module it declares exists in this commit; the
  declared graphical target has its file; no documentation is required for either to
  build.
* **Gate:**
  ```bash
  cargo build --locked
  cargo test  --locked          # expected 117 (64 unit + 53 integration)
  # graphical, optional and display-dependent:
  DISPLAY=:98 cargo test --test chromium_graphical --locked -- --ignored --test-threads=1
  ```
* **Builds independently:** expected yes, **not verified**.

### C4 — documentation of Phase 2B

* **Title:** `docs: document the WebKit and Chromium runtimes`
* **Files (5):** `nexus/README.md`, `nexus/docs/ARCHITECTURE.md`,
  `nexus/docs/DATABASE.md`, `nexus/docs/LIFECYCLE.md`, `docs/STATUS.md`
* **Hunks:** none.
* **Phase:** cumulative 2B.1 → 2B.3.1 (§5.3).
* **Depends on:** C3 (describes its final state).
* **Why the boundary is safe:** Markdown only; no build impact. Grouping is forced: the
  same paragraphs mix phases.
* **Gate:** `cargo test --locked` still 117 (sanity: no source touched);
  `cargo fmt --check` unaffected.

### C5 — Phase 2B.4 and M0-A reports

* **Title:** `docs(research): audit the lifecycle and record the M0 checkpoint plan`
* **Files (2):** `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md`,
  `nexus/research/phase-2b.4/M0_A_CHECKPOINT_AUDIT.md`
* **Hunks:** none.
* **Phase:** 2B.4 / M0-A.
* **Depends on:** C0–C4 only for narrative accuracy (the audit cites uncommitted defects
  that C1–C4 record; committing the audit before the code would describe files that are
  not in the tree). **Recommend last.**
* **Gate:** `git status --short` empty.
* **After C5 the working tree is clean** except ignored paths (`target/`, `docs/MEMORY.md`,
  agent files).

### 6.1 Is a clean phase-by-phase sequence possible?

**No.** Three independent reasons, each with a different remedy:

| Obstacle | Remedy chosen |
|---|---|
| 2B.1 and 2B.1.1 share schema/test state | group into C1 |
| 2B.3 and 2B.3.1 share untracked files | group into C3 |
| 2B.2/2B.3 share `app_window.rs` + `dialogs.rs` content | group into C2 (disclosed) |
| docs mix all phases | one docs commit C4 |
| `lib.rs`, `Cargo.toml`, `application.rs` mix phases | hunk-level staging (safe: independent lines) |

The sequence preserves the *historical implementation order* (2A → schema → WebKit →
Chromium → docs) and only merges boundaries that no longer exist as files.

---

## 7. Per-checkpoint build/test expectations

### 7.1 How the numbers were computed

From the actual test inventory, not from memory. `#[test]` counts in `src/`:

| Module | Tests | Introduced by |
|---|---|---|
| `profiles.rs` | 11 | C1 |
| `models/app.rs` | 4 | HEAD |
| `core/lifecycle.rs` | 4 | HEAD |
| `config/settings.rs` | 3 | HEAD |
| `webkit.rs` | 5 | C2 |
| `chromium/{process,discovery,x11,mod,profile,exec}.rs` | 9+9+6+6+4+3 = 37 | C3 |
| **total lib** | **64** | matches the audit's recorded 64 |

Integration tests: `database_tests` 17, `lifecycle_tests` 8, `profile_tests` 5,
`registry_tests` 7, `webkit_tests` 8, `chromium_tests` 8 — **53**, matching the audit's
recorded 53. (The files contain more `fn`/attribute lines; the numbers here are the counts
the suite reported, which the audit recorded as 117 = 64 + 53.)

### 7.2 Expectations

| Checkpoint | lib unit | integration | total headless | webkit_graphical | chromium_graphical |
|---|---|---|---|---|---|
| C0 (2A) | Phase 1 baseline | 21 (documented at HEAD) | HEAD baseline | not present | not present |
| C1 | 22 | 37 | **59** | not present | not present |
| C2 | 27 | 45 | **72** | 8 tests, `#[ignore]`, needs display | not present |
| C3 | 64 | 53 | **117** | 8 | 10 |
| C4 | 64 | 53 | **117** | 8 | 10 |
| C5 | 64 | 53 | **117** | 8 | 10 |

### 7.3 Were any checkpoints built?

**No, and no checkpoint is claimed to be verified.** This task is inspection-only: creating
C1–C4 requires commits, and building them from the dirty tree is not the same tree. The
per-checkpoint figures are *derived* from the module closure (§5.7) and the test inventory
(§7.1). Two concrete hazards the commit author must expect:

1. **The live working tree is not a checkpoint.** After creating C2, `chromium_graphical.rs`
   still exists untracked and `Cargo.toml` still holds its stanza, so a local
   `cargo test` in the same directory is not testing C2. Validate each checkpoint on a
   clean checkout (`git worktree add /tmp/nexus-c2 <sha>` or `git clone`), or defer all
   gates until C5 when the tree is clean.
2. **`cargo test --locked` requires no lockfile change.** C2 changes `Cargo.lock`; C1,
   C3–C5 do not. `--offline` may be needed because the audit recorded no network.

The 117-test result for the final tree was observed in the previous phase and recorded in
the audit and the 2B.3 addendum; it was **not** re-run here, by instruction (documentation-
only correction).

---

## 8. Risks and unresolved questions

### R-1 — Intermediate checkpoints are unverified

The sequence is statically closed, but no intermediate commit was built (not authorized).
*Mitigation:* run the gate in §7.2 at each commit on a clean worktree; if C1 or C2 fails,
the failure is local to that commit and the later ones are unaffected.

### R-2 — C2 carries 2B.3 code

`app_window.rs` and `dialogs.rs` are 2B.3 artefacts inside the 2B.2 commit. A bisect that
blames C2 for a delete-dialog bug is slightly misled.
*Mitigation:* commit body states it explicitly; the alternative (B in §5.1) is worse.

### R-3 — Hunk-splitting risk

Four files (`lib.rs`, `Cargo.toml`, `application.rs`, plus `Cargo.toml` again in C3) need
partial staging. An over-broad `git add` would put `pub mod chromium;` into C1 and break the
build.
*Mitigation:* stage file-by-file with `git add -p`, then `git diff --cached` before each
commit to confirm the staged set; the required staged lines are enumerated in §6.

### R-4 — `docs/MEMORY.md` is phase work but ignored

`.gitignore` ignores it, and reports describe it as modified durable findings.
*Mitigation:* decide explicitly. Either (a) leave it local (current state; nothing is lost
from the repository because the phase reports carry the same findings), or (b) untrack the
ignore rule and commit it — a `.gitignore` change, outside M0-A's authorization. Do not use
`git add -f` casually: it would make an ignored file tracked, contradicting the ignore
comment's own rationale.

### R-5 — `docs/STATUS.md` claims "Nothing is mid-change"

`docs/STATUS.md:101-103` says the tree is uncommitted by phase rule and Phase 2B.3.1
awaits review. After C4 that sentence becomes false.
*Mitigation:* C4 should also correct the status paragraph (it is the same file); if a
strict no-content-change rule applies, add a follow-up commit instead.

### R-6 — 2B.1.1's remaining limitation is latent

The 2B.1.1 report records that `UPDATE applications SET profile_id = …` is not forbidden by
the schema. `update_app` is the only writer and preserves ownership, so the hole is
unreachable today. It is unrelated to the commit sequence but should not be lost.
*Mitigation:* already documented in the 2B.1.1 report and the audit (R7); no action in M0.

### R-7 — Unresolved question: should C0 exist at all?

The 2A report is not part of 2B. If the repository's convention is one commit per phase
including research, C0 is right. If research reports are meant to ride with the first code
commit of the following phase, fold C0 into C1.
*Recommendation:* keep C0 separate — 2A completed before 2B.1 and `docs/STATUS.md` lists it
as its own phase.

### R-8 — Raw evidence is only useful with its report

The eight JSON samples and the measurement script must not be separated from the 2B.3
report. Committing them in C3 (as proposed) keeps the claim and its evidence in one commit.

---

## 9. §8 contract clarification summary

The audit's §8 was internally inconsistent: §8.3 said `request` may write only
`Launching`/`Recovering` and `observe` the other six states, while §8.4's request table
recorded `Active`, `Idle`, `Unloading`, `Unloaded`, `Crashed` and `Error`.

**Resolution now in the audit as §8.13** (original text retained, marked superseded):

1. **Ownership is by layer, not by operation name.** `decide` (pure) → `commit_plan`
   (single writer) → adapter action → observation (token check, then the same
   decide/commit path). The trigger selects which evidence row is evaluated; it confers no
   write rights. The coordinator owns all lifecycle persistence.
2. **`Plan` has three shapes with explicit payloads.** `Nothing` (no write, no token, no
   action, no problem); `Act { transitions, action }` (transitions committed, action
   permitted — `Action::None` is legal); `Refused { transitions, track, problem }`
   (**never** starts a runtime, but may carry already-committed transitions and a token for
   tracking). A refusal with empty transitions is the strict non-mutating case. An invalid
   step is `Err(InvalidTransition)` with zero writes — never a `Refused`.
3. **`Problem` is an operational failure**, user-visible and logged, never a lifecycle
   state and never stored in `lifecycle_events`.
4. **One serialized writer.** `AppRegistry::commit_plan` opens
   `transaction_with_behavior(TransactionBehavior::Immediate)` — taking the write lock
   **before** reading the current state — validates the whole simulated chain, inserts
   every event plus the `updated_at` touch, and commits. Any invalid step rolls back with
   nothing written. `AppRegistry::transition` is reimplemented as a one-step plan, so the
   fix covers every path. This closes R2, which a deferred transaction plus a read inside
   it would not (WAL's upgrade failure is `SQLITE_BUSY_SNAPSHOT`, which the 5 s busy
   timeout does not wait out).
5. **Deterministic concurrency proof** using two `AppRegistry` values over two file-backed
   connections: a stale plan is rejected with `InvalidTransition` and writes nothing, and a
   held `BEGIN IMMEDIATE` makes a second writer's short-timeout attempt fail as busy with
   no partial write. No new dependency, thread, or retry loop is introduced.
6. **Startup reconciliation is an ordinary plan producer** (`Trigger::Reconcile`): read-only
   probes first, decisions fixed before writing, the same `commit_plan`, no spawn ever, a
   live Chromium runtime `Track`ed with a fresh token, a windowless one recorded as `Idle`,
   missing evidence writing nothing, WebKit rows untouched.
7. **Engine differences unchanged**: WebKit rebuilds an embedded runtime; Chromium adopts or
   spawns only after absence is established; `Idle` windowless is neither duplicated nor
   killed; tokens reject stale observations; GTK objects stay on the GLib context; no Tokio;
   no deep runtime trait; no new states or removed edges.

The corresponding test additions are listed in the audit's §8.13.9, and §9.1.2 and §10's M2
row were adjusted so the plan-shaped tests and the persistence step agree with the new
contract.

---

## 10. Scope compliance

### 10.1 Files changed by this task

Two files, both authorized:

| Action | Path |
|---|---|
| created | `nexus/research/phase-2b.4/M0_A_CHECKPOINT_AUDIT.md` |
| modified | `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md` (only §8 notice, §8.13, §9.1.2, §10 M2 row; no original finding altered) |

No source, test, migration, dependency, UI, configuration or earlier report was touched.
The edits to the audit were additive except for two label edits explicitly required for
consistency (§9.1.2 wording, §10 M2 gate), both marked as M0-A revisions. The audit's
findings, scenario traces, line references, defect list and verdict are untouched.

### 10.2 Verification

```bash
$ git rev-parse HEAD
44482a0db8d44de06b00e6c7c1132705542d121b      # unchanged

$ git branch --show-current
feat/phase-1-foundation                        # unchanged

$ git diff --cached --stat
(empty)                                        # nothing staged

$ git status --porcelain | wc -l
40                                             # unchanged (23 M + 17 ??)

$ find . -newermt '2026-12-10 15:31' -type f -not -path './target/*' | sort
./research/phase-2b.4/M0_A_CHECKPOINT_AUDIT.md
./research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md
```

The `find` result is the load-bearing check for "only the reports changed": every other
file in the tree has an mtime before the prior audit's own write, so no source or test file
was modified during this task.

One point needs stating precisely, because it differs from the naive expectation:
`git diff --name-only` does **not** list the architecture audit. Both reports live in
`nexus/research/phase-2b.4/`, which has never been tracked, so they are untracked files,
not modifications to a tracked file. `git diff --name-only | wc -l` is therefore **23** —
the identical set of pre-existing modifications measured in §2.2 — and `git status
--short` still lists the same 17 untracked entries. There is no tracked file whose content
changed in this task, which is a stronger result than "only the audit changed".

### 10.3 Markdown structural check

No Markdown linter is installed (`markdownlint`, `markdownlint-cli2`, `mdformat`, `pandoc`
all absent; no `node_modules`). Nothing was installed. A structural check was run with
`python3` (already present) instead, skipping fenced code so that the `#` shell comments
inside contract examples are not mistaken for headings:

| Check | Audit report | This report |
|---|---|---|
| fenced-code lines, even | 30 (even) | 22 (even) |
| heading-nesting jumps | none | none |
| tables with inconsistent pipe counts | none | none |
| leftover completion markers | none | none |

Both reports are structurally valid; no repair was needed.

### 10.4 What was deliberately not done

* No `cargo test` run: this is a documentation-only correction and the instruction forbids
  re-running the suite for it. The 117-test figure is quoted from prior recorded evidence,
  not re-measured.
* No graphical test run (`#[ignore]`, intrusive, display-dependent).
* No staging, commit, amend, reset, rebase, stash, clean, checkout or push.
* No package installation, no `.gitignore` change, no worktree creation.

---

## 11. Final recommendation

**READY FOR COMMIT AUTHORIZATION.**

The working tree is coherent, complete and mapped: every pending path belongs to a
completed phase, no file is unattributable, and nothing outside the two audit reports was
touched. The proposed six-commit sequence preserves the implementation order, merges only
boundaries that do not exist as files, and keeps each checkpoint's module closure intact.

Before executing it, the author must accept four things:

1. **C1 groups 2B.1 with 2B.1.1, and C3 groups 2B.3 with 2B.3.1**, because their shared
   files have no intermediate state. The commit bodies must say so.
2. **C2 contains two 2B.3 files** (`app_window.rs`'s delete wiring and
   `dialogs.rs::confirm_delete`) because `app_window.rs` calls that function. Disclose it.
3. **Four files need hunk-level staging** (`lib.rs` ×3, `Cargo.toml` ×2, `application.rs`
   ×2). Review `git diff --cached` before each commit.
4. **No checkpoint here has been built.** Run the §7.2 gates on clean checkouts of each
   commit, or after C5 when the tree is genuinely clean; the live directory is never a
   checkpoint between C1 and C4.

The audit's §8 is now internally consistent: one planner, one persistence owner, one
serialized writer, explicit `Nothing`/`Act`/`Refused` semantics, a concrete two-connection
concurrency proof, and startup reconciliation as an ordinary plan producer. No historical
finding, scenario trace, line reference or verdict was altered — only annotated and
superseded where it contradicted itself.

Authorization to commit is the remaining gate. Nothing has been staged or committed.
