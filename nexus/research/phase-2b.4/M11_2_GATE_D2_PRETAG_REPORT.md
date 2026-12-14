# NEXUS M11.2 Gate D2 — Pre-Tag Report

Date: 2026-12-14
Repository: `Kaderraji/NEXUS` (local checkout)
Branch: `feat/phase-1-foundation`
Verdict: **D2A PASS. D2B proposal ready. No tag created.**

Proposed tag: **`v0.1.0-5`**, annotated, unsigned, target as originally proposed
**`0e395f1fec65ea4d3b78d0fbfea2100458fe371b`**. Awaiting explicit approval.

> **Correction, Gate D2.2.** This report records the D2 investigation as it was
> made. Two of its statements were overtaken by later work, and both are marked
> below instead of being deleted:
>
> - Disclosure 2 of section B.7 said the source-version prefix rule was not
>   enforced. That was true during D2. Gate D2.1 implemented the rule in both
>   entry points; see `M11_2_GATE_D2_1_VERSION_ENFORCEMENT_REPORT.md`.
> - The tag target in sections D and F, `0e395f1`, is superseded. That commit
>   cannot contain the D2.1 enforcement, because history is not rewritten. The
>   final target is reconciled in `M11_2_GATE_D2_2_FINAL_PRETAG_REPORT.md`.
>
> The version and tag proposal is unchanged: `0.1.0-5` and `v0.1.0-5`. `0.1.0-5`
> satisfies the new rule.

---

## A. D2A commit evidence

### Preflight

| Check | Expected | Observed | Result |
|---|---|---|---|
| Repository root | local checkout of `Kaderraji/NEXUS` | same | PASS |
| Remote | `Kaderraji/NEXUS` | `origin https://github.com/Kaderraji/NEXUS.git` | PASS |
| Branch | `feat/phase-1-foundation` | same | PASS |
| HEAD | `0e395f1fec65ea4d3b78d0fbfea2100458fe371b` | identical | PASS |
| Parent | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` | identical | PASS |
| Staged | 0 | 0 | PASS |
| Unstaged diff | none | none | PASS |
| Untracked | D1 report only | `M11_2_GATE_D1_COMMIT_REPORT.md` only | PASS |
| `origin/main` | `db2ede1…` | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` | PASS |
| Tags | `v0.1.0-4` only | `v0.1.0-4` only | PASS |
| `v0.1.0-4` | `tag`, `316e2bfd…`, peels to `d3ec8b9` | identical | PASS |

No unexpected change existed. Nothing was repaired or discarded.

### Report accuracy review

The D1 report was compared against `git show HEAD` and the execution evidence.

| Claim in the report | Verified |
|---|---|
| Full D1 SHA `0e395f1fec65ea4d3b78d0fbfea2100458fe371b` | yes |
| Parent `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` | yes |
| Tree `b9bd3d45afb31fa8763749b5988f1c1ea44efb6a` | yes |
| 18 files, 5609 insertions, 34 deletions | yes |
| Execute bit on the two new test suites documented | yes, disclosure 1 |
| Gate A, B, C1 reports and `rust-toolchain.toml` explained | yes, disclosure 2 |
| No tag, push or release build claimed | yes, and re-verified below |
| Package and tag integrity evidence | yes, both re-measured |

### Documentation commit

| Field | Value |
|---|---|
| Full SHA | `e1ffe4771178c48513584bbfad2d1f882a40769e` |
| Short SHA | `e1ffe47` |
| Parent | `0e395f1fec65ea4d3b78d0fbfea2100458fe371b` |
| Message | `docs(research): record M11.2 Gate D1 execution` |
| Files | 1 changed, 211 insertions(+), 0 deletions |
| File list | `nexus/research/phase-2b.4/M11_2_GATE_D1_COMMIT_REPORT.md` (added, `100644`) |
| Content type | documentation only; no tool, source, dependency or metadata change |
| D1 commit amended | no |

### Post-commit state

