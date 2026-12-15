# NEXUS M11.4A.3 — CI Documentation Accuracy Correction

- **Date:** 2026-12-14
- **Mode:** Local source correction, local validation, report. No commit, no push, no hosted run.
- **File changed:** `.github/workflows/ci.yml` (comments only)
- **Verdict:** **PASS**

The two stale test counts are corrected. The non-comment content of the workflow is byte-identical to the committed version. `cargo test --locked` passes 233 tests and `make prov-test` passes 161 with 1 skip on this host.

## 1. What was wrong

Run `49267717304` established the real totals:

- Rust unit tests: 233 passed.
- Packaging suites: 61 provenance, 44 release entry point, 55 package builder; 160 passed in total, 2 skipped.

Two comments in the workflow quoted older figures:

1. The `unit` job block said `230 tests`.
2. The `packaging` job block said `package builder (56 pass, 1 skip when no non-English locale is installed)`.

Both comments were written before the three M11.3 corrective commits. `e749af2` added two chromium tests (9 → 11 in that binary, 231 → 233 overall), and the runner skips a second packaging test (`cross-filesystem package identity`) because the runner image has only one filesystem type.

## 2. Before and after

### Unit job comment (line 88)

Before:

```text
  # The existing headless test suite: 230 tests from `cargo test --locked` in
```

After:

```text
  # The existing headless test suite: 233 tests from `cargo test --locked` in
```

### Packaging job comment (lines 129–130)

Before:

```text
  # The release-tooling suites: provenance (61), release entry point (44) and
  # package builder (56 pass, 1 skip when no non-English locale is installed).
```

After:

```text
  # The release-tooling suites: provenance (61), release entry point (44) and
  # package builder (55 pass, 2 skipped on this runner: package identity across
  # filesystems and no non-English locale). 160 assertions pass in total.
```

The parameters `(61)` and `(44)` were already accurate and are unchanged.

Note on the package-builder figure: 55 passed and 2 skipped are the values for the CI runner. On this host the same suite reports 56 passed and 1 skipped, because the cross-filesystem test can run here. The comment says "on this runner" to keep that difference explicit.

## 3. Exact diff

```diff
diff --git a/.github/workflows/ci.yml b/.github/workflows/ci.yml
index 8b49048..ee9fb53 100644
--- a/.github/workflows/ci.yml
+++ b/.github/workflows/ci.yml
@@ -85,7 +85,7 @@ jobs:
         run: make lint

   # ---------------------------------------------------------------------------
-  # The existing headless test suite: 230 tests from `cargo test --locked` in
+  # The existing headless test suite: 233 tests from `cargo test --locked` in
   # `nexus/`. The two graphical suites are `harness = false` and print a skip
   # message without a display; they are not run here.
   # ---------------------------------------------------------------------------
@@ -127,7 +127,8 @@ jobs:

   # ---------------------------------------------------------------------------
   # The release-tooling suites: provenance (61), release entry point (44) and
-  # package builder (56 pass, 1 skip when no non-English locale is installed).
+  # package builder (55 pass, 2 skipped on this runner: package identity across
+  # filesystems and no non-English locale). 160 assertions pass in total.
   # They build only a disposable toy crate; no project artifact is produced.
   # ---------------------------------------------------------------------------
   packaging:
```

Two hunks: 1 line replaced, 1 line replaced by 2 lines. Net +2 lines, 0 net deletions of content.

## 4. Validation

### 4.1 Whitespace and format

`git diff --check` → exit 0, no output. No trailing whitespace, no whitespace error.

### 4.2 Comment-only change

Two independent checks:

1. Every added and removed line in `git diff -U0` starts with `#` after the diff marker. The filter that removes comment lines found no other changed line.
2. The file with all comment lines and blank lines stripped hashes identically before and after:

```text
af0c54eb2b7f53ec851443d1342a4480cac2259195171a360fe88ec36ddbfba4  (HEAD:  git show HEAD:.github/workflows/ci.yml | grep -v '^\s*#')
af0c54eb2b7f53ec851443d1342a4480cac2259195171a360fe88ec36ddbfba4  (worktree)
```

So no instruction, key, value, string or indentation outside a comment changed.

### 4.3 YAML parse and structure

Parsed with PyYAML `safe_load`:

| Property | Value | Unchanged? |
| --- | --- | --- |
| Job keys | `lint`, `unit`, `packaging` | Yes |
| Job `name:` values | `lint`, `unit`, `packaging` | Yes |
| Top-level `permissions` | `{contents: read}` | Yes |
| Triggers | `pull_request` to `main`, `push` to `main` | Yes |
| Runner labels | `ubuntu-26.04` for all three jobs | Yes |
| Step names, `lint` | Check out source; Install GTK4, libadwaita and WebKitGTK development packages; Install Rust 1.93.1 with rustfmt and clippy; Assert that rustfmt and clippy are callable; Run formatting, Clippy and script syntax checks | Yes |
| Step names, `unit` | Check out source; Install GTK4, libadwaita and WebKitGTK development packages; Install Rust 1.93.1; Show the toolchain in use; Run the headless test suite | Yes |
| Step names, `packaging` | Check out source; Install Rust 1.93.1; Assert that the packaging suite prerequisites exist; Run the release-tooling suites | Yes |

