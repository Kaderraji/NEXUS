# NEXUS M11.2 — Gate C2: Release Tooling Hardening

**Date:** 2026-12-14
**Mode:** local implementation and testing. Nothing committed, staged, tagged,
built in release mode, signed, pushed or published.
**Repository:** `Kaderraji/NEXUS`
**Baseline `HEAD` / `origin/main`:** `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc`
**Existing release:** tag `v0.1.0-4` object `316e2bfda5649213e7f5fb8acc3fb4181c1c9f99`,
peels to `d3ec8b9ede75de99d5b8c69424f50cde223a57b6`
**Existing package:** `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214`
**Gate verdict:** **PASS**

---

## 1. Verdict

Every finding from `M11_2_GATE_C1_IMPLEMENTATION_REVIEW.md` is fixed and has a
regression test. No new Critical or High defect was introduced.

The release workflow now refuses to overwrite anything that exists, refuses a
package whose payload is not the recorded executable, refuses a record whose
version or architecture disagrees with its own file names or with the Debian
control metadata, refuses a test-mode record as a release, and writes
`status: complete` only after the whole directory, including the `.deb`
payload, has verified.

Evidence in one line: `make check` exits 0 with 230 Rust tests, 130 release
tooling cases, and 1 documented skip; the published package and the tag are
unchanged.

Two limits remain, and neither is a defect: cross-host reproducibility is still
untested, and one locale case skips because the host has no non-English locale.
Both are listed in §11.

---

## 2. Baseline verification

| Check | Expected | Observed | Result |
|---|---|---|---|
| Repository | `Kaderraji/NEXUS` | same remote | match |
| Branch | — | `feat/phase-1-foundation` | — |
| `HEAD` | `db2ede13…5a35d7cdc` | same | match |
| `origin/main` | `db2ede13…` | same | match |
| Tag object | `316e2bfd…` | `316e2bfda5649213e7f5fb8acc3fb4181c1c9f99`, type `tag` | match |
| Tag peeled | `d3ec8b9` | `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` | match |
| Package | `92a4b9ee…a354214` | same | match |
| Index | empty | empty | match |

The worktree held the uncommitted M11.2 material (Gate A audit, Gate B
implementation, Gate B reports, Gate C1 review). No unexpected tracked or
staged change was present, so the work continued.

---

## 3. Resolution matrix

### H1 — package overwrite protection

| Item | Content |
|---|---|
| Root cause | `build-deb.sh` never checked whether `$PACKAGE` existed, `dpkg-deb --build` overwrites, and the defaults were `VERSION=0.1.0-4` plus `OUT=target/deb`. One plain run replaced the published package. |
| Changed files | `nexus/packaging/build-deb.sh`, `nexus/packaging/README.md` |
| Correction | `--version` is now required and validated as a Debian version; there is no default. `0.1.0-4` is refused unless `--allow-historical`. An existing `.deb` is refused unless `--overwrite`. The output path is checked *before* anything is created. The package is built into a hidden `.<name>.tmp.<pid>` file and moved into place only on success, with a re-check before the move. The trap removes the temporary file. |
| Regression test | `test-build-deb.sh`: missing version, malformed version, empty epoch, unsupported architecture, historical version, missing binary, output path that is a file, existing package refused, byte-identity after refusal, no temporary file left, explicit `--overwrite`, failed assembly leaves no file, failed assembly with `--overwrite` leaves the old package intact. |
| Result | 14 of the 36 packaging cases cover this. All pass. |
| Residual limitation | `--overwrite` and `--allow-historical` exist and are opt-in. They are deliberate escape hatches, not defaults. A user who types them can still replace an artifact. |

### H2 — filesystem-independent `Installed-Size`

