# NEXUS M11.1 — Gate B Execution Report

**Milestone:** M11.1 (public source baseline and publication preparation)
**Date:** 2026-12-13
**Gate:** **LOCAL SOURCE BASELINE READY**
**Repository:** `/home/derka/Documents/Proj/light`
**Remote:** `origin` = `https://github.com/Kaderraji/NEXUS.git` (private)
**Branch:** `feat/phase-1-foundation`

> **What this phase did.** It created the six approved local commits, ran the full
> local validation, and checked the artifact and tag plans. It did **not** create
> a tag, push, change visibility, build or sign a package, or rewrite history.
> Every remote operation below waits for explicit owner authorization.

---

## 1. Initial Git state

Measured at the start, before any change.

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged | 0 |
| Modified tracked | 25 |
| Untracked project files | 66 (3 data, 4 packaging, 3 new `nexus/src`, 56 research) |
| Ignored | root `target/`, `audit/` (not ignored at start), `nexus/target/`, `AGENTS.md`, `docs/MEMORY.md`, `freebuff-chat-*.md` |
| Tags | 0 |
| Stashes, notes | 0 |
| Local refs | 12 |
| Remote refs | `refs/heads/main` = `0c1e0e07b9472cba869a251eba7a71a7f1499594` |
| Visibility | private, default branch `main` |

The reported baseline is confirmed. `origin/main` is an ancestor of HEAD. The
remote did not change since the historical audit.

Artifact hashes at the start:

| Artifact | SHA-256 |
|---|---|
| `0.1.0-1` | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` |
| `0.1.0-2` | `c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc` |
| `0.1.0-3` | `aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062` |
| `0.1.0-4` | `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214` |

Release tool `nexus/packaging/release/nexus-release`: `adbedfc11786490932a310aa7956c9b2181801adbd9ea2c7a357626cf60ef6c3`.

## 2. `.gitignore` changes

Two rules were added, as authorized, in the final commit. No other pattern was
added.

```diff
 # Rust build output (never commit)
 nexus/target/
 nexus/research/phase-0.5/target/
