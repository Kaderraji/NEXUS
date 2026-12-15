# NEXUS M11.2 — Gate C1: Provenance Implementation Review

**Date:** 2026-12-13
**Mode:** strictly read-only. One file created (this report). Nothing else
written, staged, committed, tagged, built, signed or pushed.
**Repository:** `Kaderraji/NEXUS`, worktree `/home/derka/Documents/Proj/light`
**Baseline:** public `main` = `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc`
**Existing release:** tag `v0.1.0-4` → `d3ec8b9`, package
`92a4b9ee…a354214`
**Gate C1 verdict:** **CONDITIONAL**

---

## 1. Executive verdict

The implementation is real, coherent and mostly fail-closed. The release entry
point refuses dirty source before it touches any output path, records the full
commit and tree, pins the compiler, derives the timestamp from the commit and
rewrites the builder's paths. The verifier recomputes every artifact hash and
rejects the negative cases in its suite. This review reproduced all of that.

Two High findings stand:

1. The packaging script `build-deb.sh` still overwrites an existing `.deb`
   without asking, and its defaults are version `0.1.0-4` and output directory
   `target/deb`. One plain invocation replaces the only local copy of the
   published package.
2. `Installed-Size` comes from `du -k -s` on a staging tree under `$TMPDIR`.
   This measurement changes with the filesystem that backs `$TMPDIR`; it is
   measured here at 12 KiB on `tmpfs` and 32 KiB for the same content on an
   ext-family filesystem. It changes `DEBIAN/control` and therefore the `.deb`
   bytes, and nothing records it.

Neither finding is an integrity break of what was built. Both are enough to
withhold PASS under the acceptance criteria, because the review brief requires
that package assembly not overwrite historical packages (High 1) and the
provenance record is supposed to describe the inputs that change the bytes
(High 2).

The verifier also has three Medium gaps that matter for the next gate: it does
not bind the `.deb` payload to the recorded executable, it does not
cross-check the version and architecture against the file names, and it has no
way to demand that a record is a release candidate.

Nothing I inspected makes the tooling unsafe to commit. The fixes below are
small and local. No project state, artifact, tag or remote changed, except this
report.

---

## 2. Baseline verification

Commands were run from `/home/derka/Documents/Proj/light`.

| Check | Expected | Observed | Result |
|---|---|---|---|
| Repository | `Kaderraji/NEXUS` | `origin https://github.com/Kaderraji/NEXUS.git` | match |
| Branch | — | `feat/phase-1-foundation` | — |
| `HEAD` | `db2ede13…5a35d7cdc` | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` | match |
| `origin/main` | `db2ede13…` | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` | match |
| Local `main` | — | `0c1e0e07…`, verified ancestor of `origin/main` | stale but consistent |
| Tag object `v0.1.0-4` | `316e2bfd…` | `316e2bfda5649213e7f5fb8acc3fb4181c1c9f99` (`git cat-file -t` = `tag`) | match |
| Tag peeled | `d3ec8b9` | `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` | match |
| Package `0.1.0-4` | `92a4b9ee…a354214` | `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214` | match |
| Tag list | only `v0.1.0-4` | only `v0.1.0-4` | match |

Worktree state, unchanged before and after the review (12 entries, 11 of them
the uncommitted M11.2 work plus the Gate A report):

```text
 M Makefile
 M docs/STATUS.md
 M nexus/packaging/README.md
 M nexus/packaging/build-deb.sh
?? nexus/packaging/release/build-release.sh
?? nexus/packaging/release/nexus-provenance
?? nexus/packaging/release/test-nexus-provenance.sh
?? nexus/research/phase-2b.4/M11_2_BUILD_PROVENANCE_FORMAT.md
?? nexus/research/phase-2b.4/M11_2_GATE_A_PROVENANCE_AUDIT.md
?? nexus/research/phase-2b.4/M11_2_GATE_B_EXECUTION_REPORT.md
?? nexus/research/phase-2b.4/M11_2_REPRODUCIBILITY_RESULTS.md
?? nexus/rust-toolchain.toml
```

Supporting hashes, for the next gate to compare:

| File | SHA-256 |
|---|---|
| `nexus/packaging/release/nexus-release` (tracked, unchanged) | `adbedfc11786490932a310aa7956c9b2181801adbd9ea2c7a357626cf60ef6c3` |
| `nexus/packaging/release/test-nexus-release.sh` (tracked, unchanged) | `7813380e03341582e68bed15e7960eecb552f49c81c37e575ce096aeefc04c31` |
| `nexus/packaging/build-deb.sh` (working copy, modified) | `4dd3462e5e0ca688f3c04fa07aeb7e704a74dd39a121a165a4c7b06876d2a47c` |

`nexus-release` and `test-nexus-release.sh` are not modified by M11.2 (they are
tracked and their content is byte-identical to the commit). The historical
release tool is therefore untouched.

---

## 3. File-by-file review

### 3.1 `nexus/packaging/release/build-release.sh` (new, 12.9 KB)

