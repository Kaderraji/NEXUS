# NEXUS M11.2 Gate D2.1 — Version Enforcement Report

Date: 2026-12-14
Repository: `Kaderraji/NEXUS` (local checkout)
Branch: `feat/phase-1-foundation`
Verdict: **PASS**

No tag, commit, push, release-mode build or publication was made. The changes are
uncommitted and unstaged.

---

## 1. Root cause

`nexus/research/phase-2b.4/M11_0_RELEASE_ENGINEERING_AUDIT.md` §6.3, rule 1,
requires the Debian package version to start with the source version declared in
`nexus/Cargo.toml`:

> `Cargo.toml` is the single source of truth, and the packaging script must
> refuse a version that does not start with it.

Gate C2 added an explicit `--version` requirement to both entry points and
validated Debian syntax, but neither script read `Cargo.toml`. A direct call with
`--version 1.0.0-1` built a package whose control file claimed upstream `1.0.0`
while the source said `0.1.0`. The policy existed only as prose, and the check
was a human one.

The D2 review recorded this as disclosure 2 of
`M11_2_GATE_D2_PRETAG_REPORT.md`. This gate closes it.

## 2. The invariant

```text
debian_version = source_version + "-" + debian_revision
```

- `source_version` is read from the `[package]` table of `nexus/Cargo.toml`.
- `debian_revision` is a non-empty Debian revision.
- The test is a **literal prefix test**: the Debian version must begin with the
  exact source version followed by `-`. It is not an ordering test and not a
  numeric comparison.
- The supplied version is never rewritten, trimmed or normalised.

Consequences, for source `0.1.0`:

| Version | Result | Why |
|---|---|---|
| `0.1.0-1` | accepted | prefix and revision |
| `0.1.0-5` | accepted | prefix and revision |
| `0.1.0-10`, `0.1.0-123` | accepted | revision is numeric, not lexical |
| `0.2.0-1` | rejected | wrong prefix |
| `1.0.0-1` | rejected | wrong prefix |
| `0.10.0-1` | rejected | prefix trap: longer upstream number |
| `0.1.1-1` | rejected | wrong prefix |
| `0.1.0` | rejected | no revision separator |
| `0.1.0foo-1` | rejected | prefix is not followed by the separator |
| `` (empty) | rejected | usage error, exit 2 |
| `1.2.3_beta`, `01:1.2.3` | rejected | existing Debian syntax rules |

`0.1.0-4` stays rejected by the existing historical rule, which runs first, so
that message is unchanged.

## 3. Files changed

| File | Change |
|---|---|
| `nexus/packaging/build-deb.sh` | `HERE`/`ROOT` moved above validation; new `cargo_package_version` reader; new prefix check |
| `nexus/packaging/release/build-release.sh` | new `cargo_package_version` reader; new prefix check placed before any repository query |
| `nexus/packaging/test-build-deb.sh` | version now derived from the real manifest; 20 new cases |
| `nexus/packaging/release/test-build-release.sh` | fixture version is `9.9.9` with build version `9.9.9-1`; 11 new cases |
| `nexus/packaging/README.md` | the version rule, for both entry points |
| `nexus/research/phase-2b.4/M11_2_BUILD_PROVENANCE_FORMAT.md` | the `version` field states the rule |
| `docs/STATUS.md` | Gate D2.1 entry |

Diff: 7 files, 338 insertions, 50 deletions.

Not changed: `nexus/Cargo.toml`, `nexus/Cargo.lock`, `nexus/src/**`, the three
provenance tools (`nexus-provenance`, `nexus-release`, `test-nexus-provenance.sh`),
`Makefile`, packaging data files, and the historical package.

## 4. Implementation approach

### 4.1 One manifest reader, duplicated deliberately

A shared helper file would have added a new path to the release tree and to the
provenance inputs. The two scripts are usually shipped and audited together but
are invoked from different directories (`nexus/packaging/` and
`nexus/packaging/release/`), and each computes `ROOT` differently. Rather than add
a third file whose location both must agree on, the same 30-line function exists
verbatim in both scripts, and each copy names the other in a comment. There is one
behaviour, not two, and a reader can verify that by diffing the two functions.

