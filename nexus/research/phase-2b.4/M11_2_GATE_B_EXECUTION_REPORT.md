# NEXUS M11.2 — Gate B: Build Provenance Implementation

**Date:** 2026-12-13
**Mode:** implementation, local repository only. Nothing committed, staged or
pushed.
**Repository:** `Kaderraji/NEXUS` (public)
**Baseline:** `main` = `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc`
**Existing release:** tag `v0.1.0-4` → `d3ec8b9`, package
`92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214`
(unchanged, confirmed at the end)
**Gate verdict:** **CONDITIONAL**

---

## 1. Verdict and why it is not PASS

Every acceptance item in the Gate B brief is implemented and tested, and the
two-build experiment produced **byte-identical** executable and package. The
gate is CONDITIONAL for two bounded reasons:

1. **The release path was never run end to end on a clean source.** No commit
   was authorized, so the tree is dirty by design. The release mode was verified
   by refusal, and the actual artifacts come from `--test-mode`, whose record
   says `source-clean: no` and `release-candidate: no`. A release-mode build
   needs the implementation committed and a tag that peels to it.
2. **Reproducibility was shown on one host only.** Cross-machine and
   cross-distribution byte identity is untested, and this host is Ubuntu 26.04,
   not the Noble build environment of `0.1.0-4`.

The workflow works; the evidence is complete for what it claims; no artifact
can misrepresent its build. Publishing is still not authorized and not done.

## 2. Implementation summary

| Component | File | What it does |
|---|---|---|
| Toolchain pin | `nexus/rust-toolchain.toml` | pins `1.93.1`; the build refuses a different `rustc` |
| Clean-source entry point | `nexus/packaging/release/build-release.sh` | refuses dirty source, builds, packages, records, verifies |
| Provenance writer/verifier | `nexus/packaging/release/nexus-provenance` | writes `provenance.txt`, verifies the whole release directory, fails closed |
| Negative tests | `nexus/packaging/release/test-nexus-provenance.sh` | 30 cases, including all 11 required negative cases |
| Packaging | `nexus/packaging/build-deb.sh` | `SOURCE_DATE_EPOCH` for changelog, payload mtimes, archive members; no wall clock |
| Build gate | `Makefile` | `prov-test` added to `check`; new scripts in `lint` |
| Docs | `nexus/packaging/README.md` | documents the provenanced release flow and its limits |

`build-release.sh` reuses `build-deb.sh` (no duplicated package assembly) and
`nexus-release` (the existing deterministic manifest tool). No runtime code, no
dependency and no package metadata changed.

### Release mode rules (verified by a refused run)

* non-empty index → refused;
* modified tracked file → refused;
* any untracked file → refused;
* `--tag` that does not peel to `HEAD` → refused;
* `rustc` different from the pin → refused;
* version `0.1.0-4` → refused;
* output directory `target/deb` or an existing artifact → refused.

Observed refusal (exit 1):

```text
 M nexus/packaging/build-deb.sh
?? nexus/packaging/release/build-release.sh
...
error: release mode needs a clean index and a clean worktree (no modified, staged or untracked files)
```

## 3. Files changed

New:

* `nexus/rust-toolchain.toml`
* `nexus/packaging/release/build-release.sh`
* `nexus/packaging/release/nexus-provenance`
* `nexus/packaging/release/test-nexus-provenance.sh`
* `nexus/research/phase-2b.4/M11_2_BUILD_PROVENANCE_FORMAT.md`
* `nexus/research/phase-2b.4/M11_2_GATE_B_EXECUTION_REPORT.md`
* `nexus/research/phase-2b.4/M11_2_REPRODUCIBILITY_RESULTS.md`

Modified:

* `nexus/packaging/build-deb.sh`
* `nexus/packaging/README.md`
* `Makefile`
* `docs/STATUS.md`

Not modified: the Gate A report, any runtime source file, `Cargo.toml`,
`Cargo.lock`, the `0.1.0-4` package and the tag.

## 4. Build command and source

```sh
cd nexus
packaging/release/build-release.sh --version 0.1.0-5 --test-mode \
    --out nexus/target/provenance/a/out \
    --build-dir nexus/target/provenance/a/build
```

The cargo command recorded in the artifact is `cargo build --release --locked`
with `CARGO_TARGET_DIR` set and `RUSTFLAGS`/`CFLAGS` carrying the remaps.