Structure is sound: `set -euo pipefail`, every variable is quoted, no `eval`,
no unquoted glob, and every fallible step is guarded with `|| die` or runs under
`set -e`. The order is right: repository identity → clean-source → tag →
version/arch → tool presence → toolchain pin → timestamp → output paths →
whitespace check → remaps → build → package → record → manifest → verify.

Preflight is genuinely before any write. The only thing that happens before the
dirty check is reading Git state.

Dead code: `GIT_ROOT`, `MODIFIED` and `UNTRACKED_ALL` are computed and never
used (L5). The clean check uses `DIRTY_ALL`, which is a superset, so behaviour
is correct; the unused variables suggest the intended separate checks were
folded and the code was not tidied.

The final success line is honest: it prints `release-candidate:` and
`source-clean:` next to `RESULT: PASS`.

### 3.2 `nexus/packaging/release/nexus-provenance` (new, 19.5 KB)

Python 3, standard library only. The writer builds the record from a fixed
47-field list, computes the four artifact fields itself, refuses unknown,
missing and duplicate facts keys, validates every value form, writes to a
temporary file, `fsync`s and `os.replace`s. The verifier recomputes hashes and
sizes from disk, requires the exact manifest artifact set, rejects symlinks,
non-regular files and unexpected regular files (except hidden ones), and
requires the exact field order. Exit codes are 0/1/2 as documented.

Weaknesses are the three Medium items in §7 and the hidden-file allowance
(L3). The allowlist is by name, never by parsing artifact content.

### 3.3 `nexus/packaging/release/test-nexus-provenance.sh` (new, 9.6 KB)

30 cases, `umask 077`, `mktemp -d` under `${TMPDIR:-/tmp}`, `trap cleanup`.
Fixtures are synthetic; no release artifact or repository file is touched.
Assertions are on exit code, which matches the tool's contract. It covers the
verifier and writer only — there is no test of `build-release.sh` (M4).

### 3.4 `nexus/rust-toolchain.toml` (new)

`channel = "1.93.1"`, `profile = "minimal"`. The comment states correctly that
the distro `rustc` ignores the file and that `build-release.sh` enforces the
pin by comparing `rustc --version`. The prefix match requires a trailing space,
so `1.93.1-nightly` is rejected. The pin is appropriate: it is the compiler
that produced `0.1.0-4` and the version on both build hosts.

### 3.5 `nexus/packaging/build-deb.sh` (modified)

The change adds `--source-date-epoch`, a three-step resolution (argument →
environment → `HEAD` commit time), format validation, `date -u -R -d @SDE` for
the changelog, `touch -h -d @SDE` over the staging tree before packaging, and
two extra echo lines. `dpkg-deb` inherits `SOURCE_DATE_EPOCH`.

The change is minimal and does not alter payload contents, control fields other
than the date-sensitive ones, or dependency resolution. It does not add an
overwrite guard (H1), does not pin the locale (M7), and leaves `Installed-Size`
filesystem-dependent (H2).

### 3.6 `Makefile`, `nexus/packaging/README.md`, `nexus/docs/STATUS.md`

`Makefile`: `prov-test` added to `check`, `nexus-provenance` added to the Python
syntax check, `release/*.sh` and `build-deb.sh` added to `bash -n`. Correct; no
existing check was removed or weakened.

`README.md`: documents the release entry point, the timestamp policy and the
directory format. It still contains the pre-M11.2 sentence "No
byte-for-byte reproducibility claim: three builds of the same source have
differed" (L1), and its `apt install` example still names `0.1.0-4`.

`docs/STATUS.md`: the M11.1, M11.2 Gate A and Gate B entries match the reports
and this review's measurements (hashes `fd96b723…`, `3cd88440…`, the 44
`/build/rustc-…` strings, the CONDITIONAL verdicts). The wording "no artifact
can misrepresent its build" is stronger than the code can prove (see M3), but
it is scoped to test artifacts.

### 3.7 Reports

`M11_2_BUILD_PROVENANCE_FORMAT.md` describes the format accurately except the
remap table order (L2). `M11_2_GATE_B_EXECUTION_REPORT.md` states CONDITIONAL
and its factual claims about the refusal, the artifacts and the hashes were
re-verified here. `M11_2_REPRODUCIBILITY_RESULTS.md`'s numbers were re-checked
against the artifacts on disk (§9) and its "How to repeat it" section uses
`/tmp`, which the same document says is too small (L1).

---

## 4. Clean-source enforcement findings

Verified by inspection and by one refused run.

