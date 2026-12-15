# NEXUS M11.2 Gate D1 — Commit Report

Date: 2026-12-14
Repository: `Kaderraji/NEXUS` at `/home/derka/Documents/Proj/light`
Branch: `feat/phase-1-foundation`
Verdict: **PASS — one commit created. No tag, no push, no release build.**

---

## 1. D0 preflight

| Check | Expected | Observed | Result |
|---|---|---|---|
| Repository root | `/home/derka/Documents/Proj/light` | same | PASS |
| Remote | `Kaderraji/NEXUS` | `origin https://github.com/Kaderraji/NEXUS.git` (fetch and push) | PASS |
| Branch | `feat/phase-1-foundation` | `feat/phase-1-foundation` | PASS |
| HEAD | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` | identical | PASS |
| `origin/main` | `db2ede1…` | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` | PASS |
| `v0.1.0-4` object | `316e2bfd…`, type `tag` | `316e2bfda5649213e7f5fb8acc3fb4181c1c9f99`, type `tag` | PASS |
| `v0.1.0-4` peeled | `d3ec8b9` | `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` | PASS |
| Tag list | only `v0.1.0-4` | only `v0.1.0-4` | PASS |
| `0.1.0-4` package | `92a4b9ee…a354214` | `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214`, 981196 bytes | PASS |
| `nexus-release` | unchanged | blob `6618a9bd…` in HEAD and worktree; SHA-256 `adbedfc11786490932a310aa7956c9b2181801adbd9ea2c7a357626cf60ef6c3`; no diff | PASS |
| Staged entries | 0 | 0 | PASS |
| Worktree entries | Gate C2 scope only | 4 modified, 14 untracked, all `nexus/packaging/**`, `nexus/research/phase-2b.4/**`, `Makefile`, `docs/STATUS.md`, `nexus/rust-toolchain.toml` | PASS |
| Runtime code changed | none | `git status` on `nexus/src`, `Cargo.toml`, `Cargo.lock`, `build.rs` empty | PASS |

Baseline matched the expectations exactly. No repair was needed.

### Preflight worktree

```text
 M Makefile
 M docs/STATUS.md
 M nexus/packaging/README.md
 M nexus/packaging/build-deb.sh
?? nexus/packaging/release/build-release.sh
?? nexus/packaging/release/nexus-provenance
?? nexus/packaging/release/test-build-release.sh
?? nexus/packaging/release/test-nexus-provenance.sh
?? nexus/packaging/test-build-deb.sh
?? nexus/research/phase-2b.4/M11_2_BUILD_PROVENANCE_FORMAT.md
?? nexus/research/phase-2b.4/M11_2_GATE_A_PROVENANCE_AUDIT.md
?? nexus/research/phase-2b.4/M11_2_GATE_B_EXECUTION_REPORT.md
?? nexus/research/phase-2b.4/M11_2_GATE_C1_IMPLEMENTATION_REVIEW.md
?? nexus/research/phase-2b.4/M11_2_GATE_C2_EXECUTION_REPORT.md
?? nexus/research/phase-2b.4/M11_2_GATE_C2_SECURITY_REVIEW.md
?? nexus/research/phase-2b.4/M11_2_GATE_C2_TEST_MATRIX.md
?? nexus/research/phase-2b.4/M11_2_REPRODUCIBILITY_RESULTS.md
?? nexus/rust-toolchain.toml
```

Every entry is M11.2 release-engineering material. No `target/`, no `.deb`, no
temporary output and no build directory is tracked or stageable; the release
artifacts under `nexus/target/` are ignored.

---

## 2. Diff review before staging