| Check | Result |
|---|---|
| `git status --short` | empty |
| `git diff --cached --name-only` | empty |
| Index entries | 0 |
| `v0.1.0-4` type, object, target | `tag`, `316e2bfda5649213e7f5fb8acc3fb4181c1c9f99`, `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` — unchanged |
| New tags | none; `git tag -l` lists `v0.1.0-4` only |
| `origin/main` | `db2ede1…`, unchanged |
| Push | none |
| `git describe --tags` | `v0.1.0-4-4-ge1ffe47` |
| Reflog top three | `e1ffe47` docs commit, `0e395f1` D1 commit, `db2ede1` earlier commit — no amend, no tag entry |

The working tree is clean. The D1 commit and its report commit are the only two
commits added since the baseline.

---

## B. Version investigation

### B.1 Versions found in the repository

| Item | Value | Source |
|---|---|---|
| Source version (`Cargo.toml`) | `0.1.0` | `nexus/Cargo.toml:3` |
| Minimum Rust version | `1.92` | `nexus/Cargo.toml:5` |
| Pinned Rust toolchain | `1.93.1` | `nexus/rust-toolchain.toml` |
| Debian package name | `nexus-desktop` | `nexus/packaging/build-deb.sh` |
| Published candidate | `0.1.0-4` | tag `v0.1.0-4`, package on disk |
| `build-deb.sh` default version | **none** | `--version` is required (Gate C2, H1) |
| `build-release.sh` default version | **none** | `--version` is required (Gate C2, M4) |
| Committed `debian/changelog` | **does not exist** | changelog is generated at build time from `--version` and `SOURCE_DATE_EPOCH` |
| Committed `debian/control` | **does not exist** | generated at build time |

The repository has no committed changelog or control file to compare a version
against. Version identity enters only through `--version`, and the package
control is generated from it. The Debian version is therefore a build argument,
not a tracked file. Nothing was changed.

### B.2 Package history

| Version | Where | Source | Status |
|---|---|---|---|
| `0.1.0-1` | `nexus/target/deb/` | commit before `d3ec8b9` | local, superseded |
| `0.1.0-2` | `nexus/target/deb/` | earlier commit | local, superseded |
| `0.1.0-3` | `nexus/target/deb/` | earlier commit | local, superseded |
| `0.1.0-4` | `nexus/target/deb/` | `d3ec8b9`, tag `v0.1.0-4` | **published candidate**, immutable |
| `0.1.0-5` | `nexus/target/provenance/a/out/` | test mode, Gate B | local experiment, `release-candidate: no` |
| `0.1.0-6` | `nexus/target/provenance/c2/out/` | test mode, Gate C2 | local experiment, `release-candidate: no` |

The `-5` and `-6` packages were built in test mode. `nexus-provenance verify
--require-release` rejects both records. They were never published, never
tagged and never uploaded, and their provenance says so.

### B.3 The project's versioning policy

The policy is written in `nexus/research/phase-2b.4/M11_0_RELEASE_ENGINEERING_AUDIT.md`
§6.3. The rules that apply here:

1. **Upstream version** `X.Y.Z` changes when the source changes. `Cargo.toml` is
   the single source of truth, and the package version must start with it.
2. **Debian revision** `-N` changes only for packaging-only changes: control
   fields, desktop/metainfo/icon content, dependency line, **build script**, or
   a rebuild of identical source. Reset to `-1` when the upstream version
   changes.
3. **Rebuild, no source change:** `0.1.0-4 → 0.1.0-5`. Never reuse `-4`.
8. **Never publish two different files under one version.**

§6.4 names the situation directly:

| Situation | Version |
|---|---|
| Next packaging-only fix (metadata, dependency line) | `0.1.0-5` |
| First public release, if the current candidate is accepted | `0.1.0-4` only if the source at the release tag is exactly the source built for it. Otherwise rebuild as `0.1.0-5` |

The `0.1.0-4` package was built before its tag existed from a tree equal to
`d3ec8b9`. Gate A found that the tag postdates the build and that no
contemporaneous record exists, so the "exactly the source at the release tag"
condition is not evidenced. The rebuild branch applies.

### B.4 The three version layers