| Rule | Implementation | Verified |
|---|---|---|
| Modified tracked file | `git status --porcelain --untracked-files=all` non-empty → `die` | yes |
| Staged change | same command reports `X ` entries | by inspection; no staged change existed to test |
| Untracked non-ignored file | same command reports `??` entries | yes (observed in the refusal output) |
| Full commit recorded | `git rev-parse --verify HEAD`, 40 hex, validated by the writer | yes |
| No silent branch name | only the SHA goes into the facts; a tag name is optional and checked to peel to `HEAD` | yes |
| Failure before output | refusal happens before `mkdir -p "$OUT"` | yes — `target/provenance/0.1.0-9` did not exist after the refused run |
| Git failure not read as clean | `GIT_ROOT`/`COMMIT`/`TREE` use `|| die`; the `status` assignments run under `set -e` | by inspection |

Observed refusal (scratch command, no artifact produced):

```text
$ ./packaging/release/build-release.sh --version 0.1.0-9
 M Makefile
 M docs/STATUS.md
 ...
?? nexus/rust-toolchain.toml
error: release mode needs a clean index and a clean worktree (no modified, staged or untracked files)
$ echo $?   -> 1
```

**Ignored files.** The clean check does not see git-ignored paths. I checked
what could hide there and be read by the build:

* `nexus/target/` is ignored but `CARGO_TARGET_DIR` is set to a fresh
  directory, so no stale object reaches the link.
* `nexus/.cargo/config.toml` and the root `.cargo/config.toml` are **not**
  ignored (`git check-ignore` returns 1), so an untracked Cargo config would be
  caught by the `??` check.
* `__pycache__/`, `*.pyc`, `/audit/` and the agent files are irrelevant to a
  Rust build.

So ignored files cannot silently change the binary today. This is an accident of
the current `.gitignore`, not a guarantee the script makes; a future ignore rule
for `.cargo/` would remove the protection silently. Informational.

**Test mode** is coherent: it records every dirty path, sets `source-clean: no`
and `release-candidate: no`, and `0.1.0-4` is refused even in test mode. The one
residual weakness is that `source-tree` is `HEAD^{tree}` even when the built
source differs from `HEAD` (no content hash of the dirty files). That is
acceptable only because the record says `source-clean: no`; a consumer that
ignores that field could mistake the tree ID for the real input.

---

## 5. Toolchain and environment findings

* Pin: exact release channel, enforced by prefix match on `rustc --version`,
  and confirmed against `rustc 1.93.1 (01f6ddf75 2026-02-11) (built from a
  source tarball)` in the record. Good.
* `--locked` is in `BUILD_COMMAND`, in the executed command and recorded. Good.
* Profile: recorded as `release`; `Cargo.toml` has `[profile.release] debug =
  false, strip = true`, and its hash is recorded. The profile name alone would
  be insufficient, but the manifest hash closes that.
* `build-features: default (no optional Cargo features)` is a **hard-coded
  string**, not derived from `cargo metadata`. It is true today (`Cargo.toml`
  has no `[features]` section) and the manifest hash changes if someone adds
  one, so the risk is that the field becomes stale prose (L8).
* Target triple is taken from `rustc -vV host`, not from a `--target` flag;
  the build does not pass `--target`. It is accurate for the host build and is
  recorded, but the record states a derived value as if it were a chosen one.
  Low.
* Tool and library versions come from reliable commands (`rustc -vV`, `cc
  --version`, `ld --version`, `dpkg-deb --version`, `pkg-config --modversion`,
  `/etc/os-release`). Missing values become `not-detected`, and in release mode
  the five GUI libraries are hard failures. `cc`, `ld` and `dpkg-deb` degrade
  to `not-detected` without failing — acceptable, since the build itself would
  fail without a compiler and linker, and `dpkg-deb` is checked in
  `build-deb.sh`.
* System-library versions are `pkg-config` values, which are the header
  versions used at compile time. The linked library versions are what
  `jq-`/`ldd` would show; the record does not cross-check them. Low: a
  `pkg-config` module older than the runtime library would misreport, but the
  `Depends` line is generated by `dpkg-shlibdeps` from the real binary and is
  printed by `build-deb.sh` (not stored in the record).
* No secrets, hostname or user name are recorded. The values that do identify
  the machine are home and build paths, and only inside
  `remap-path-prefix`/`c-compiler-flags` and `source-untracked`.
* Environment is not sanitised (L4): `RUSTFLAGS`, `CFLAGS`, `CXXFLAGS` and
  `CARGO_TARGET_DIR` are overwritten, but `CARGO_ENCODED_RUSTFLAGS`,
  `CARGO_BUILD_RUSTFLAGS`, `RUSTDOCFLAGS`, `LDFLAGS` and `CARGO_PROFILE_*`
  from the caller would still apply and are not recorded.

---

## 6. Timestamp and path-remapping findings

**`SOURCE_DATE_EPOCH` trace.** `build-release.sh` resolves it from
`--source-date-epoch` or `git show -s --format=%ct HEAD`, validates a positive
decimal without a leading zero, exports it, and passes it explicitly to
`build-deb.sh`. `build-deb.sh` re-validates it, exports it for
`dpkg-deb` (which uses it for `ar` member timestamps), renders the changelog
date with `date -u -R -d @SDE`, and `touch -h -d @SDE` over the staging tree
before the package is built. `gzip -9 -n` drops the gzip timestamp. The wall
clock is used only for `build-start-utc`/`build-end-utc`, which are outside the
package.