The workflow parses without error, so the YAML is valid. The three job names are exactly the three contexts now required on `main`, so the branch protection rule still matches.

### 4.4 `cargo test --locked` in `nexus/`

Run with the pinned 1.93.1 tools (`/tmp/rust-tools/root/usr/lib/rust-1.93/bin`) on `PATH`. Total **233 passed, 0 failed**:

| Binary | Result |
| --- | --- |
| `src/lib.rs` (unit tests) | 159 passed |
| `src/main.rs` | 0 passed |
| `chromium_graphical` (`harness = false`) | skipped, no display |
| `chromium_tests` | 11 passed |
| `database_tests` | 27 passed |
| `lifecycle_tests` | 8 passed |
| `profile_tests` | 5 passed |
| `registry_tests` | 15 passed |
| `webkit_graphical` (`harness = false`) | 37 tests skipped, no display |
| `webkit_tests` | 8 passed |
| doc-tests | 0 |

This matches the hosted figure of 233 and the comment now in the file.

### 4.5 `make prov-test` from the repository root

| Suite | Result |
| --- | --- |
| `test-nexus-provenance.sh` | 61 passed, 0 failed, 0 skipped |
| `test-build-release.sh` | 44 passed, 0 failed, 0 skipped |
| `test-build-deb.sh` | 56 passed, 0 failed, 1 skipped |
| **Local total** | **161 passed, 1 skipped** |

The single local skip is the non-English locale changelog test. On the CI runner the cross-filesystem package identity test also skips, giving 160 passed and 2 skipped. Both figures are consistent with the corrected comment, which states the runner values and names both reasons.

No graphical test was run or reported as run. No test was skipped to make a check pass.

## 5. Workflow behavior is unchanged

| Item | Status |
| --- | --- |
| Triggers | unchanged (`pull_request` and `push` on `main`) |
| Job definitions and step order | unchanged |
| `permissions` | unchanged (`contents: read`) |
| Runner labels | unchanged (`ubuntu-26.04` ×3) |
| Toolchain | unchanged (Rust 1.93.1, `rustup` install steps) |
| Commands | unchanged (`make lint`, `cargo test --locked`, `make prov-test`) |
| Dependencies and actions | unchanged (one `actions/checkout` pin) |
| Required check contexts | unchanged: `lint`, `unit`, `packaging` |

A workflow file change would re-run CI on the next push. Nothing was pushed, so no hosted run was triggered and none was started by hand.

## 6. Git and PR state

| Item | Value |
| --- | --- |
| Local HEAD | `e749af2b9d2577c121e0d625ab15c8df834bc698` (unchanged) |
| `origin/main` | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` (unchanged) |
| `origin/feat/phase-1-foundation` | `e749af2b9d2577c121e0d625ab15c8df834bc698` (unchanged) |
| Working tree, tracked files | `M .github/workflows/ci.yml` — this gate's change, unstaged |
| Index | empty; nothing staged |
| PR #1 | `OPEN`, `merged: false`, head `e749af2`, base `db2ede1`, title `NEXUS: runtime foundation, release tooling, and CI hardening` |
| Branch protection on `main` | unchanged from M11.4A.2 |

**Important consequence:** the correction exists only in the local working tree. PR #1 still points at `e749af2`, which contains the old comments. Merging PR #1 as it stands would merge the stale text. The correction needs a separate authorized commit on the branch (and then a new PR run) to reach `main`.

## 7. Not done

- Nothing staged, committed, pushed, merged, rebased or amended.
- No tag created, moved or deleted.
- No hosted CI run triggered.
- No branch protection, ruleset or PR metadata changed.
- No Rust source, test or script changed.
- No artifact built, signed, uploaded or published.

## 8. Remaining open items

1. This correction is not in PR #1 and not on `main`. It needs an authorized commit.
2. Independent review of PR #1 is still outstanding.
3. Ubuntu 24.04 is still not covered by CI.
4. 64 graphical tests still do not run in CI; the comments now name the correct counts but do not create coverage.

## 9. Verdict

**PASS.** Only comment text changed, in two places, in one file. The YAML parses, the non-comment bytes are identical, the job names and required contexts are unchanged, and both local suites reproduce the numbers now written in the file.

## 10. Stop

Stopped after local validation and this report. Nothing committed or pushed. PR #1 remains open and unmerged. Awaiting explicit authorization for the next gate.