| Item | Content |
|---|---|
| Root cause | `Installed-Size: $(du -k -s "$STAGE")` measured allocated blocks on the filesystem that held `$TMPDIR`, so the value changed with the filesystem and was recorded nowhere. |
| Changed files | `nexus/packaging/build-deb.sh`, `nexus/packaging/README.md` |
| Correction | The value is computed from payload file sizes: `find` over the staging tree with `DEBIAN/` pruned, each regular file rounded up to a whole KiB, each symlink counted by its target path length, summed in `awk`. No `du`, no block allocation, no filesystem dependence, no `$TMPDIR` dependence. The payload list is sorted implicitly by the sum, and the value is a plain integer that is validated before it is written. |
| Regression test | `test-build-deb.sh`: the control value equals the recomputed sum of rounded payload sizes; and the whole `.deb` is byte-identical when the staging tree is on tmpfs and on an ext filesystem, and under a different caller locale and timezone. |
| Result | Real payload measured on this host: `du` gives 2708 KiB on tmpfs and 2756 KiB on the ext filesystem — a 48 KiB difference that used to reach `DEBIAN/control`. The new method records 2693 KiB from the same payload, and the package hash is identical on both filesystems. |
| Residual limitation | Debian's `Installed-Size` is an estimate. Per-file rounding up matches `du --apparent-size -k`; a tool that rounds the total instead would produce a slightly smaller number. The method is documented in the script header. Sparse files count their apparent size, symlinks count their target length; the current payload has neither. |

### M7 — locale-independent changelog

| Item | Content |
|---|---|
| Root cause | `date -u -R` localises day and month names, and `build-deb.sh` did not pin the locale, so the changelog bytes depended on the caller. |
| Changed files | `nexus/packaging/build-deb.sh` |
| Correction | `export LC_ALL=C` and `export TZ=UTC` at the top of the script, before anything formats a date. `SOURCE_DATE_EPOCH` remains the only timestamp source; there is still no wall-clock fallback, and `SOURCE_DATE_EPOCH=0` is now rejected explicitly. |
| Regression test | `test-build-deb.sh`: the changelog date equals `Sun, 13 Dec 2026 22:11:48 +0000` for `SOURCE_DATE_EPOCH=1797199908`; the whole package is byte-identical under `LC_ALL=C TZ=UTC` and `LC_ALL=C.UTF-8 TZ=Asia/Tokyo`; a non-English locale case is present and skips with a printed reason when no such locale is installed. |
| Result | Pass, and the cross-locale package comparison passes byte for byte. |
| Residual limitation | The non-English locale case could not run here: only `C`, `C.utf8` and `en_*` locales exist on this host. The skip is printed. The fix makes the case moot, because the script no longer reads the caller's locale. |

### M1 — packaged binary identity

| Item | Content |
|---|---|
| Root cause | The verifier hashed the `.deb` but never opened it, so a package built from a different binary verified. |
| Changed files | `nexus/packaging/release/nexus-provenance` |
| Correction | `verify` reads the package with `dpkg-deb -f` for control metadata and with `dpkg-deb --fsys-tarfile` into Python's `tarfile` for the payload. The package is never installed and no tree is extracted. Every member path is checked for absolute paths, `..` and control characters; any member named `nexus` outside `usr/bin/nexus` is rejected; the `usr/bin/nexus` entry must be a regular file, not a symlink or hard link, must appear exactly once, and its bytes are copied into a private temporary directory, hashed, size-checked and ELF-checked against the record. The temporary directory is removed in a `finally` block. |
| Regression test | `test-nexus-provenance.sh`: different binary inside the package, missing executable, executable at an unexpected path, two entries for the executable (repacked with `ar` and `tar`), truncated package, read failure. |
| Result | 6 new negative cases pass. On the real artifact the payload hash equals `binary-sha256` and the packaged size equals `binary-size`. |
| Residual limitation | The payload path is fixed at `usr/bin/nexus`, which matches the package layout. A future layout change needs that constant updated. Duplicate detection is on the tar member list, so it works on any compression that `dpkg-deb` understands. |