Fail-closed: an empty or non-numeric value stops both scripts; an unresolvable
value in `build-deb.sh` stops with a message. The only acceptance gap is
`SOURCE_DATE_EPOCH=0` (L7): the leading-zero check passes `0`, which would stamp
1970. Harmless in practice because `build-release.sh` cannot produce `0`.

Observed in the artifacts: `ar` members and payload all at
`2026-12-13 22:11`, changelog `Sun, 13 Dec 2026 22:11:48 +0000`, SDE
`1797199908`.

**Locale.** `date -u -R` localises the day and month names through
`LC_TIME`/`LC_ALL`. `build-deb.sh` does not set `LC_ALL=C`, and the value goes
into `changelog.Debian.gz`. On this host only `C`, `C.utf8` and `en_*` locales
are installed, so I could not demonstrate a difference; on a host with, for
example, a German `LC_ALL` the changelog bytes and hence the `.deb` hash would
differ. This is a Medium finding (M7) reasoned from glibc `strftime`, not
measured — it is the one item in this report whose failure I did not observe.

**Path remapping.** `RUSTFLAGS` carries five `--remap-path-prefix` entries in
the order home → Cargo home (+ its real path) → sysroot → source root → build
directory. Because rustc applies the **last** matching prefix, the specific
rules win over the broad home rule. `CFLAGS`/`CXXFLAGS` carry the matching
`-ffile-prefix-map` and `-fdebug-prefix-map` sets for the `cc` crate and any
C dependency.

The 44 `/build/rustc-1.93-DHHnHq/rustc-1.93-1.93.1+dfsg/…` strings are in the
precompiled `libstd` metadata of the Ubuntu `rustc` package
(`/usr/lib/rust-1.93`, remapped to `/rustc`). They cannot be rewritten from
this compilation: the strings are already inside the shipped `.rlib`
debug/metadata that the linker copies. They are stable for a given distro
toolchain and version, which is exactly what `rustc-version` and
`rustc-commit-hash` record. No binary editing is warranted.

The 422 `/cargo/registry/src/...` strings are already-normalised placeholders
(pointing at the fixed `/cargo` prefix), not builder paths. Measured counts in
the artifacts match the report (0 home, checkout, build-dir or `/tmp`).

---

## 7. Provenance and checksum-verifier findings

**Does the record describe the actual build?** For release mode, yes: commit,
tree, tag peel check, clean state, manifest and lock hashes, compiler identity,
exact command, timestamp derivation, remaps, host and library versions, and the
computed artifact sizes and hashes. The four artifact fields are computed by
the writer from the bytes on disk, never taken from the facts file, and a facts
file that supplies them is rejected.

**Can a failed build leave a misleading success record?** Partly (M5):
`build-release.sh` writes `status: complete` into the facts and calls
`write` *before* it creates the manifest and *before* it verifies. If the
manifest step or the verification fails, the directory keeps a
`provenance.txt` that says `complete`. The script exits nonzero and prints no
`RESULT: PASS`, and the missing `SHA256SUMS` makes the directory fail
verification later, so it cannot be published by accident. But the field itself
means "facts gathered", not "verified", and `status: incomplete` is allowed by
the format yet never written by any tool.

**Checksum manifest and verifier.** Reviewed against the required failure list:

| Attack / defect | Handled | How |
|---|---|---|
| Duplicate path | yes | `seen` set, tested |
| Missing file | yes | `os.lstat` failure, tested |
| Extra file | yes | exact expected set, tested |
| Path traversal | yes | `/`, `\`, `.`, `..` rejected; name regex, tested |
| Absolute path | yes | same check, tested |
| Symlink | yes | `lstat` on every entry and on every directory member, tested |
| Malformed line | yes | strict `<64 hex>  <name>` regex, tested |
| Hash mismatch | yes | recomputed, tested |
| File replaced between validation and hashing | no | hashing happens in a later separate pass; no `fstat`+read consistency check (informational, local-only threat) |
| Unsafe output paths | yes | writer replaces atomically inside the directory; manifest tool refuses an output outside the directory |
| Self-reference | yes | `SHA256SUMS` may not list itself or a `provenance.txt.asc` |
| Inconsistent package and binary identities | **partly** | sizes and hashes are checked, but the `.deb` is never opened (M1) |

**Can the verifier be tricked into accepting a manifest that omits an expected
artifact?** No. The expected set is derived from the record's `binary-file` and
`package-file` plus `provenance.txt`, and both a missing and an extra entry
fail. I confirmed the exact-set logic by reading the code and by the passing
"manifest has no entry for" path in the suite.

**Gaps I demonstrated** (synthetic fixture in `/tmp`, then deleted):

1. A record with `version: 0.1.0-4`, `architecture: arm64` and file names
   `nexus_9.9.9_amd64` / `nexus-desktop_9.9.9_amd64.deb` **verifies PASS**
   after the manifest is recomputed (M2). The `version` and `architecture`
   fields are never compared with the file names or with the `.deb` control
   file.
2. A record with `release-candidate: no` and `source-clean: no` **verifies
   PASS** (M3). The verifier has no notion of a release requirement, so a
   test-mode record and a release record are indistinguishable to a consumer
   that runs only `verify`.
3. A record whose `binary-file` contains the text `this is not an ELF file at
   all` **verifies PASS** (M1). Only hashes and sizes are checked.

These do not let an attacker substitute bytes without also rewriting the
manifest — that is inherent to any unsigned checksum list and is documented
correctly in the format document. They do mean the verifier cannot detect a
*consistently wrong* directory, which is the case a reviewer most cares about.

**Self-authentication.** The format document and the README both state that the
manifest proves integrity only, and that authenticity needs the M11.4
signature. That statement is accurate and is not overclaimed anywhere I read.

---

## 8. Packaging integration findings

* The package contains the exact executable whose hash is recorded. Verified on
  the real artifact: the `.deb` payload `/usr/bin/nexus` hashes to
  `fd96b723…75a37`, identical to the release directory executable and to
  `binary-sha256` in the record. `build-deb.sh` installs from the path the
  release script just wrote, so the chain is sound by construction.
* `DEBIAN/control` `Version: 0.1.0-5`, `Architecture: amd64`, matching the
  record. The verifier does not check this (M2).
* `md5sums` covers payload files only, is `LC_ALL=C` sorted, is verified with
  `md5sum -c` from the package root before wrapping, and cannot list itself.
  Unchanged by M11.2.
* Permissions and payload contents are unchanged by the M11.2 edit; the
  package still has no maintainer scripts, no conffiles and no files under
  `$HOME`. The M11.2 diff adds no control field and no dependency.
* Output paths: `build-release.sh` refuses an output directory equal to
  `target/deb` and refuses any existing artifact name. **`build-deb.sh` itself
  has no such guard** (H1): `VERSION` defaults to `0.1.0-4`, `OUT` defaults to
  `nexus/target/deb`, and `dpkg-deb --build` overwrites the target file
  silently.
* Nothing in the provenance path writes into the package or changes its
  identity. The record lives outside the `.deb`, so there is no circular hash.
* The provenance process does not claim to authenticate its checksums.

---

## 9. Reproducibility assessment

I re-read the experiment and re-measured the artifacts on disk.

| Question | Answer |
|---|---|
| Same source and declared inputs? | Yes: same commit `db2ede13…`, same `Cargo.lock`, same toolchain, same host, same `SOURCE_DATE_EPOCH` `1797199908` |
| Only absolute directories differ? | Yes: `nexus/target/provenance/a/…` and `light/target/provenance-b/…`; the trees are not nested, so one remap cannot mask the other |
| Byte identity measured directly? | Yes: `cmp` on both files, and cross-checked by hashing both directories here |
| Build IDs match? | Reported equal (`681523ca…`); consistent with byte-identical ELF files, which cannot differ in `.note.gnu.build-id` |
| Provenance/checksum differences explained? | Yes: `remap-path-prefix`, `c-compiler-flags`, `build-start-utc`, `build-end-utc`, plus the provenance hash inside `SHA256SUMS`. Sizes differ (3035 vs 3017 bytes) only because the two build directories have different length |

Re-measured here:

```text
a/out/nexus_0.1.0-5_amd64          fd96b723…75a37  2749576 bytes
b/out/nexus_0.1.0-5_amd64          fd96b723…75a37  2749576 bytes
a/out/nexus-desktop_0.1.0-5_amd64.deb  3cd88440…dbc86   973412 bytes
b/out/nexus-desktop_0.1.0-5_amd64.deb  3cd88440…dbc86   973412 bytes
```

**Contamination assessment.** Canonical facts are clean: no wall-clock value
enters the executable or the `.deb`, and no build directory string survives the
remaps. But `provenance.txt` mixes three kinds of content in one file:

* **Canonical provenance** (deterministic for a given source and environment):
  commit, tree, tag, manifest and lock hashes, toolchain, command, timestamp,
  remaps-as-policy, host and library versions, artifact sizes and hashes.
* **Per-build execution data**: `build-start-utc`, `build-end-utc`, the exact
  build directory inside `remap-path-prefix`/`c-compiler-flags`, and
  `source-untracked` in test mode.
* **Policy/derived prose**: `build-features`, `project`, `package`.

The format document version 1 keeps them together on purpose. The clean
separation for a later format version is: canonical fields in `provenance.txt`,
and a separate `build-log.txt` (or `provenance.execution.txt`) holding build
directory, wall-clock start/end and local diagnostics, referenced by hash from
the canonical file. Do not implement that in this audit. Version 1 is
defensible as long as a consumer compares only canonical fields across builds.

**Two inputs that are not canonical and not recorded, which the two-build
experiment could not see because both runs shared them:**

1. The filesystem of `$TMPDIR`, through `du -k -s` for `Installed-Size` (H2).
2. The build host's `LC_TIME`/`LC_ALL`, through `date -R` for the changelog
   (M7).

So the correct public statement is still "byte-identical in a two-build
experiment on one host with one `$TMPDIR` and one locale", not
"reproducible". The report's own §2 sentence "No nondeterminism remains in the
shipped bytes under these conditions" is accurate only because of those two
conditions, and it does not list them.

**The 44 distro `libstd` paths** are a stable environmental input for a given
`rustc` package version, which the record pins through `rustc-version` and
`rustc-commit-hash`. They are not a reproducibility defect and must not be
patched into the binary.

**Cross-host:** not tested, and not claimed. The review does not claim it
either.

---

## 10. Test coverage matrix

Commands run by this review (both safe: temp directories only):

1. `bash nexus/packaging/release/test-nexus-provenance.sh` → **30 passed,
   0 failed, 0 skipped**, exit 0.
2. `./packaging/release/build-release.sh --version 0.1.0-9` (dirty tree) →
   exit 1, dirty list printed, no output directory created.

I did not run `make check`, `cargo build`, `cargo test` or any suite that
compiles or packages a release, per the authorization boundary. The Gate B
report records those results; I did not re-verify them.

| Required case | Covered | Where |
|---|---|---|
| Dirty worktree | **manual only** | `build-release.sh` (this review) |
| Staged changes | **no test** | code path shared with dirty worktree |
| Untracked files | **no test** | code path shared with dirty worktree |
| Missing toolchain | **no test** | `command -v` + pin check, by inspection |
| Missing build dependencies | **no test** | release-mode `pkg_field` loop, by inspection |
| Invalid source revision | **no test** | `--tag` peel check, by inspection |
| Missing timestamp | **no test** | both scripts' validation branches |
| Failed build | **no test** | `set -e` + `die` paths |
| Partial artifact cleanup | **no test** | no cleanup; rerun refuses to overwrite |
| Malformed provenance | yes | unknown key, missing field, duplicate key, wrong order (implicitly), bad commit, wrong format name, unsupported version |
| Modified package and executable | yes | two cases |
| Unsafe checksum paths | yes | traversal, absolute path |
| Symlinks | yes | symlinked artifact; directory-level symlink handled by the same loop |
| Duplicate entries | yes | manifest and provenance key |
| Unexpected files | yes | `extra.txt`; hidden file accepted by design |
| Missing expected files | yes | removed `.deb`; missing manifest |
| Output overwrite protection | **partly** | writer and manifest tool tested; `build-release.sh` artifact guard and `build-deb.sh` (H1) untested |

**Untested critical paths.** Everything in `build-release.sh` and the SDE
resolution in `build-deb.sh` is untested by the suite: those two scripts carry
the clean-source rule, the tag rule, the toolchain rule, the `0.1.0-4` rule and
the overwrite rule, and none of them has an automated test. The suite's 30
cases are all about the Python tool. This is the largest coverage gap (M4) and
the cheapest to close: the refusals can be tested without a compiler by running
the preflight in a scratch clone with an injected `PATH`.

---

## 11. Findings

### Critical

None.

### High

**H1 — `build-deb.sh` overwrites an existing package, and its defaults target
the published one.**
Severity: High. Blocks: yes.
File: `nexus/packaging/build-deb.sh` lines 23, 52, 171.
Failure scenario: an operator runs `packaging/build-deb.sh --binary
target/release/nexus` (the form shown in `packaging/README.md`) while `VERSION`
defaults to `0.1.0-4` and `OUT` defaults to `target/deb`. `dpkg-deb --build`
replaces `nexus-desktop_0.1.0-4_amd64.deb` with a package built from whatever
binary was on disk. The only local copy of the published artifact bytes is
gone, and its SHA-256 no longer matches `92a4b9ee…`.
Evidence: no existence check anywhere in the script; `dpkg-deb --build
"$STAGE" "$PACKAGE"` writes `$PACKAGE` unconditionally. `build-release.sh`
guards its own output directory but not this script, and it is `build-deb.sh`
that the release path invokes.
Required action: refuse an existing `$PACKAGE` unless a new `--overwrite` flag
is given; refuse `0.1.0-4` outside an explicit `--allow-historical` flag;
change the default `VERSION` to require `--version` (keep `0.1.0-4` only in the
README example). Add the existence check to the test suite.
Blocks the next gate because the release qualification runs this script and the
published artifact must survive it.

**H2 — `Installed-Size` depends on the filesystem that backs `$TMPDIR`.**
Severity: High. Blocks: yes (for any reproducibility statement).
File: `nexus/packaging/build-deb.sh` line 134.
Failure scenario: `du -k -s "$STAGE"` reports allocated blocks, not file
lengths. Measured here for the same two-file tree: **12 KiB on `tmpfs`
(`/tmp`), 32 KiB on the ext-family filesystem.** `Installed-Size` is copied
into `DEBIAN/control`, so the `.deb` bytes differ between a build whose
`$TMPDIR` is a tmpfs and one whose `$TMPDIR` is on disk — with no other
difference and with the value recorded nowhere. Both Gate B builds used `/tmp`,
so the experiment could not see it.
Evidence: `stat -f -c %T` and `du -k -s` on two identical scratch trees.
Required action: compute `Installed-Size` from file sizes (for example
`find "$STAGE" -type f -printf '%s\n' | awk '{s+=$1} END {printf "%d\n",
(s+1023)/1024}'`), which is what Debian expects, or record the filesystem and
`$TMPDIR` in the provenance. Prefer the first: it removes the input.
Blocks the next gate because the provenance claims to record every input that
changes the bytes, and this one is neither canonical nor recorded.