| Layer | This project | Where it lives |
|---|---|---|
| Source version | `0.1.0` | `nexus/Cargo.toml` |
| Debian version (upstream + revision) | `0.1.0-N` | build argument `--version` |
| Release-candidate tag | `v0.1.0-N` | Git annotated tag, `v` + Debian version |

The existing tag `v0.1.0-4` confirms the naming rule: `v` plus the Debian
version, no extra suffix. Tag message style: first line
`NEXUS <version> - release candidate source baseline`, then the package name,
its SHA-256 and the source commit.

### B.5 Recommendation

**Version `0.1.0-5`, tag `v0.1.0-5`.**

| Reason | Evidence |
|---|---|
| The upstream source did not change since `0.1.0-4` | `git diff d3ec8b9 0e395f1 -- nexus/src nexus/Cargo.toml nexus/Cargo.lock` is empty (checked below) |
| The change is packaging and tooling only | `0e395f1` touches `nexus/packaging/**`, `Makefile`, docs and the toolchain pin; no runtime file |
| Policy rule 2 and rule 3 give exactly this case | "build script" is a revision-level change; "rebuild, no source change: `0.1.0-4 → 0.1.0-5`" |
| The next revision is not used by any tag | local and remote tag lists contain `v0.1.0-4` only |
| `0.1.0-4` must not be rebuilt | `build-release.sh` refuses it by name; the package is immutable |
| Debian syntax is valid | matches the `build-release.sh` regex `^([0-9]+:)?[0-9][A-Za-z0-9.+~]*(-[A-Za-z0-9.+~]+)?$` |
| Ordering is correct | `dpkg --compare-versions 0.1.0-4 lt 0.1.0-5` succeeds |

The upstream version stays `0.1.0` because no behavior, dependency or UI file
changed. Bumping to `0.1.1` would make the upstream version lie about the
source, which policy rule 4 forbids.

Source-identity check, run against the real objects:

```text
$ git diff --stat d3ec8b9 0e395f1 -- nexus/src nexus/Cargo.toml nexus/Cargo.lock
(no output)

$ git diff --name-status d3ec8b9 0e395f1
M  Makefile
M  docs/STATUS.md
M  nexus/packaging/README.md
M  nexus/packaging/build-deb.sh
A  nexus/packaging/release/build-release.sh
A  nexus/packaging/release/nexus-provenance
A  nexus/packaging/release/test-build-release.sh
A  nexus/packaging/release/test-nexus-provenance.sh
A  nexus/packaging/test-build-deb.sh
A  nexus/research/phase-2b.4/M11_1_GATE_B_EXECUTION_REPORT.md
A  nexus/research/phase-2b.4/M11_1_PUBLICATION_FINAL_REPORT.md
A  nexus/research/phase-2b.4/M11_2_BUILD_PROVENANCE_FORMAT.md
A  nexus/research/phase-2b.4/M11_2_GATE_A_PROVENANCE_AUDIT.md
A  nexus/research/phase-2b.4/M11_2_GATE_B_EXECUTION_REPORT.md
A  nexus/research/phase-2b.4/M11_2_GATE_C1_IMPLEMENTATION_REVIEW.md
A  nexus/research/phase-2b.4/M11_2_GATE_C2_EXECUTION_REPORT.md
A  nexus/research/phase-2b.4/M11_2_GATE_C2_SECURITY_REVIEW.md
A  nexus/research/phase-2b.4/M11_2_GATE_C2_TEST_MATRIX.md
A  nexus/research/phase-2b.4/M11_2_REPRODUCIBILITY_RESULTS.md
A  nexus/rust-toolchain.toml
```

No `nexus/src` file, no `Cargo.toml` and no `Cargo.lock` changed between the
`0.1.0-4` source commit and the D1 commit. The change is packaging, tooling and
documentation only, which is exactly the revision-level case in policy rule 2.

### B.6 Alternatives considered