### M2 — version and architecture consistency

| Item | Content |
|---|---|
| Root cause | `version` and `architecture` were free text that nothing compared with the file names or the package. |
| Changed files | `nexus/packaging/release/nexus-provenance`, `nexus/packaging/release/build-release.sh`, `nexus/packaging/build-deb.sh` |
| Correction | Both scripts add the same Debian version validation (optional epoch without a leading zero, upstream starting with a digit, optional revision). The writer refuses facts whose names disagree with `version`/`architecture`. The verifier requires `binary-file == nexus_<version>_<architecture>` and `package-file == nexus-desktop_<version>_<architecture>.deb`, requires `architecture` to be one of `amd64`, `arm64`, `armhf`, `i386`, requires the executable's ELF `e_machine` to match, requires `dpkg-deb -f` `Package`/`Version`/`Architecture` to match the record, and requires the packaged executable to be the same ELF machine. No substring matching is used. |
| Regression test | `test-nexus-provenance.sh`: record version vs file names, record architecture vs file names, malformed version, control version mismatch, control architecture mismatch, ELF machine mismatch, non-ELF executable. Plus the writer's own rejections. |
| Result | 8 new cases pass. |
| Residual limitation | The architecture table covers the four targets this project builds. Another target needs one line in `ELF_MACHINE`. The ELF check reads only the header, which is what the field claims; it does not prove the code inside runs on that machine. |

### M3 — release-qualified provenance

| Item | Content |
|---|---|
| Root cause | `verify` accepted a test-mode record, so a consumer could not distinguish it from a release. |
| Changed files | `nexus/packaging/release/nexus-provenance`, `nexus/packaging/release/build-release.sh`, `nexus/packaging/README.md` |
| Correction | `verify --require-release [--repo DIR]` adds: `source-clean: yes`, `release-candidate: yes`, `source-tag` present, tag resolvable through `refs/tags/`, tag object type `tag` (annotated), tag peeling to `source-commit`, `HEAD` of the repository equal to `source-commit`, and an empty `git status --porcelain --untracked-files=all`. `build-release.sh` passes the flag for a release-mode build and points it at the source root. Without the flag, `verify` prints a note that the record is not a release candidate. |
| Regression test | `test-nexus-provenance.sh`: test-mode record rejected, no tag rejected, lightweight tag rejected, tag on another commit rejected, `HEAD` mismatch rejected, missing tag rejected, clean annotated record accepted, repository missing rejected. `test-build-release.sh`: the test-mode record from a real build fails `--require-release`. |
| Result | 8 new cases pass, including one positive release-qualification case in a scratch repository. |
| Residual limitation | The check trusts the local tag object. It proves the tag points at the commit; it does not prove the tag is the one the project published, which needs the signature work of M11.4. |

### M4 — automated release-entry tests

| Item | Content |
|---|---|
| Root cause | No test covered `build-release.sh`; the clean-source and tag rules were verified by hand once. |
| Changed files | `nexus/packaging/release/build-release.sh` (`--preflight-only`), `nexus/packaging/release/test-build-release.sh` (new), `Makefile` |
| Correction | The entry point gained `--preflight-only`, which runs every rule — repository, clean source, tag type and target, version, architecture, toolchain pin, output paths, existing artifacts — and exits 0 without building or writing anything. The new suite builds a disposable Git repository with a toy crate, the real tooling and the real packaging assets, and drives 33 cases through it. |
| Regression test | The suite itself, wired into `make check` through `prov-test`. |
| Result | 33 passed, 0 failed, 0 skipped. |
| Residual limitation | The suite copies `/bin/true`-style assets and needs `cargo`, `dpkg-deb` and `dpkg-shlibdeps`; it fails loudly if one is missing. It builds a toy crate once (a `fn main(){}` binary) to exercise the full test-mode path; it does not build the NEXUS application. |

### M5 — completion-state ordering