### Medium

**M1 — The verifier does not bind the `.deb` payload to the recorded
executable.** File: `nexus-provenance` `cmd_verify`. Scenario: a release
directory whose `.deb` was built from a different binary, with a matching
manifest, verifies `PASS`. Demonstrated: a `.deb`-named text file passes.
Evidence: no `ar`/`tar`/`dpkg-deb` use anywhere in the tool. In the real
artifact the payload does match (`fd96b723…`), so this is an enforcement gap,
not a defect in the artifact. Required action: in `verify`, read the `.deb`
with `ar`/`tarfile` and compare `data.tar.*/usr/bin/nexus` against
`binary-sha256`, and `DEBIAN/control` `Version`/`Architecture` against the
record. Blocks: yes, before a release is published, because it is the one check
that proves the artifact pair is consistent.

**M2 — `version` and `architecture` are not cross-checked against the file
names.** File: `nexus-provenance` `cmd_verify`. Scenario demonstrated: record
says `0.1.0-4` / `arm64`, files are `…_9.9.9_amd64`, verification passes.
Required action: require `binary-file == nexus_<version>_<architecture>` and
`package-file == nexus-desktop_<version>_<architecture>.deb`, or the narrower
"version and architecture appear in both names". Blocks: no, but it should
land with M1.

