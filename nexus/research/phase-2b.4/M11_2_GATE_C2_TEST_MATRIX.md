# NEXUS M11.2 — Gate C2: Test Matrix

**Date:** 2026-12-14
**Suites:** `nexus/packaging/release/test-nexus-provenance.sh`,
`nexus/packaging/release/test-build-release.sh`,
`nexus/packaging/test-build-deb.sh`
**Result:** 130 cases passed, 0 failed, 1 skipped.
All three suites run from `make check` through the `prov-test` target.

---

## 1. Totals

| Suite | Cases | Passed | Failed | Skipped |
|---|---|---|---|---|
| `test-nexus-provenance.sh` | 61 | 61 | 0 | 0 |
| `test-build-release.sh` | 33 | 33 | 0 | 0 |
| `test-build-deb.sh` | 37 | 36 | 0 | 1 |
| **Total** | **131** | **130** | **0** | **1** |

The skip is `non-English locale changelog — no non-English locale is
installed`. The host has only `C`, `C.utf8` and `en_*` locales. The case is
implemented and would run on a host with another locale. The script pins
`LC_ALL=C`, so the behaviour it guards cannot vary.

Every suite builds its own fixtures in a `mktemp -d` directory with
`umask 077`, removes it on exit, and touches no repository file, no historical
artifact and no user file. The `.deb` fixtures are real packages built with
`dpkg-deb` from a synthetic ELF header; the release suite builds a toy crate in
a disposable Git repository.

---

## 2. `test-nexus-provenance.sh` — 61 cases

### Positive

| Case | What it proves |
|---|---|
| verify succeeds on a well-formed release directory | the baseline fixture verifies |
| verify is repeatable | the tool is deterministic |
| a hidden file in the release directory is ignored | hidden staging leftovers do not break verification |
| write creates provenance.txt | the writer works |
| write --overwrite is allowed | the opt-in path works |
| write leaves the record incomplete | `status` starts as `incomplete` |
| finalize turns incomplete into complete | the only path to `complete` |
| finalize records status complete | the final field value |
| a failed finalize leaves the record incomplete | no misleading success record |
| a clean annotated-tagged record passes `--require-release` | release qualification works end to end in a scratch repository |

### Writer refusals

| Case | Expected |
|---|---|
| write refuses to overwrite provenance.txt | exit 2 |
| write refuses a facts file with a missing field | exit 2 |
| write refuses an unknown facts field | exit 2 |
| write refuses a version that is not a Debian version | exit 2 |
| write refuses an unsupported architecture | exit 2 |
| write refuses a binary name that disagrees with the version | exit 2 |
| write refuses to record status complete | exit 2 |
| finalize refuses a record that is already complete | exit 2 |
| finalize refuses a package that no longer matches | exit 1 |

### Record and manifest integrity

| Case | Expected |
|---|---|
| modified executable is rejected | exit 1 |
| modified package is rejected | exit 1 |
| modified provenance is rejected | exit 1 |
| missing artifact is rejected | exit 1 |
| duplicate manifest entry is rejected | exit 1 |
| malformed manifest line is rejected | exit 1 |
| uppercase or truncated hash is rejected | exit 1 |
| path traversal in the manifest is rejected | exit 1 |
| absolute path in the manifest is rejected | exit 1 |
| unsupported provenance format version is rejected | exit 1 |
| missing mandatory provenance field is rejected | exit 1 |
| short source commit is rejected | exit 1 |
| non-hex source commit is rejected | exit 1 |
| unexpected extra file is rejected | exit 1 |
| binary hash mismatch against provenance is rejected | exit 1 |
| package size mismatch against provenance is rejected | exit 1 |
| duplicate provenance key is rejected | exit 1 |
| wrong provenance format name is rejected | exit 1 |
| incomplete build status is rejected | exit 1 |
| missing manifest is rejected | exit 1 |
| a symlinked artifact is rejected | exit 1 |
| a package with two entries for the executable is rejected | exit 1 |
| missing release directory is a usage error | exit 2 |

### M1 — packaged executable