| Item | Content |
|---|---|
| Root cause | `status: complete` was written before the manifest existed and before verification ran, and `incomplete` was never written. |
| Changed files | `nexus/packaging/release/nexus-provenance` (`write` records `incomplete`, new `finalize`), `nexus/packaging/release/build-release.sh` (staging directory and publication) |
| Correction | `write` refuses any status other than `incomplete`. `finalize` verifies everything except the status first, then rewrites the record with `status: complete`, rebuilds `SHA256SUMS`, and verifies the whole directory again. `build-release.sh` produces all four files in a hidden `.staging.<pid>` directory inside the output directory, finalizes there, and only then moves the files into place and verifies again. A failed run removes its staging directory; a failure after publication removes its own published files. |
| Regression test | `test-nexus-provenance.sh`: `write` leaves the record incomplete, `write` refuses `complete`, `finalize` completes, `finalize` refuses an already-complete record, a failed `finalize` leaves the record incomplete. `test-build-release.sh`: a stub `cargo` makes the build fail and the output directory stays empty; a dirty tree writes nothing; the successful test-mode build publishes `status: complete` only after verification. |
| Result | 6 provenance cases and 3 release-entry cases pass. |
| Residual limitation | The final post-publication verification is a second full pass over the published files. It is cheap (about 4 MB of hashing) and is the only thing that can catch a rename that changed a mode or a symlink. |

### M6 — explicit annotated tag requirement

| Item | Content |
|---|---|
| Root cause | Release mode accepted a build with no tag at all, and accepted any ref that peeled to `HEAD`. |
| Changed files | `nexus/packaging/release/build-release.sh` |
| Correction | In release mode `--tag` is required. The name is validated, resolved through `refs/tags/`, `git cat-file -t` must report `tag`, and the peeled commit must equal `HEAD`. Test mode may omit the tag, and then records `source-tag: none`. The script never creates, moves or deletes a tag; no `git tag` call exists in it. |
| Regression test | `test-build-release.sh`: release mode without `--tag`, missing tag, lightweight tag, tag that peels to another commit, wrong toolchain, missing `rust-toolchain.toml`. |
| Result | All pass. |
| Residual limitation | An annotated tag is not a signed tag. Requiring a signature belongs to M11.4. |

---

## 4. Files changed

New:

* `nexus/packaging/release/test-build-release.sh`
* `nexus/packaging/test-build-deb.sh`

Modified:

* `nexus/packaging/build-deb.sh` — H1, H2, M7, umask and staging modes
* `nexus/packaging/release/nexus-provenance` — M1, M2, M3, M5
* `nexus/packaging/release/build-release.sh` — M2, M3, M4, M5, M6
* `nexus/packaging/release/test-nexus-provenance.sh` — real `.deb` fixtures and 31 new cases
* `Makefile` — `prov-test` runs all three suites; lint covers `packaging/*.sh`
* `nexus/packaging/README.md` — the new rules and the deterministic `Installed-Size`
* `nexus/research/phase-2b.4/M11_2_BUILD_PROVENANCE_FORMAT.md` — `finalize`, verifier steps 11–13, release rules, remap order
* `nexus/research/phase-2b.4/M11_2_REPRODUCIBILITY_RESULTS.md` — repeat recipe and the new measurements
* `docs/STATUS.md` — Gate C1 and Gate C2 entries

Unchanged: `nexus/packaging/release/nexus-release`
(`adbedfc11786490932a310aa7956c9b2181801adbd9ea2c7a357626cf60ef6c3`), every M10
and M11.1 report, the `0.1.0-4` package, the tag, the Rust sources and the
dependencies.

---

## 5. Test counts and results