| Review item | Result |
|---|---|
| Untracked content contains a `.deb`, binary or generated artifact | No. The five new files are four shell tools and one documentation set. |
| Secrets, private keys, credentials | No. The only matches for signing terms are the pre-existing empty-passphrase throwaway keys in `test-nexus-release.sh`, which this commit does not touch. |
| Machine-specific paths (`/home/derka`, Cargo home, checkout path) | No match in any staged file. |
| Existing reports rewritten | No. `git diff` covers `Makefile`, `docs/STATUS.md`, `nexus/packaging/README.md`, `nexus/packaging/build-deb.sh` only; all changes are additions plus the `Makefile` rule swap. `docs/STATUS.md` appends M11.1, Gate A, Gate B, Gate C1 and Gate C2 entries and restates "In progress" and "Next steps". |
| Release tooling outside the reviewed scope | `nexus-release`, `test-nexus-release.sh`, `nexus-release-*` helpers, `apt/` and every M10 and M11.1 report are untouched. |
| Runtime behaviour, dependencies, lockfile | Untouched. |
| Whitespace | `git diff --check` clean; no trailing whitespace in the new files. |
| File modes | New tools and test suites are `100755`; the toolchain pin and the reports are `100644`. |

### Gate C1 finding coverage

Each finding has an implementation and at least one test in the staged tree.

| Finding | Implementation | Test |
|---|---|---|
| H1 package overwrite protection | `build-deb.sh`: temp file, `--overwrite`, `--allow-historical` | `test-build-deb.sh` overwrite cases, byte-identity assertions |
| H2 filesystem-independent `Installed-Size` | `build-deb.sh` payload sum | `test-build-deb.sh` `42 KiB` case, tmpfs/ext identity case |
| M1 packaged binary identity | `nexus-provenance` payload hash check | `test-nexus-provenance.sh` real `.deb` fixtures |
| M2 version and architecture consistency | `nexus-provenance` control, ELF and name checks | provenance and packaging suites |
| M3 release-qualified provenance | `nexus-provenance verify --require-release` | 8 cases, including a positive scratch-repository case |
| M4 automated release-entry tests | `build-release.sh --preflight-only`, `test-build-release.sh` | 33 cases |
| M5 completion-state ordering | `write` incomplete, `finalize` complete, staging and publication | 6 provenance cases, 3 release-entry cases |
| M6 annotated tag requirement | `build-release.sh` required `--tag` | 6 release-entry cases |
| M7 locale-independent changelog | `build-deb.sh` `LC_ALL=C`/`TZ=UTC` | `test-build-deb.sh` locale and timezone case |

### Checks re-run against the staged content

The tracked diff did not differ from the Gate C2 report, so no regression was
needed. The three tooling suites were run once more on the exact content that
was staged, because the commit is the artefact D2 and D3 will trust:

```text
$ make prov-test
61 passed, 0 failed, 0 skipped     # test-nexus-provenance.sh
33 passed, 0 failed, 0 skipped     # test-build-release.sh
36 passed, 0 failed, 1 skipped     # test-build-deb.sh
exit 0
```

The skip is `non-English locale changelog -- no non-English locale is
installed`, as reported in Gate C2.

---

## 3. Staged file list

18 files, 5609 insertions, 34 deletions.

| Status | Mode | Path |
|---|---|---|
| M | 100644 | `Makefile` |
| M | 100644 | `docs/STATUS.md` |
| M | 100644 | `nexus/packaging/README.md` |
| M | 100755 | `nexus/packaging/build-deb.sh` |
| A | 100755 | `nexus/packaging/release/build-release.sh` |
| A | 100755 | `nexus/packaging/release/nexus-provenance` |
| A | 100755 | `nexus/packaging/release/test-build-release.sh` |
| A | 100755 | `nexus/packaging/release/test-nexus-provenance.sh` |
| A | 100755 | `nexus/packaging/test-build-deb.sh` |
| A | 100644 | `nexus/research/phase-2b.4/M11_2_BUILD_PROVENANCE_FORMAT.md` |
| A | 100644 | `nexus/research/phase-2b.4/M11_2_GATE_A_PROVENANCE_AUDIT.md` |
| A | 100644 | `nexus/research/phase-2b.4/M11_2_GATE_B_EXECUTION_REPORT.md` |
| A | 100644 | `nexus/research/phase-2b.4/M11_2_GATE_C1_IMPLEMENTATION_REVIEW.md` |
| A | 100644 | `nexus/research/phase-2b.4/M11_2_GATE_C2_EXECUTION_REPORT.md` |
| A | 100644 | `nexus/research/phase-2b.4/M11_2_GATE_C2_SECURITY_REVIEW.md` |
| A | 100644 | `nexus/research/phase-2b.4/M11_2_GATE_C2_TEST_MATRIX.md` |
| A | 100644 | `nexus/research/phase-2b.4/M11_2_REPRODUCIBILITY_RESULTS.md` |
| A | 100644 | `nexus/rust-toolchain.toml` |