| Alternative | Why not recommended |
|---|---|
| `0.1.0-4` again | The package is immutable and the build script refuses it. It would publish two files under one version, against rule 8. |
| `0.1.1-1` | No upstream source change. Rule 4 reserves a patch bump for a behavior fix. |
| `0.1.0-6` | `-5` is the lowest free revision, and every project document that names the next build says `0.1.0-5` (README, reproducibility report, M11.0 policy). |
| `0.2.0~rc1-1` | No feature work exists that would justify a minor bump and a prerelease marker. |
| `0.1.0-7` | Skipping two revisions without a reason would break the "no silent skip" rule. |

### B.7 Disclosures

1. **The local test-mode `0.1.0-5` file is not the release candidate.** It was
   built in Gate B from a dirty tree, before the `Installed-Size` fix, and it
   carries `release-candidate: no`. The D3 build will produce a different file
   under the same version. Only one of the two is ever published, which rule 8
   permits, but the two must not be confused. The D3 artifact manifest must
   record the new hash, and the older local file should be treated as an
   experiment.
2. **The policy rule "the packaging script must refuse a version that does not
   start with `Cargo.toml`'s version" is not implemented.** Both
   `build-deb.sh` and `build-release.sh` validate Debian syntax only. A mismatch
   is caught today by a human, not by a gate. This is a real gap in the policy
   and is out of scope for D2; it does not block `0.1.0-5`, which does start
   with `0.1.0`.
   *Correction, Gate D2.2:* this was accurate at the time of writing. Gate D2.1
   closed the gap for both entry points: each reads the `[package]` version from
   `Cargo.toml` with the same fail-closed routine and refuses a Debian version
   that is not exactly `<source>-<revision>`, before any repository query, output
   path or build. The evidence is in
   `M11_2_GATE_D2_1_VERSION_ENFORCEMENT_REPORT.md`. The D2 recommendation for
   `0.1.0-5` did not depend on the gap and still stands.
3. **No version file was modified.** The version is a build argument.

---

## C. Tag availability

| Source | Method | Result |
|---|---|---|
| Local | `git tag -l`, `git for-each-ref` | `v0.1.0-4` only. No ref matches `v0.1.0-5`. |
| Remote | `git ls-remote --tags origin` | `refs/tags/v0.1.0-4` and its peeled commit only. No `v0.1.0-5`. |
| GitHub | `GET https://api.github.com/repos/Kaderraji/NEXUS/tags` → HTTP 200 | `['v0.1.0-4']` only. |

`v0.1.0-5` is free locally, on the remote and on GitHub.

Limitations: the GitHub list returns the first page of tags. The repository has
one tag, and the remote and the API agree, so the page limit does not hide a
conflict. The remote check used the configured `origin`; no other remote and no
fork was checked.

---

## D. Tag target

### Proposal

> **Superseded target.** The table below is the D2 proposal. Gate D2.1 then
> changed the release tooling, so `0e395f1` no longer holds the enforcement. The
> final target is in `M11_2_GATE_D2_2_FINAL_PRETAG_REPORT.md`.