| Suite | Cases | Result | Command |
|---|---|---|---|
| Provenance writer/verifier | 61 | 61 passed | `bash nexus/packaging/release/test-nexus-provenance.sh` |
| Release entry point | 33 | 33 passed | `bash nexus/packaging/release/test-build-release.sh` |
| Packaging script | 37 | 36 passed, 1 skipped | `bash nexus/packaging/test-build-deb.sh` |
| Rust unit and integration | 230 | 230 passed | `make check` |
| WebKit graphical | 37 | 37 passed (suite prints `37 test(s) passed`) | `DISPLAY=:0 cargo test --locked --test webkit_graphical -- --ignored --test-threads=1` |
| Chromium graphical | 1 suite | all tests passed, exit 0 (suite prints `chromium_graphical: all tests passed`) | `DISPLAY=:0 cargo test --locked --test chromium_graphical -- --ignored --test-threads=1` |

`make check` exits 0. `rustfmt` and `clippy` print `SKIPPED (not installed)`,
exactly as before; nothing was installed.

The one skip is `non-English locale changelog — no non-English locale is
installed`. It is not silent.

The full matrix is in `M11_2_GATE_C2_TEST_MATRIX.md`.

---

## 6. Package overwrite evidence

```text
$ packaging/build-deb.sh --binary /bin/true --version 1.2.3 --out $OUT --source-date-epoch 1797199908
package:  $OUT/nexus-desktop_1.2.3_amd64.deb
sha256:   278a0973…6d
$ packaging/build-deb.sh --binary /bin/true --version 1.2.3 --out $OUT --source-date-epoch 1797199908
error: refusing to overwrite the existing package $OUT/nexus-desktop_1.2.3_amd64.deb (use --overwrite)
(exit 1)

$ sha256sum $OUT/nexus-desktop_1.2.3_amd64.deb   # unchanged
278a0973…6d
$ find $OUT -name '.*tmp*'                        # no partial file
(no output)
```

The same test runs against the historical name: `--version 0.1.0-4` exits 1
before the output directory is created, so the published package cannot be
replaced by a plain run. `test-build-deb.sh` asserts byte identity, not just the
exit code.

The real `target/deb/nexus-desktop_0.1.0-4_amd64.deb` still hashes to
`92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214`.

---

## 7. Installed-Size determinism evidence

Same payload, three measurements, one host:

| Measurement | Value |
|---|---|
| `du -k -s` on a tmpfs staging tree (the old method) | 2708 KiB |
| `du -k -s` on an ext filesystem staging tree (the old method) | 2756 KiB |
| `Installed-Size` in the package built by the new method | 2693 KiB |

The 48 KiB difference is the old bug: it went straight into `DEBIAN/control` and
changed the `.deb` bytes with no other difference.

The new method is verified twice in `test-build-deb.sh`:

1. The control value equals the sum of `ceil(size/1024)` over the payload
   regular files, recomputed from the package itself.
2. A package built with `TMPDIR` on tmpfs and the same package built with
   `TMPDIR` on an ext filesystem are byte-identical (`cmp -s`), and the same
   holds under a different caller locale and timezone.

---

## 8. Binary and package identity

Real test-mode build of `0.1.0-6` from `db2ede13…` with the hardened tooling:

```text
executable   nexus_0.1.0-6_amd64                    fd96b723…75a37  2,749,576 bytes
package      nexus-desktop_0.1.0-6_amd64.deb        c4dc53c1…7f7c6    973,434 bytes
packaged     usr/bin/nexus inside the .deb          fd96b723…75a37  2,749,576 bytes
control      Package nexus-desktop, Version 0.1.0-6, Architecture amd64
Installed-Size  2693
embedded paths  checkout=0 home=0 cargo-home=0
provenance   status: complete, source-clean: no, release-candidate: no
```

The executable is byte-identical to the Gate B build (`fd96b723…`), which is the
expected result: only tooling and packaging changed, not the Rust source or the
compiler flags. The package hash differs from the `0.1.0-5` test package because
the version string and the new `Installed-Size` both change the control file.

`verify --require-release` rejects this directory (exit 1), because the record
says `release-candidate: no`. That is the intended behaviour for a test-mode
build.