| Field | Value |
|---|---|
| Source commit | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` |
| Source tree | `87e1c93dc699c2c0744ff2f9d328e38fba959b57` |
| Tag | `none` (test build; no tag created) |
| `Cargo.toml` | `3044c8f96a70e0875fed1c905eeaec43046cb3a21370c66db1c7c6bc66065a89` |
| `Cargo.lock` | `6ca082a2fb5d4b666f1dcbdd6776d285810c1c9bd7755263df819448a249cb3b` |
| `rust-toolchain.toml` | `nexus/rust-toolchain.toml` |

The record also lists every dirty path in `source-untracked`, so the artifact
states exactly which files were not committed.

## 5. Toolchain and environment recorded

| Item | Value |
|---|---|
| rustc | 1.93.1 (`01f6ddf7588f42ae2d7eb0a2f21d44e8e96674cf`, 2026-02-11) |
| cargo | 1.93.1 (`083ac5135`, 2025-12-15) |
| Toolchain channel (pin) | `1.93.1` |
| Target triple | `x86_64-unknown-linux-gnu` |
| Profile / features | `release`, default (no optional features) |
| OS | Ubuntu 26.04.1 LTS, kernel 7.0.0-44-generic, x86_64 |
| C compiler | `cc (Ubuntu 15.2.0-16ubuntu1) 15.2.0` |
| Linker | GNU ld (GNU Binutils for Ubuntu) 2.46 |
| GTK4 / libadwaita | 4.22.4 / 1.9.1 |
| GLib / WebKitGTK / SQLite | 2.88.0 / 2.52.6 / 3.46.1 |
| `dpkg-deb` | 1.23.7 |

These are host values, not the Noble environment of `0.1.0-4`. The record says
so, and the resulting `Depends` line differs: on 26.04 `dpkg-shlibdeps` adds
`libcairo2`, `libpango-1.0-0` and `libgdk-pixbuf-2.0-0` and warns that they are
unused. This is an environment effect, not a provenance defect; it is one more
reason the release build must run in the intended environment.

## 6. Timestamp normalisation

* `SOURCE_DATE_EPOCH = 1797199908` = `2026-12-13T22:11:48Z`, the `HEAD` commit
  time (`source-date-epoch-source: source commit time`).
* `build-deb.sh` uses it for the changelog trailer
  (`Sun, 13 Dec 2026 22:11:48 +0000`), for every staged file mtime, and exports
  it so `dpkg-deb` stamps all three `ar` members with it.
* No wall clock enters the package, and there is no fallback: an unresolvable
  value stops the script with exit 1.
* Result: two builds started three minutes apart produce the same changelog
  date and the same `ar` timestamps `2026-12-13 22:11`.

Limitation: `dpkg-deb` honours `SOURCE_DATE_EPOCH` on this version (1.23.7);
older `dpkg-deb` would still stamp the current time. The provenance record keeps
the exact tool version, so the limitation is visible.

## 7. Path remapping results

Measured with `strings` on the produced executable:

| Prefix | Count |
|---|---|
| `/home/derka` (the build home) | 0 |
| `/home/user/.cargo` (the previous leak) | 0 |
| source checkout path | 0 |
| build directory | 0 |
| `/tmp` | 0 |
| `/cargo/...` (normalised registry) | 422 |
| `/build/rustc-1.93-DHHnHq/rustc-1.93-1.93.1+dfsg/...` | 44 |

The first `0.1.0-5` build still leaked `/home/user/.cargo/...` 422 times. The
cause was measured, not guessed: rustc applies the **last** matching
`--remap-path-prefix`, and `HOME=/home/derka/freebuff3` was remapped after the
more specific `$HOME/.cargo` rule. The Cargo registry paths come from that home.
The rule order now puts the broad home rule first and the specific rules last;
the rebuild has zero home paths.

The 44 remaining paths are the Ubuntu `rustc` package's own build directory,
baked into its precompiled `libstd` metadata. No remap at this compilation can
rewrite them. This is stated as an observed limit, not as "all paths removed".

## 8. Provenance and checksum verification

`nexus-provenance verify` on the produced directory (run by the build script
and again by hand):

```text
FORMAT: nexus-build-provenance version 1
SOURCE: commit db2ede13fd3519b3e6fafa53d15891f5a35d7cdc
MANIFEST: 3 entries, exact expected set
CHECKSUMS: VALID (3 artifacts)
BINARY:  nexus_0.1.0-5_amd64  fd96b723...75a37  2749576 bytes
PACKAGE: nexus-desktop_0.1.0-5_amd64.deb  3cd88440...dbc86  973412 bytes
RESULT: PASS
```

`test-nexus-provenance.sh`: **30 passed, 0 failed**. It covers all required
negative cases — modified executable, modified package, modified provenance,
missing file, duplicate manifest entry, malformed line, path traversal,
unsupported format version, missing mandatory field, invalid source commit,
unexpected extra file — plus absolute paths, uppercase hashes, wrong binary
hash, wrong package size, duplicate provenance key, wrong format name,
incomplete status, missing manifest, symlinked artifact and writer misuse.

The packaged binary was extracted and hashed independently:
`fd96b723ac6cdb307af0980717d38412d78477b5747c7dd4edb454b875f75a37`, equal to
the recorded executable. The package's internal `md5sums` verify for all six
payload files, the `DEBIAN/` member holds only `control` and `md5sums`, and
there is no maintainer script.

## 9. Repeat-build comparison

Full detail in `M11_2_REPRODUCIBILITY_RESULTS.md`. Summary:

| Output | Build A | Build B |
|---|---|---|
| Executable SHA-256 | `fd96b723…75a37` | identical |
| ELF Build ID | `681523ca8774ec737779e3c4219f06fcfb5128d5` | identical |
| Package SHA-256 | `3cd88440…dbc86` | identical |

The builds used different absolute build directories and output directories.
Only `provenance.txt` and `SHA256SUMS` differ, because they name the build
directory and the wall-clock start and end. No shipped byte differs.

Reproducibility level demonstrated: **byte-identical on one host, same
environment**. Cross-host and third-party reproducibility are untested.

## 10. Regression results

| Check | Result |
|---|---|
| `cargo check --locked --all-targets` | exit 0 |
| `cargo build --release --locked` | exit 0 |
| `cargo test --locked` | **230 passed** (159 lib + 8 + 27 + 8 + 5 + 15 + 8) |
| `make check` | exit 0; `prov-test` 30/30; `lint` OK |
| `rustfmt` / `clippy` | **SKIPPED** — not installed; the skip is printed |
| `webkit_graphical -- --ignored` | **37 of 37 passed** on `:0` |
| `chromium_graphical -- --ignored` | **27 of 27 passed** on `:0` |
| Packaging validation | `dpkg-deb --info`/`--contents` OK, `md5sums -c` OK, no maintainer scripts |

No test was weakened or skipped to get a green result. The two graphical suites
were run explicitly with `--ignored` because their custom harness prints
"37 graphical tests skipped" otherwise; that skip message is preserved as
behaviour, not hidden.

## 11. New local artifacts (not published, not a release)

Directory `nexus/target/provenance/a/out` (git-ignored):

| File | Size | SHA-256 |
|---|---|---|
| `nexus_0.1.0-5_amd64` | 2,749,576 | `fd96b723ac6cdb307af0980717d38412d78477b5747c7dd4edb454b875f75a37` |
| `nexus-desktop_0.1.0-5_amd64.deb` | 973,412 | `3cd88440385866c54082ecede79fd4465125fbc7b644437c9e044616201dbc86` |
| `provenance.txt` | 3,035 | `c3d063eccc5695760408bac4640af6e8b9081a02afa6718166508a9630a3033e` |
| `SHA256SUMS` | 265 | `4b93c555b4de17f667c44f82476b306c4092ecfb644590769c2fa50f537ad34c` |

These are **test artifacts**. `provenance.txt` says `release-candidate: no`,
`source-clean: no`, and lists the uncommitted paths. They must not be
published and are not a new release.

## 12. Unchanged state

* `v0.1.0-4` still annotated, object
  `316e2bfda5649213e7f5fb8acc3fb4181c1c9f99`, peeling to `d3ec8b9`.
* `target/deb/nexus-desktop_0.1.0-4_amd64.deb` still
  `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214`.
* No package was rebuilt, replaced or deleted.
* Nothing is committed, staged or pushed. `git status` shows only the
  modification and new files listed in §3.
* Visibility, remotes, branches and refs unchanged. No release key was created,
  no artifact signed, no upload performed.

## 13. Remaining risks and limits

1. **Release mode untested with real input.** It refuses correctly, but a clean
   tagged run has not happened. That is the first step after commit
   authorization.
2. **One-host reproducibility.** A second host, or a Noble container, is needed
   before any "reproducible" wording.
3. **Environment mismatch.** This host is 26.04; the historical and intended
   release environment is Noble 24.04. A release build must be made there, with
   its own recorded versions.
4. **44 std paths remain** from the distro `rustc`. They are stable per
   toolchain but not removable here.
5. **`provenance.txt` records the build directory and the wall-clock times.**
   That makes two otherwise identical builds produce different `SHA256SUMS`.
   Attempts to hide this would make the record less accurate; it is documented.
6. **No signature.** `SHA256SUMS` proves integrity against a trusted copy only.
   Authenticity needs the M11.4 key policy.
7. **`dpkg-deb` timestamp support** depends on its version; 1.23.7 honours
   `SOURCE_DATE_EPOCH`, older versions may not.
8. **Graphical suites** ran on the live `:0` display; a headless host would
   report the skip message and prove nothing.

## 14. Recommended next step

Review this report, then authorize the commit of the implementation with a new
version. After the commit, run one real release-mode build on the intended Noble
environment with a tag that peels to the commit. Then repeat the build on a
second environment before using the word "reproducible". Signing stays out of
scope until `M11.4`.