```sh
cargo_package_version() {
    local manifest=$1 value
    [ -f "$manifest" ] || die "source manifest not found: $manifest"
    value="$(awk ' ... ' "$manifest")"
    [ -n "$value" ] || die "no version in the [package] table of $manifest"
    case "$value" in
        [0-9]*) ;;
        *) die "...does not start with a digit" ;;
    esac
    case "$value" in
        *[!0-9A-Za-z.+~]*) die "...contains a character that cannot appear..." ;;
    esac
    printf '%s\n' "$value"
}
```

### 4.2 Why the manifest reader is not a grep

The reader tracks the TOML section explicitly. It resets the section name at every
`[table]` header and accepts a `version =` key only inside `[package]`. A
dependency such as `[dependencies.decoy]` with `version = "7.7.7"`, a
`{ version = "..." }` inline table, a target table or a metadata table can
therefore never supply the value. A trailing `#` comment is stripped. Quotes are
removed. Tested in both directions: the fixture has a decoy `7.7.7` and the reader
still reports `9.9.9`.

### 4.3 Fail-closed behaviour

| Condition | Result |
|---|---|
| `Cargo.toml` missing | exit 1, `source manifest not found: …` |
| `[package]` has no `version` | exit 1, `no version in the [package] table of …` |
| value does not start with a digit | exit 1 |
| value has a character outside `[0-9A-Za-z.+~]` | exit 1 |
| version does not match | exit 1, message names the expected prefix |

The diagnostic is one line and names both values:

```text
error: version '0.10.0-1' does not use the source version '0.1.0' from Cargo.toml: expected '0.1.0-<revision>'
```

`die` inside a command substitution still stops the script: the assignment's
non-zero status trips `set -e` in both scripts, and the message is already on
stderr.

### 4.4 Ordering

Both scripts now reject the version at the same early point:

| `build-deb.sh` | `build-release.sh` |
|---|---|
| usage and `--version` presence | usage and `--version` presence |
| Debian syntax and epoch | Debian syntax and epoch |
| architecture | architecture |
| historical `0.1.0-4` | historical `0.1.0-4` |
| **source-version prefix** | **source-version prefix** |
| binary exists, output checks, packaging | repository queries, tag rules, tools, output paths, build |

So a rejected version cannot create an output directory, start `dpkg-deb`, start
`cargo`, or query the repository. The historical check runs before the prefix
check in both scripts, so the existing `0.1.0-4` message is unchanged and its test
still exercises that rule.

## 5. Test matrix

### 5.1 Packaging suite — `nexus/packaging/test-build-deb.sh`

Before: 36 passed, 1 skipped. After: **56 passed, 0 failed, 1 skipped**.

| Case | Expectation | Result |
|---|---|---|
| `0.1.0-1` accepted (built) | exit 0 | PASS |
| `0.1.0-5` accepted (built) | exit 0 | PASS |
| `0.1.0-123` accepted (built) | exit 0 | PASS |
| `0.2.0-1` rejected | exit 1 | PASS |
| `1.0.0-1` rejected | exit 1 | PASS |
| `0.10.0-1` rejected | exit 1 | PASS |
| `0.1.1-1` rejected | exit 1 | PASS |
| `0.1.0` rejected | exit 1 | PASS |
| `0.1.0foo-1` rejected | exit 1 | PASS |
| empty version | exit 2, usage | PASS |
| `0.1.0_beta` rejected | exit 1 | PASS |
| `01:1.2.3` rejected | exit 1 | PASS |
| no output directory after six rejections | no `$OUT_V` | PASS |
| no temporary package after rejections | no `.nexus-desktop*tmp*` | PASS |
| `dpkg-deb` is never invoked for a rejected version | marker absent | PASS |
| copied script accepts its own manifest version `9.9.9-1` | exit 0 | PASS |
| copied script rejects the real project version `0.1.0-1` | exit 1 | PASS |
| copied script rejects the decoy dependency version `7.7.7-1` | exit 1 | PASS |
| fixture rejection writes nothing | no directories | PASS |
| manifest without `[package] version` | exit 1 | PASS |
| manifest with `version = "beta"` | exit 1 | PASS |
| missing `Cargo.toml` | exit 1 | PASS |
| restored manifest accepted again | exit 0 | PASS |