---

## 4. Commit

| Field | Value |
|---|---|
| Full SHA | `0e395f1fec65ea4d3b78d0fbfea2100458fe371b` |
| Short SHA | `0e395f1` |
| Parent SHA | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` |
| Tree | `b9bd3d45afb31fa8763749b5988f1c1ea44efb6a` |
| Author | `Derkafirst <126201599+Kaderraji@users.noreply.github.com>` |
| Author date | `2026-12-14T06:41:02Z` |
| Subject | `fix(packaging): harden release provenance and build verification` |
| Files | 18 changed, 5609 insertions(+), 34 deletions(-) |
| Amended | No. One `commit` reflog entry; parent is the expected baseline. |
| AI attribution | None. No `Co-Authored-By`, no generated-with trailer. |

Commit message body: the tooling changes per file, the test counts, the
toolchain pin, and the statement that the commit resolves H1, H2 and M1–M7 with
no runtime, dependency or artifact change.

---

## 5. Post-commit state

| Check | Result |
|---|---|
| `git status --short` | only the untracked gate report below |
| Index entries staged | 0 |
| Tags after commit | `v0.1.0-4` only |
| `git cat-file -t v0.1.0-4` | `tag`, unchanged object `316e2bfd…`, unchanged target `d3ec8b9` |
| `0.1.0-4` package | `92a4b9ee…a354214`, unchanged |
| `HEAD` vs `origin/main` | local ahead by one commit; `origin/main` still `db2ede1` |
| Push performed | No |
| Tag created | No |
| `git tag` invoked at any point in D1 | No |

The only worktree entry after the commit is this report:

```text
?? nexus/research/phase-2b.4/M11_2_GATE_D1_COMMIT_REPORT.md
```

---

## 6. Disclosures

1. **Two new test suites were given the execute bit before staging**
   (`test-build-release.sh`, `test-build-deb.sh`, `0644` → `0755`). Content is
   unchanged; every other test suite in the repository is `0755`. Both suites
   are invoked as `bash <path>`, so this is consistency, not a functional
   change.
2. **The commit contains three files that the Gate C2 "Files changed" list did
   not name**: `nexus/research/phase-2b.4/M11_2_GATE_A_PROVENANCE_AUDIT.md`,
   `…_GATE_B_EXECUTION_REPORT.md`, `…_GATE_C1_IMPLEMENTATION_REVIEW.md`, and
   `nexus/rust-toolchain.toml`. The three reports are the earlier M11.2 gate
   outputs and were already part of the pending review. The toolchain pin is
   required by the release tooling: `build-release.sh` reads it and
   `test-build-release.sh` has a case for its absence. Leaving any of the four
   out would keep the worktree dirty and block the D2 clean-worktree
   requirement.
3. **The rust-toolchain pin is advisory on a host without rustup.** The
   distributed `rustc` package ignores `rust-toolchain.toml`; the release script
   compares `rustc --version --verbose` against the pin and fails on a mismatch.
   This is unchanged from Gate B and Gate C2.
4. **This report is not committed.** It is untracked so that D2 can verify a
   clean worktree after reviewing it. A one-file `docs(research)` commit is
   recommended at the start of D2 if the owner approves.
5. **D1 changed nothing outside the commit.** No release build, no release-mode
   run, no signature, no package, no tag, no push, no remote mutation.

---

## 7. Result

Gate D1 passes: one focused commit, `0e395f1fec65ea4d3b78d0fbfea2100458fe371b`,
on the expected baseline, containing only the reviewed M11.2 material, with the
historical package, the `v0.1.0-4` tag and `nexus-release` unchanged.

**Stopped.** Waiting for explicit authorization before D2 (annotated tag).