**M3 — The verifier cannot require a release.** File: `nexus-provenance`
`cmd_verify`. Scenario demonstrated: `source-clean: no`, `release-candidate:
no` verifies `PASS`. A consumer that runs only `verify` cannot tell a test
build from a release build. Required action: add `--require-release`, which
fails unless `source-clean: yes` and `release-candidate: yes`, and use it in
the release checklist. Blocks: no; it is a hardening item and it makes the
STATUS claim "no artifact can misrepresent its build" enforceable.

**M4 — No automated test covers `build-release.sh` or the `build-deb.sh`
timestamp logic.** Scenario: a later edit removes the `--untracked-files=all`
flag or the tag check; `make check` stays green. Required action: add a
preflight suite that runs the script in a scratch copy of the repository with a
stub `cargo`/`rustc` on `PATH`, and asserts exit 1 and no output for: dirty
tracked file, staged change, untracked file, tag mismatch, toolchain mismatch,
`0.1.0-4`, existing artifact, and for exit 0 with the correct facts in the
happy path. Blocks: no, but it is required before the tooling is relied on.

**M5 — `status: complete` is written before verification.** File:
`build-release.sh` line 315. Scenario: manifest creation or verification fails;
the directory keeps a record that says `complete` and no manifest. Exit status
is nonzero and the directory fails later verification, so it cannot be
published by accident, but the field is misleading on its own and
`status: incomplete` is unreachable. Required action: write the record after
the checksum step, or set `status` from the verification result, or document
that `status` means "facts gathered". Blocks: no.

**M6 — Release mode does not require a tag, and accepts any ref that peels to
`HEAD`.** File: `build-release.sh` lines 58, 108–116. Scenario: a release
candidate is built from an untagged commit (`source-tag: none`), or with
`--tag main`, and the record cannot distinguish it from a tagged release. The
format document says the field is an annotated tag. Required action: in release
mode require `--tag`, and check `git cat-file -t "$TAG"` is `tag`. Blocks: no,
but it prevents an untagged "release candidate".

**M7 — The locale is not pinned when the changelog date is rendered.** File:
`build-deb.sh` line 79. Scenario: on a host with a non-English `LC_TIME`,
`date -u -R` writes localised day/month names into `changelog.Debian.gz`, so the
package hash differs. Not demonstrated (this host has no non-English locale);
reasoned from glibc `strftime`. Required action: `export LC_ALL=C` (and
`TZ=UTC`) at the top of `build-deb.sh`, or render the date with an explicit
`C` locale. Blocks: no, but it is a one-line reproducibility fix.

### Low

**L1 — Documentation contradictions.** `packaging/README.md` still says "No
byte-for-byte reproducibility claim: three builds of the same source have
differed", and the repro report's repeat recipe writes to `/tmp` while §6 of the
same report says `/tmp` is too small. Required action: update both.