The positive cases run real package builds against `/bin/true`, so acceptance is
proved end to end, not only by an exit code from a dry run.

### 5.2 Release-entry suite — `nexus/packaging/release/test-build-release.sh`

Before: 33 passed. After: **44 passed, 0 failed, 0 skipped**.

The disposable repository's `Cargo.toml` now says `9.9.9`, and every build version
is `9.9.9-1`, so the fixture itself obeys the invariant.

| Case | Expectation | Result |
|---|---|---|
| `9.9.9` with no revision rejected | exit 1 | PASS |
| `0.1.0-1` rejected | exit 1 | PASS |
| `10.0.0-1` rejected | exit 1 | PASS |
| `9.9.10-1` rejected (prefix trap) | exit 1 | PASS |
| `0.1.0-5` rejected | exit 1 | PASS |
| `9.9.9-2` accepted | exit 0 | PASS |
| no output directory and no build directory | absent | PASS |
| `cargo` never invoked for a rejected version | marker absent | PASS |
| manifest changed to `2.0.0`: old version rejected | exit 1 | PASS |
| manifest changed to `2.0.0`: new version accepted | exit 0 | PASS |
| manifest without `[package] version` rejected | exit 1 | PASS |

### 5.3 Existing coverage retained

All previous cases still run and pass: dirty worktree, staged file, untracked file,
missing tag, lightweight tag, tag on another commit, wrong toolchain pin, missing
`rust-toolchain.toml`, historical artifact directory, existing output artifact,
failed build cleanup, `status: complete`, `source-clean`, `release-candidate: no`,
`--require-release` rejection of a test-mode record, and packaged-binary identity.

## 6. Side-effect evidence

```text
$ for bad_version in 0.2.0-1 1.0.0-1 0.10.0-1 0.1.1-1 0.1.0 0.1.0foo-1
      packaging/build-deb.sh --binary /bin/true --version "$bad_version" \
      --out "$T/a" --source-date-epoch 1797199908
error: version '0.2.0-1' does not use the source version '0.1.0' from Cargo.toml: expected '0.1.0-<revision>'
...
$ ls -A "$T/a"
(empty — the directory does not exist)

$ packaging/release/build-release.sh --version 0.2.0-1 --test-mode \
    --preflight-only --out "$T/o" --build-dir "$T/b"
error: version '0.2.0-1' does not use the source version '0.1.0' ...
$ ls -d "$T"/o* 2>/dev/null
(none)
```

Both markers (`dpkg-deb` for `build-deb.sh`, `cargo` for `build-release.sh`) were
absent after a rejected run, which proves the rejection happens before packaging
and before the toolchain probe.

## 7. Regression results

| Check | Command | Result |
|---|---|---|
| Provenance suite | `bash nexus/packaging/release/test-nexus-provenance.sh` | 61 passed, 0 failed, 0 skipped |
| Release-entry suite | `bash nexus/packaging/release/test-build-release.sh` | 44 passed, 0 failed, 0 skipped |
| Packaging suite | `bash nexus/packaging/test-build-deb.sh` | 56 passed, 0 failed, 1 skipped |
| Full tooling target | `make prov-test` | exit 0 |
| Rust unit and integration | `make check` | exit 0; 230 tests passed (159 + 8 + 27 + 8 + 5 + 15 + 8) |
| Lint | `make check` | `lint: python and bash syntax OK` |
| Whitespace | `git diff --check` | clean |

`fmt: SKIPPED (rustfmt is not installed)` and `clippy: SKIPPED (clippy is not
installed)`, exactly as before. Nothing was installed.

The one skip is `non-English locale changelog -- no non-English locale is
installed`, unchanged from Gate C2.

Graphical suites were not run. The change touches two shell scripts and their
tests; it cannot affect how the Rust tests link, build or run, and it adds no
packaging input that the application reads.

## 8. Artifact and tag integrity