+target/
+
+# Internal audit material (local only, never publish)
+/audit/
```

Verification with `git check-ignore -v`:

```
.gitignore:4:target/    target
.gitignore:4:target/    target/test-tmp
.gitignore:7:/audit/    audit
.gitignore:7:/audit/    audit/README.md
```

Neither directory is tracked: `git ls-files target` and `git ls-files audit` both
return 0. Neither directory appears in the tree of `main`, of
`feat/phase-1-foundation`, or of any earlier branch commit (`git log -- audit/`
on the three branches returns 0 commits). The `audit/` blobs exist only in the
local `refs/t3/*` checkpoint commits, which are not part of the push plan. The
contents of both directories were left untouched.

## 3. Historical disclosure decisions

The historical audit (`M11_1_1_HISTORICAL_EXPOSURE_AUDIT.md`) was re-read and
rechecked against the current tree:

| Decision | Status |
|---|---|
| Historical `AGENTS.md` and `docs/MEMORY.md` blobs stay public | owner approved; no rewrite was made |
| Historical `/home/derka` paths stay | unchanged, still present in research reports and `process.rs` |
| Maintainer email stays | `nexus/packaging/README.md` unchanged |
| Root `audit/` excluded | not tracked, now ignored, never in branch history |
| Root `target/` excluded | not tracked, now ignored |
| Existing history preserved | no amend, rebase, reset or rewrite |

I re-ran the pattern scan on the new commits (AWS, GitHub, Slack, Stripe, OpenAI,
private-key headers) and on the staged diffs. The only matches are the audit and
M11.1 reports that *document* the scan patterns (`ghp_`, `AKIA…`, `-----BEGIN`).
They are text labels, not keys. No new sensitive file appeared since the audit.

## 4. The six commits

All six have the exact file lists of
`M11_1_PUBLIC_REPOSITORY_EXECUTION_REPORT.md` §6. Each was staged by explicit
path, reviewed with `git diff --cached`, checked with `git diff --cached --check`,
then committed on `feat/phase-1-foundation`. No commit was amended or reordered.

| # | SHA | Message | Files |
|---|---|---|---|
| 1 | `7af9703c507049dee54d2162650c962263b53029` | `feat(runtime): complete the Phase 2B.4 runtime` | 16 modified + 3 added: 15 `nexus/src/**`, the 3 new `chromium/owner.rs`, `core/coordinator.rs`, `core/instance_lock.rs`, and `nexus/Cargo.toml` |
| 2 | `a9220c5929188c009079c8db733a39a958cb0474` | `test(runtime): cover the Phase 2B.4 lifecycle and persistence` | 4: `chromium_graphical.rs`, `database_tests.rs`, `registry_tests.rs`, `webkit_graphical.rs` |
| 3 | `4235316d6038302de5434c24e223249a0d6bdcd6` | `chore(packaging): add the Debian build and release tooling` | 7: `packaging/README.md`, `build-deb.sh`, `release/nexus-release`, `release/test-nexus-release.sh`, 2 desktop files, 1 icon |
| 4 | `1e78fcd7d20ee03f107a40ce3f2e9a0e2d145cde` | `docs: record the Phase 2B.4 state and contracts` | 4: `docs/STATUS.md`, `nexus/docs/ARCHITECTURE.md`, `DATABASE.md`, `LIFECYCLE.md` |
| 5 | `cdea37d74cc744146846f10fa524741149705a59` | `docs(research): record the M0-M11.1 milestone evidence` | 57: modified `PHASE2B_4_ARCHITECTURE_AUDIT.md` + 56 untracked `M*.md`, including `M11_1_1_HISTORICAL_EXPOSURE_AUDIT.md` |
| 6 | `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` | `chore: ignore test output and internal audit material` | 1: `.gitignore` |

Commit-message style follows the existing log (`feat(runtime):`, `chore:`, …).
The repository's `AGENTS.md` rule forbids signatures, so no commit carries an
attribution trailer. Author and committer are the configured
`Derkafirst <126201599+Kaderraji@users.noreply.github.com>`.

The plan listed 53 untracked reports in commit 5. The actual count is 56: the
three later reports are `M11_1_PUBLICATION_READINESS.md`,
`M11_1_PUBLIC_REPOSITORY_EXECUTION_REPORT.md` (both named in the plan) and
`M11_1_1_HISTORICAL_EXPOSURE_AUDIT.md` (created after it, and explicitly allowed
in §7 of this milestone's instructions). No other file was added or omitted.

## 5. Tests and validation

Run after the six commits, from a clean tree.

| Check | Command | Result |
|---|---|---|
| Locked check | `cargo check --locked` | exit 0 |
| Locked release build | `cargo build --release --locked` | exit 0 |
| Locked tests | `cargo test --locked` | exit 0 — 230 tests pass: 159 unit, 8 chromium, 27 database, 8 lifecycle, 5 profile, 15 registry, 8 webkit |
| Full gate | `make check` | exit 0; `fmt: SKIPPED` and `clippy: SKIPPED` (not installed), `lint: python and bash syntax OK` |
| AppStream | `appstreamcli validate --no-net nexus/data/desktop/io.github.kaderraji.Nexus.metainfo.xml` | exit 0, "Validation was successful: pedantic: 1" |
| Desktop entry | `desktop-file-validate nexus/data/desktop/io.github.kaderraji.Nexus.desktop` | exit 0, no output |
| Script syntax | `bash -n build-deb.sh`, `bash -n test-nexus-release.sh`, `python3 compile(nexus-release)` | all OK |

Honest limitations:

- `rustfmt` and `cargo-clippy` are **not installed**. No formatting or lint result
  is claimed.
- The graphical suites were **not executed**: `webkit_graphical` reports
  "37 graphical tests skipped" and `chromium_graphical` reports "27 graphical
  tests skipped" (they are `#[ignore]`d and need a display). No graphical result
  is claimed.
- The plan's "`bash -n` on both scripts" does not apply to `nexus-release`,
  because that file is Python (`#!/usr/bin/env python3`), not Bash. I checked it
  with Python's compiler instead. This is a correction of the check, not of the
  file.

## 6. Final clean-tree evidence

```
$ git status --porcelain
(empty)
$ git diff HEAD --
(empty)
$ git status --porcelain --ignored | grep -c '^!!'
... target/, audit/, nexus/target/, AGENTS.md, docs/MEMORY.md, freebuff-chat-*.md
```

`git diff HEAD --` is empty. The tree is clean after all builds and tests.
`target/` and `audit/` are ignored and untouched.

After this report is written, `git status` shows **one** untracked file: this
report. It cannot be committed before the commits it describes exist. It is the
expected output of the phase, not stray work.

## 7. Package hashes

Unchanged before and after Gate B:

| Artifact | SHA-256 (start = end) |
|---|---|
| `nexus-desktop_0.1.0-1_amd64.deb` | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` |
| `nexus-desktop_0.1.0-2_amd64.deb` | `c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc` |
| `nexus-desktop_0.1.0-3_amd64.deb` | `aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062` |
| `nexus-desktop_0.1.0-4_amd64.deb` | `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214` |

No package was built, rebuilt, modified or signed.

## 8. Release-tool and report preservation

| File | SHA-256 (start = end) |
|---|---|
| `nexus/packaging/release/nexus-release` | `adbedfc11786490932a310aa7956c9b2181801adbd9ea2c7a357626cf60ef6c3` |
| `M10_9_EXECUTION_REPORT.md` | `879a9a8a2aee2de73eef78fec6d8e6955287088754bd46ca3a8ba6c238f7f3db` |
| `M11_1_EXECUTION_REPORT.md` (historical signing report) | `5278cde5c3edd29c0d1c9a231d0c4c495f208a6bfebce258e4376d0c7e2759f9` |
| `M11_1_1_EXECUTION_REPORT.md` | `4086281ba57b1d22b7d46ac1d0bd17a8da2a6cb68f1fd5f2533bb63ac66ca956` |
| `M11_1_1_SECURITY_REVIEW.md` | `b0220b8bdef9b591e97cba74b790f0139299f6487c438a19882d1f429358b7a9` |

The six commits added the reports to the tree but did not change their bytes.
No historical report was overwritten.

## 9. Source-to-package traceability

The commit `d3ec8b9` tree still contains the exact source recorded in
`M10_9_EXECUTION_REPORT.md` §2 for the `0.1.0-4` build:

| File | M10.9 recorded | Current tree | Match |
|---|---|---|---|
| `nexus/src/core/coordinator.rs` | `51fddef7…d4cc43` | `51fddef71d6712d7c3a70cd3c18fb61af34e20c8c38935ddcf52292788d4cc43` | yes |
| `nexus/src/webkit.rs` | `4f03c3d3…54663a` | `4f03c3d3357d2e3dc02e223c4ef1916e0cd1c98fc84a6d11efc237e96b54663a` | yes |
| `nexus/src/ui/app_window.rs` | `953c1b14…3e8c5c` | `953c1b1427320a601efb8e5307fdda6a3e33def13b0707e3161f2923b53e8c5c` | yes |
| `nexus/tests/webkit_graphical.rs` | `861f3146…d9e3bf` | `861f31466bc14761a92b30b28b9f40510ab092825f4fef8e33fd238fb8d9e3bf` | yes |

The six commits changed no runtime source, so the package association still
holds. The built binary was rebuilt by the validation commands; the `.deb`
artifacts were not touched.

Limit, unchanged from Gate A: only four source files have recorded hashes, and
no reproducible-build comparison was done. A full per-file record would close
this gap in a later milestone. `0.1.0-4` remains accurate because no runtime
source changed.

## 10. Proposed tag

- **Name:** `v0.1.0-4`
- **Target SHA:** `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` (commit 6, the final reviewed source commit)
- **Type:** annotated
- **Exists now:** no, locally and remotely (`git tag -l 'v0.1.0-4'` is empty; `git ls-remote --tags origin` shows no tags)
- **Proposed annotation:**

```
NEXUS 0.1.0-4 — release candidate source baseline

Package: nexus-desktop_0.1.0-4_amd64.deb
SHA-256: 92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214
Source:  d3ec8b9ede75de99d5b8c69424f50cde223a57b6
```

The tag was **not** created. Command to create it after authorization:

```bash
git tag -a v0.1.0-4 d3ec8b9ede75de99d5b8c69424f50cde223a57b6 -m "NEXUS 0.1.0-4 — release candidate source baseline

Package: nexus-desktop_0.1.0-4_amd64.deb
SHA-256: 92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214
Source:  d3ec8b9ede75de99d5b8c69424f50cde223a57b6"
```

## 11. Remote `main` ancestry analysis

| Fact | Value |
|---|---|
| Remote `main` | `0c1e0e07b9472cba869a251eba7a71a7f1499594` (`git ls-remote origin`, rechecked today) |
| Local HEAD | `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` |
| `origin/main` ancestor of HEAD | yes (`git merge-base --is-ancestor` exit 0) |
| Commits ahead of `origin/main` | 23 (17 reviewed + 6 new) |
| Commits behind `origin/main` | 0 |
| Public history after the push | 31 commits (8 existing + 23) |
| Fast-forward possible | **yes** |
| Remote tags | none |
| Remote default branch | `main` |

No remote commit appeared since the historical audit. No force or mirror
operation is needed or permitted.

## 12. Exact proposed remote commands

These are prepared only. They were not run.

**1. Fast-forward `main` to the reviewed baseline**

```bash
git push origin feat/phase-1-foundation:main
```

Plain push, no `--force`, no `--mirror`. It updates only `refs/heads/main` and
fails if the remote moved. It does not send `refs/original/*` or `refs/t3/*`.

**2. Push the annotated release tag**

```bash
git push origin v0.1.0-4
```

**3. Change visibility to public**

```bash
gh repo edit Kaderraji/NEXUS --visibility public --accept-visibility-change-consequences
```

Run as `HOME=/home/derka gh …` on this host, because the authenticated account
lives under `/home/derka`.

No GitHub release is created. No artifact is uploaded. No package is signed.

## 13. Operations awaiting explicit authorization

1. Create the annotated tag `v0.1.0-4` on `d3ec8b9`.
2. Push `feat/phase-1-foundation` to `origin/main` (fast-forward).
3. Push the tag.
4. Change repository visibility to public.
5. Optional, separate decision: add the two new reports (`M11_1_GATE_B_EXECUTION_REPORT.md`
   and any later one) in a further commit.

Not authorized and not planned here: force-push, mirror push, history rewrite,
branch deletion, release creation, artifact upload, package rebuild or signing,
new keys or credentials.

## 14. Final Git state

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` |
| Commits created | 6 |
| Staged | 0 |
| Modified tracked | 0 |
| Untracked | 1 (this report) |
| Tags | 0 |
| Local refs | 12 (unchanged) |
| Remote refs | `refs/heads/main` only, unchanged |
| Visibility | private |
| `.deb` hashes | 4 of 4 unchanged |
| Release tool | unchanged |
| Historical reports | unchanged |

---

**Gate decision: LOCAL SOURCE BASELINE READY.**

All six approved commits exist with the reviewed file lists. The tree is clean.
Validation passes, with the recorded limitations (`rustfmt` and `clippy` absent;
54 graphical tests skipped for lack of a display). All four artifacts, the
release tool and the historical reports are unchanged. The `0.1.0-4` source
association still holds. The tag target and the exact fast-forward command are
established and prepared.

One untracked file remains by design: this report. Publication is not started.