| Case | Expected |
|---|---|
| a package with a different executable is rejected | exit 1 |
| a package without the expected executable is rejected | exit 1 |
| an executable at an unexpected path is rejected | exit 1 |
| an unreadable package is rejected | exit 1 |

### M2 — version and architecture

| Case | Expected |
|---|---|
| a record version that disagrees with the file names is rejected | exit 1 |
| a record architecture that disagrees with the file names is rejected | exit 1 |
| a malformed version string is rejected | exit 1 |
| package control version that disagrees with the record is rejected | exit 1 |
| package control architecture that disagrees is rejected | exit 1 |
| an executable whose ELF machine disagrees is rejected | exit 1 |
| an executable that is not ELF is rejected | exit 1 |

### M3 — release qualification

| Case | Expected |
|---|---|
| a test-mode record is rejected by `--require-release` | exit 1 |
| a release record without a tag is rejected | exit 1 |
| a lightweight tag is rejected in release verification | exit 1 |
| a dirty worktree is rejected in release verification | exit 1 |
| a record whose commit is not HEAD is rejected | exit 1 |
| a tag that does not peel to the recorded commit is rejected | exit 1 |
| a tag that does not exist is rejected | exit 1 |
| release verification without a repository is rejected | exit 1 |

---

## 3. `test-build-release.sh` — 33 cases

Fixture: a disposable Git repository with `packaging/release/*`,
`packaging/build-deb.sh`, the desktop and icon assets, `LICENSE`, a
`fn main(){}` crate, a `Cargo.lock`, a `rust-toolchain.toml` matching the
installed compiler, `.gitignore` with `target/`, one commit and an annotated
tag `v9.9.9`.

| # | Case | Expected |
|---|---|---|
| 1 | clean tagged source passes the release preflight | exit 0 |
| 2 | preflight writes no output directory | directory absent |
| 3 | test-mode preflight on a tagged clean tree | exit 0 |
| 4 | modified tracked file is rejected | exit 1 |
| 5 | staged addition is rejected | exit 1 |
| 6 | untracked file is rejected | exit 1 |
| 7 | dirty tree cannot produce a release build | exit 1 |
| 8 | refused release build writes no output directory | directory absent |
| 9 | release mode without `--tag` is rejected | exit 1 |
| 10 | missing tag is rejected | exit 1 |
| 11 | lightweight tag is rejected in release mode | exit 1 |
| 12 | tag that does not peel to HEAD is rejected | exit 1 |
| 13 | malformed version is rejected | exit 1 |
| 14 | missing version is rejected | exit 2 |
| 15 | historical version `0.1.0-4` is refused | exit 1 |
| 16 | unsupported architecture is rejected | exit 1 |
| 17 | historical artifact directory `target/deb` is refused | exit 1 |
| 18 | existing output artifact is refused | exit 1 |
| 19 | refused run leaves the existing artifact untouched | bytes unchanged |
| 20 | missing `rust-toolchain.toml` is rejected | exit 1 |
| 21 | toolchain that does not match the pin is rejected | exit 1 |
| 22 | failed build exits nonzero | exit 101 (stub cargo) |
| 23 | failed build leaves no artifact and no provenance | output directory empty |
| 24 | test-mode build produces a verified directory | exit 0 |
| 25–28 | the directory contains the executable, the package, `provenance.txt`, `SHA256SUMS` | present and non-empty |
| 29 | the record states the source state | `source-clean: yes` |
| 30 | the record is not a release candidate | `release-candidate: no` |
| 31 | the published record is complete | `status: complete` |
| 32 | the test-mode record fails release verification | exit 1 |
| 33 | package and executable inside the package agree | exit 0 |

Case 24 is the only one that compiles anything, and it compiles the toy crate.

---

## 4. `test-build-deb.sh` — 37 cases