| Item | Value | Result |
|---|---|---|
| `nexus/Cargo.toml` | `git diff` empty | unchanged, source version `0.1.0` |
| `nexus/Cargo.lock` | `git diff` empty | unchanged |
| `nexus/src/**` | not in the diff | unchanged |
| `v0.1.0-4` tag object | `316e2bfda5649213e7f5fb8acc3fb4181c1c9f99` | unchanged |
| `v0.1.0-4` peeled target | `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` | unchanged |
| Local tags | `v0.1.0-4` only | `v0.1.0-5` does not exist |
| `0.1.0-4` package | `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214` | byte-identical |
| D1 commit | `0e395f1fec65ea4d3b78d0fbfea2100458fe371b` | unchanged |
| D2 commit | `e1ffe4771178c48513584bbfad2d1f882a40769e` | unchanged |
| Index | 0 staged entries | clean |
| `origin/main` | `db2ede1…` | unchanged |

Worktree after this gate:

```text
 M docs/STATUS.md
 M nexus/packaging/README.md
 M nexus/packaging/build-deb.sh
 M nexus/packaging/release/build-release.sh
 M nexus/packaging/release/test-build-release.sh
 M nexus/packaging/test-build-deb.sh
 M nexus/research/phase-2b.4/M11_2_BUILD_PROVENANCE_FORMAT.md
?? nexus/research/phase-2b.4/M11_2_GATE_D2_PRETAG_REPORT.md
```

No release-mode build ran and no `0.1.0-5` release candidate was generated.

## 9. Consequences for the pending tag

This change is **not** in the D1 commit `0e395f1`, and history must not be
rewritten. The proposed tag target in the D2 pre-tag report,
`0e395f1fec65ea4d3b78d0fbfea2100458fe371b`, therefore no longer contains the
version enforcement. After these changes are committed, the tag target must be
re-proposed against the new commit. The tag name and version proposal
(`v0.1.0-5`, `0.1.0-5`) are unaffected: `0.1.0-5` satisfies the new rule.

Also, disclosure 2 of `M11_2_GATE_D2_PRETAG_REPORT.md` ("the prefix rule is not
implemented") is now false. That report is untracked and was preserved as
instructed; it must be corrected before it is committed.

*Corrected in Gate D2.2:* the D2 pre-tag report now carries a correction note in
its header and at disclosure 2, and its superseded target is marked. The final
tag target is reconciled in `M11_2_GATE_D2_2_FINAL_PRETAG_REPORT.md`.

## 10. Remaining limitations

1. **The upstream version cannot contain a hyphen.** A Cargo pre-release such as
   `1.2.3-alpha.1` is rejected with a clear message, because a hyphen is also the
   Debian revision separator and the prefix test would be ambiguous. Supporting it
   would need an explicit rule. This project has no such version today.
2. **`nexus-provenance` does not read `Cargo.toml`.** The verifier checks
   name/version/architecture agreement inside a produced package, not against the
   source manifest. The invariant is enforced where a package or release is
   produced; a hand-built `.deb` from another tool is outside the tooling's
   control. This is consistent with the policy, which speaks about the packaging
   script.
3. **`nexus-release` (the checksum and signing tool) does not read `Cargo.toml`.**
   It does not build or name a package, so the rule does not apply to it.
4. **TOML is parsed by a section-aware line reader, not a TOML library.** It
   handles the shapes this repository and its fixtures use: a plain `version =`
   key inside `[package]`, with optional spaces, quotes and a trailing comment. A
   multi-line or inline-table `version` inside `[package]` would be read as
   missing and the build would stop, which is the safe direction.
5. **The check compares text, not Debian ordering.** `0.1.0-4ubuntu1` would pass
   the prefix test and is a legal Debian version. That is intended: the rule is
   about honesty of the upstream version, and the revision convention stays as the
   policy defines it.

## 11. Authorization boundary

- No tag was created, moved, deleted or signed.
- No commit was made. Nothing was staged: `git diff --cached` is empty.
- No push occurred.
- No release-mode build ran.
- No package was built for `0.1.0-5`, published or uploaded.
- No version file, `Cargo.toml`, `Cargo.lock`, changelog or packaging metadata was
  modified.
- No runtime application code was modified.
- No system package was installed.
- No existing target directory or artifact was deleted.
- The untracked D2 pre-tag report was preserved unchanged.

**Stopped.** Waiting for explicit authorization before any commit or tag
operation.