**L2 — Format document remap order.** §5 lists build directory → source root →
Cargo home → sysroot → home, while the script passes them in the reverse order
because rustc takes the last match. Required action: state the precedence rule
and the actual flag order.

**L3 — Hidden files are tolerated in a release directory.** Leftover
`.provenance-facts` or `.hidden` is accepted by design and by test. Required
action: either document the exception next to the "no unexpected file" rule
(the format document does) or reject everything that is not in the allowlist.

**L4 — Caller environment is not sanitised.** `CARGO_ENCODED_RUSTFLAGS`,
`CARGO_BUILD_*`, `LDFLAGS`, `CARGO_PROFILE_*` would still apply and are not
recorded. Required action: `env -u` those in the build subshell or record them.

**L5 — Dead preflight variables.** `GIT_ROOT`, `MODIFIED`, `UNTRACKED_ALL`
unused. Required action: remove or use them.

**L6 — `verify --manifest` may name a path outside the release directory.**
`os.path.join(directory, "../x")` is not rejected. Required action: run
`args.manifest` through `check_name`. Not a threat model issue; a correctness
fix.

**L7 — `SOURCE_DATE_EPOCH=0` is accepted by `build-deb.sh`.** Required action:
reject zero explicitly.

**L8 — `build-features` is prose.** Required action: derive it or drop the
claim.

### Informational

* Ignored files are outside the clean-source rule; safe today because
  `.cargo/config.toml` is not ignored and the target directory is overridden.
* Test-mode records identify `HEAD^{tree}` but not the content of the dirty
  files.
* 44 distro `libstd` strings and 422 `/cargo` strings remain; both are
  documented and neither is a defect.
* The `.deb` is not opened by the verifier, so nothing checks the `Depends`
  line; `build-deb.sh` prints it and `dpkg-shlibdeps` generates it.
* `0.1.0-4`'s binary was built with version `0.1.0` in `Cargo.toml` while the
  package version is `0.1.0-4`; the two are independent and both recorded.

---

## 12. Exact fixes required before release qualification

In order, smallest first:

1. **H1** — `build-deb.sh`: refuse an existing `$PACKAGE` unless `--overwrite`;
   require `--version`; refuse `0.1.0-4` unless `--allow-historical`; update the
   README example to the explicit form.
2. **H2** — `build-deb.sh`: replace `du -k -s` with a sum of file sizes.
3. **M7** — `build-deb.sh`: `export LC_ALL=C TZ=UTC` at the top.
4. **M1 + M2** — `nexus-provenance verify`: open the `.deb`, compare the payload
   `/usr/bin/nexus` hash with `binary-sha256`, compare the `control`
   `Version`/`Architecture` with the record, and require the names to match
   `nexus_<version>_<arch>` / `nexus-desktop_<version>_<arch>.deb`. Add
   negative tests: wrong payload, wrong control version, name/version mismatch.
5. **M3** — add `--require-release` and use it in the release checklist.
6. **M6** — release mode requires `--tag` and checks it is an annotated tag.
7. **M4** — add the `build-release.sh` preflight test suite and wire it into
   `make check`.
8. **M5** — move `status` after verification, or document its meaning.
9. **L1, L2** — fix the two documentation contradictions.

Steps 1–3 change `build-deb.sh`, which changes the package bytes. They must land
*before* the release tag is created, or the qualification build will not match
the committed tooling.

## 13. Gate recommendation

**CONDITIONAL.**

The tooling is safe to commit and review. It cannot misrepresent the source
commit, and the release mode refuses invalid source before writing anything.
But two High defects (H1, H2) and one demonstrable verification gap (M1/M2)
should be fixed before a committed release-path qualification, because after
they are fixed the package bytes change and the tag must be created from the
fixed tooling.

Is a committed release-path qualification safe to authorize now? **Yes for the
commit step, no for the tag-and-build step until H1 and H2 are fixed.** The
recommended order is:

1. Apply the fixes in §12 steps 1–3 (and 4–9 if the owner wants one pass).
2. Commit the reviewed tooling, then tag.
3. Run release mode from that tag in the Noble environment.
4. Verify with `nexus-provenance verify --require-release`, then compare the
   build against the test-mode artifacts.

## 14. Authorization statement

No project file was edited except this report. Nothing was staged, committed,
tagged, built, packaged, signed or pushed. The published package
`nexus-desktop_0.1.0-4_amd64.deb` still hashes to
`92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214`, the tag
object is still `316e2bfda5649213e7f5fb8acc3fb4181c1c9f99` peeling to
`d3ec8b9ede75de99d5b8c69424f50cde223a57b6`, `HEAD` is still
`db2ede13fd3519b3e6fafa53d15891f5a35d7cdc`, and the worktree still has the same
12 uncommitted entries with one addition: this report.

Temporary material used for measurement was created outside the repository
under `/tmp` and `/home/derka/Documents`, and was removed. Scratch copies of the
Gate B build directories were not touched.