| Field | Value |
|---|---|
| Tag name | `v0.1.0-5` |
| Tag type | annotated |
| Signed | no — no signing setup is authorized or present |
| Target SHA | `0e395f1fec65ea4d3b78d0fbfea2100458fe371b` (superseded, see above) |
| Target subject | `fix(packaging): harden release provenance and build verification` |
| Target parent | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` |
| Target tree | `b9bd3d45afb31fa8763749b5988f1c1ea44efb6a` |

### Why the D1 implementation commit, not the report commit

| Consideration | `0e395f1` (implementation) | `e1ffe47` (D1 report) |
|---|---|---|
| Matches the `v0.1.0-4` convention | yes — that tag also points at the release tree, with report commits as children | no — that tag skips the report commit that existed before it |
| The tagged tree is exactly what D3 builds and records | yes | yes, plus one unrelated report file |
| Contains the complete Gate C2 implementation | yes: all five tools, the toolchain pin and the three suites | yes, same tree plus the report |
| Contains the release documentation that matters to a build | `M11_2_BUILD_PROVENANCE_FORMAT.md`, `M11_2_REPRODUCIBILITY_RESULTS.md`, Gate A, B, C1, C2 reports, `nexus/packaging/README.md` | the same plus the D1 report |
| SHA known now and immutable | yes | yes |
| Future `git describe` | `v0.1.0-5-N-g…` on later doc commits | same |

Recommendation: **`0e395f1`**. It is the tree that the release build will use,
and it repeats the convention already set by `v0.1.0-4`. The D1 report is a
record about the commit, not an input to it. Tagging the implementation commit
keeps the tag meaning "the source and tooling of this release".

Neither choice can put the D2 and D3 reports inside the tag, because those
reports are written after the tag. That is the same shape as `v0.1.0-4`, whose
tag also predates its final reports.

> **Correction, Gate D2.2.** This recommendation was overtaken. Gate D2.1 added
> the source-version enforcement to `build-deb.sh` and `build-release.sh` after
> `0e395f1`, so neither commit compared here contains the complete release
> state. The reconciled target is a later commit and is recorded in
> `M11_2_GATE_D2_2_FINAL_PRETAG_REPORT.md`. The reasoning above still explains
> why the tag must not point at a documentation-only commit in isolation: the
> target has to contain the tooling that Gate D3 runs.

### Target validation

| Check | Result |
|---|---|
| Reachable from the branch | `git merge-base --is-ancestor 0e395f1 HEAD` succeeds |
| Complete Gate C2 implementation present | `nexus-provenance`, `build-release.sh`, `nexus-release`, three test suites, `build-deb.sh`, `README.md`, `rust-toolchain.toml` all exist in the tree |
| No build state inside the tree | no `target/`, no `.deb`, no temporary file is tracked |
| Runtime source identical to `0.1.0-4` | `git diff d3ec8b9 0e395f1 -- nexus/src nexus/Cargo.toml nexus/Cargo.lock` is empty — see the check below |
| Clean worktree at tagging time | required; achieved by committing this report first (see below) |

### Process note for tag creation

The pretag report is a new untracked file. To keep the clean-tree rule at the
moment of tagging, the recommended order after approval is:

1. Commit this report as a documentation-only commit (child of `e1ffe47`).
2. Confirm `git status` is empty and the index is empty.
3. Create the annotated tag on `0e395f1` — not on the current `HEAD`.
   *Correction, Gate D2.2:* the reconciled target is a later commit that
   contains the D2.1 enforcement. See
   `M11_2_GATE_D2_2_FINAL_PRETAG_REPORT.md`.
4. Verify type, name, peel and that `v0.1.0-4` is unchanged.

This mirrors M11.1, where the tag also pointed at an earlier commit than the
newest documentation commit.

---

## E. Authorization boundary

Confirmed for this execution:

- No tag was created.
- No tag was moved, deleted or re-pointed.
- No tag was signed.
- No push occurred; `origin/main` is still `db2ede1…`.
- No release-mode build ran. `build-release.sh` was not executed.
- No package was built, published or uploaded.
- No version file, `Cargo.toml`, changelog or package metadata was modified.
- No source or tooling file was modified.
- No commit was amended or rewritten. The two new commits have the expected
  parents.
- One documentation file was committed, as authorized: `e1ffe47`.
- No system package was installed.
- Repository visibility and settings were not touched.

Read-only commands used: `git rev-parse`, `git status`, `git diff`, `git log`,
`git reflog`, `git tag -l`, `git cat-file`, `git for-each-ref`, `git ls-tree`,
`git ls-remote`, `git describe`, `git merge-base`, `dpkg --compare-versions`,
and one unauthenticated GitHub API `GET`.

---

## F. Mandatory stop

No tag was created. The following awaits explicit approval of the exact name
and target:

| Item | Proposal |
|---|---|
| Version | `0.1.0-5` |
| Tag name | `v0.1.0-5` |
| Tag type | annotated, unsigned |
| Target SHA | `0e395f1fec65ea4d3b78d0fbfea2100458fe371b` — **superseded by Gate D2.1**; the final target is in `M11_2_GATE_D2_2_FINAL_PRETAG_REPORT.md` |
| Tag message | `NEXUS 0.1.0-5 - release candidate source baseline` plus the source commit and, after D3, the package name and SHA-256 |

Approval must name the tag and the target. A general instruction to continue is
not approval to create the tag.