---

## 9. Release-tag enforcement results

| Case | Result |
|---|---|
| Release mode with no `--tag` | exit 1, `release mode needs --tag` |
| Tag does not exist | exit 1, `tag '…' does not exist locally` |
| Lightweight tag | exit 1, `release mode needs an annotated tag; 'light9' is commit` |
| Annotated tag on an older commit | exit 1, `peels to …, not HEAD …` |
| Annotated tag on `HEAD`, clean tree | preflight exit 0 |
| Test mode with no tag | exit 0, records `source-tag: none` |
| Test mode with an annotated tag on `HEAD` | exit 0 |
| Tag verification in the record (`--require-release`) | rejects `none`, lightweight, moved, missing and `HEAD` mismatch |
| Script creates or moves a tag | never; the script contains no `git tag` call and the test repository's tag list is unchanged after every run |

---

## 10. Completion-state failure tests

| Injection point | Observed result |
|---|---|
| `cargo` fails (stub exits 101) | exit nonzero, output directory empty, no `provenance.txt` |
| `dpkg-deb` fails during packaging | exit nonzero, no `.deb`, no hidden temporary file |
| `dpkg-deb` fails with an existing package present | exit nonzero, the existing package keeps its bytes |
| Package changed after `write` | `finalize` refuses, record stays `incomplete` |
| Record already complete | `finalize` refuses with a usage error |
| Published directory fails verification | the run removes its own four files and exits nonzero |
| Dirty tree in release mode | exit 1 before any write; the output directory is not created |
| Existing output artifact | exit 1 before any write; the artifact keeps its bytes |

---

## 11. Remaining limitations

1. **Cross-host reproducibility is untested.** Only one host (Ubuntu 26.04) was
   used. The package is now independent of the staging filesystem and the
   caller locale, but a different `rustc` package, C library or `dpkg-deb`
   version is untested. The record captures those versions.
2. **One locale case skipped** because no non-English locale is installed here.
   The script pins `LC_ALL=C`, so the case cannot fail in practice.
3. **The tag is not signed.** `--require-release` proves the tag points at the
   commit; it does not prove who made the tag. That is M11.4.
4. **`--overwrite` and `--allow-historical` exist.** They are opt-in and
   documented. A release procedure should not use them.
5. **The `Installed-Size` convention** is per-file round-up. A different tool
   using total round-up would differ by a few KiB. It is documented.
6. **The payload path** `usr/bin/nexus` is a constant in the verifier. A layout
   change needs one edit.
7. **No release-mode build was run**, by design. The release path is proven by
   preflight, by negative cases and by a test-mode end-to-end build.

---

## 12. Recommended next gate

**Gate C3 — committed release qualification.**

1. Commit the reviewed tooling in small atomic commits (no AI attribution).
2. Create the next annotated tag on that commit.
3. Run `build-release.sh --version <next> --tag <tag>` in the intended Noble
   environment.
4. Run `nexus-provenance verify --require-release --repo <root>` on the result.
5. Compare the package with a second build on a second host, and record the
   result without claiming more than it shows.

Signing and publication stay in M11.4.

## 13. Authorization statement

Nothing was committed, staged, tagged, pushed, signed or published. No
release-mode build ran. The historical package
`nexus-desktop_0.1.0-4_amd64.deb` still hashes to
`92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214`, the tag
object is still `316e2bfda5649213e7f5fb8acc3fb4181c1c9f99` peeling to
`d3ec8b9ede75de99d5b8c69424f50cde223a57b6`, `HEAD` is still
`db2ede13fd3519b3e6fafa53d15891f5a35d7cdc`, `nexus-release` is byte-identical
to its committed form, and every M10 and M11.1 report is unchanged. The only
new artifacts are the local, git-ignored test-mode build under
`nexus/target/provenance/c2/out`, which is marked `release-candidate: no` and
must not be published.