| # | Case | Expected |
|---|---|---|
| 1 | missing `--version` is a usage error | exit 2 |
| 2 | a missing version writes nothing | output absent |
| 3 | malformed version is rejected | exit 1 |
| 4 | empty epoch is rejected | exit 1 |
| 5 | unsupported architecture is rejected | exit 1 |
| 6 | an invalid argument writes nothing | output absent |
| 7 | historical version `0.1.0-4` is refused | exit 1 |
| 8 | the refused historical version writes nothing | output absent |
| 9 | missing binary is rejected | exit 1 |
| 10 | output path that is a file is rejected | exit 1 |
| 11 | a refused output path is left alone | file unchanged |
| 12 | a new package is built in an empty output directory | exit 0 |
| 13 | the package exists | non-empty |
| 14 | existing package is not overwritten by default | exit 1 |
| 15 | existing package is byte-identical after a refused build | hash unchanged |
| 16 | existing package keeps its size after a refused build | size unchanged |
| 17 | refused build leaves no temporary package | no `.*.tmp.*` |
| 18 | `--overwrite` replaces the package | exit 0 |
| 19 | the package still exists after `--overwrite` | present |
| 20 | `Installed-Size` is the sum of rounded payload sizes | 42 KiB matches |
| 21 | changelog date comes from `SOURCE_DATE_EPOCH` | exact string |
| 22–26 | the control has `Package`, `Version`, `Architecture`, `Installed-Size`, `Depends` | present |
| 27 | control version matches `--version` | match |
| 28 | control architecture matches `--arch` | match |
| 29 | package is byte-identical across tmpfs and ext staging trees | `cmp` equal |
| 30 | package is byte-identical under a different caller locale and timezone | `cmp` equal |
| 31 | non-English locale still gives the C-locale changelog date | skipped here |
| 32 | failing package assembly exits nonzero | exit 1 |
| 33 | failing assembly leaves no file in the output directory | empty |
| 34 | failing assembly with `--overwrite` leaves the old package intact | hash unchanged |
| 35 | non-numeric `SOURCE_DATE_EPOCH` is rejected | exit 1 |
| 36 | `SOURCE_DATE_EPOCH=0` is rejected | exit 1 |
| 37 | a rejected timestamp writes nothing | output absent |

Cases 29 and 30 need two filesystem types. The suite compares
`stat -f -c %T` for `$TMPDIR` and for `nexus/target/test-tmp-deb` (created and
removed by the suite, inside the git-ignored build tree). On this host that is
tmpfs and ext2/ext3, so the cases ran. On a single-filesystem host they print a
skip with the observed type.

---

## 5. Regressions

| Check | Command | Result |
|---|---|---|
| Full gate | `make check` | exit 0 |
| Rust tests | inside `make check` | 230 passed (159 + 8 + 27 + 8 + 5 + 15 + 8) |
| Formatting | `make app-fmt` | `SKIPPED (rustfmt is not installed)` |
| Lints | `make app-lint` | `SKIPPED (clippy is not installed)` |
| Syntax | `make lint` | `python and bash syntax OK`, including the new suites |
| Type check | `cargo check --locked --all-targets` | no errors |
| WebKit graphical | `DISPLAY=:0 cargo test --locked --test webkit_graphical -- --ignored --test-threads=1` | 37 passed, exit 0 |
| Chromium graphical | `DISPLAY=:0 cargo test --locked --test chromium_graphical -- --ignored --test-threads=1` | all tests passed, exit 0 |
| Real test-mode build | `build-release.sh --version 0.1.0-6 --test-mode` | exit 0, verified |

`rustfmt` and `clippy` are still not installed. Nothing was installed. The two
graphical suites print their own summary lines instead of the usual libtest
`test result:` line; their exit status is the contract and both exited 0.

---

## 6. Coverage gaps that remain

| Gap | Why it is acceptable |
|---|---|
| No release-mode end-to-end build | no commit or tag was authorized; the release path is covered by preflight, negative cases and the test-mode build |
| No cross-host package comparison | only one host is available |
| No non-English locale measurement | not installed; the script pins `LC_ALL=C` |
| No signed-manifest test | signing is M11.4 |
| `--overwrite` and `--allow-historical` are tested for behaviour, not for policy | they are documented escape hatches |
