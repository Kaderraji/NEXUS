# NEXUS M11.2 — Controlled Repeat-Build Experiment

**Date:** 2026-12-13
**Verdict:** byte-identical outputs from two builds in different absolute
directories on the same host. **Not** a cross-machine reproducibility claim.
**Source commit:** `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc`
**Source tree:** `87e1c93dc699c2c0744ff2f9d328e38fba959b57`
**Version built:** `0.1.0-5`, `amd64`, test mode (`release-candidate: no`)

## 1. Method

Both builds used `packaging/release/build-release.sh --test-mode` with the same
commit, `Cargo.lock`, toolchain, host and `SOURCE_DATE_EPOCH = 1797199908`
(`2026-12-13T22:11:48Z`, the `HEAD` commit time). Only the absolute build
directories and the output directories differed:

| | Build A | Build B |
|---|---|---|
| Output directory | `nexus/target/provenance/a/out` | `light/target/provenance-b/out` |
| `CARGO_TARGET_DIR` | `nexus/target/provenance/a/build` | `light/target/provenance-b/build` |
| Wall-clock start | 22:42:59Z | 22:45:46Z |
| Wall-clock end | 22:45:26Z | 22:48:15Z |
| Compiler cache | empty (separate target directory, full rebuild) | empty (separate target directory, full rebuild) |

The trees are not nested in one another, so a prefix rewrite of one build
directory cannot hide the other by accident.

## 2. Result

| Output | Build A | Build B | Same |
|---|---|---|---|
| Executable SHA-256 | `fd96b723ac6cdb307af0980717d38412d78477b5747c7dd4edb454b875f75a37` | same | **yes** |
| Executable size | 2,749,576 bytes | same | yes |
| ELF Build ID | `681523ca8774ec737779e3c4219f06fcfb5128d5` | same | **yes** |
| Debian package SHA-256 | `3cd88440385866c54082ecede79fd4465125fbc7b644437c9e044616201dbc86` | same | **yes** |
| Package size | 973,412 bytes | same | yes |
| `ar` member timestamps | all `2026-12-13 22:11` | same | **yes** |
| Changelog date | `Sun, 13 Dec 2026 22:11:48 +0000` | same | yes |
| Payload tree (`diff -r` of both extractions) | — | — | **identical** |
| `md5sums` verification inside the package | OK | OK | yes |
| Embedded `/cargo` paths | 422 | 422 | yes |
| Embedded `/home/`, checkout, build-dir, `/tmp` paths | 0 | 0 | yes |

`cmp` reports no difference for the executable and for the `.deb`.

Only the two external records differ, because they name the build directory and
the wall-clock start and end:

* `provenance.txt`: `remap-path-prefix`, `c-compiler-flags`,
  `build-start-utc`, `build-end-utc`. Record SHA-256 A
  `c3d063eccc5695760408bac4640af6e8b9081a02afa6718166508a9630a3033e`, B
  `9019ed0f8d26089f1eed28eea6f8bc0d34d2a26ab0f4e9251d51a92c7329c2d2`.
* `SHA256SUMS`, which contains the provenance hash. A
  `4b93c555b4de17f667c44f82476b306c4092ecfb644590769c2fa50f537ad34c`, B
  `971198cf17cd2ec29bca7e97b98c02716f74584f32f89f5fc04d243aa8be37b8`.
  Its two artifact lines are identical in both files.

No nondeterminism remains in the shipped bytes under these conditions: same
host, same `$TMPDIR` filesystem and same locale. Gate C2 removed the two
inputs that were still environment-dependent (the `du`-based `Installed-Size`
and the changelog locale) and measured the package again: identical bytes when
the staging tree is on tmpfs and on an ext filesystem, and identical bytes
under a different caller locale and timezone. See
`M11_2_GATE_C2_TEST_MATRIX.md`.

## 3. What made the difference to the historical three-way mismatch

The `0.1.0-4` build had three different hashes for the same source
(`7d06db36…` packaged, `38330e7f…` and `bd535575…` rebuilt). The two changes
that removed the machine-specific input are:

1. **Fixed timestamps.** `SOURCE_DATE_EPOCH` is the commit time and is applied
   to the changelog, every staged mtime and the `ar` members. Before, the
   changelog used `date -u -R` and the archive recorded build time.
2. **Fixed strings.** Rust and C path remaps replace the home directory, the
   Cargo home, the checkout and the target directory with constant prefixes.
   Earlier binaries embedded 141 `/root/.cargo/...` strings and a changing
   target path.

The compiler, linker, C library, system libraries and `dpkg-deb` versions were
identical between A and B because both ran on this one host. That is the limit
of this experiment.

## 4. Remaining differences and unexplained items

* `provenance.txt` records the real build directory and real times. They are
  metadata outside the package; they do not affect the binary or the `.deb`.
  A later format version could omit them, but the record must describe the
  actual build, so they stay in version 1. Gate C2 keeps them but separates the
  canonical fields from the per-build ones inside the same file, and `status`
  is now written by `finalize` only after full verification, so a difference in
  the execution fields can never appear in a record that says `complete`
  without the artifacts having verified.
* 44 strings still contain `/build/rustc-1.93-DHHnHq/rustc-1.93-1.93.1+dfsg/…`.
  They come from the precompiled standard library of the Ubuntu `rustc`
  package, whose build directory is baked into the distributed `libstd`
  metadata. No remap flag at this compilation can change them. They are the
  same on every machine that uses this distro toolchain.
* `/cargo/registry/src/...` remains 422 times. This is a normalised placeholder,
  not a real path; it exposes the Cargo registry layout, not the builder.

## 5. Reproducibility level actually demonstrated

| Level | Status |
|---|---|
| Same source, same inputs, same host, different absolute directories | **verified byte-identical** (executable and package) |
| Same source, different host or distribution | **not tested** |
| Independent third party | **not tested** |
| Signed / attested build | not in scope (no key exists) |

The correct public statement remains: *"the build is documented and was
byte-identical in a two-build experiment on one host."* Not: *"reproducible"* in
the sense of an independent rebuild.

## 6. How to repeat it

```sh
cd nexus
# /tmp is a 2 GiB tmpfs on this host and is too small for a release build, so
# use two directories on the larger filesystem.
packaging/release/build-release.sh --version 0.1.0-5 --test-mode \
    --out "$HOME/nexus-rep-a/out" --build-dir "$HOME/nexus-rep-a/build"
packaging/release/build-release.sh --version 0.1.0-5 --test-mode \
    --out "$HOME/nexus-rep-b/out" --build-dir "$HOME/nexus-rep-b/build"
cmp "$HOME/nexus-rep-a/out/nexus_0.1.0-5_amd64" \
    "$HOME/nexus-rep-b/out/nexus_0.1.0-5_amd64"
cmp "$HOME/nexus-rep-a/out/nexus-desktop_0.1.0-5_amd64.deb" \
    "$HOME/nexus-rep-b/out/nexus-desktop_0.1.0-5_amd64.deb"
diff "$HOME/nexus-rep-a/out/provenance.txt" "$HOME/nexus-rep-b/out/provenance.txt"
```

Both builds must run from the same commit, with the same toolchain and the same
`SOURCE_DATE_EPOCH`. A different version string changes the package name and
the changelog, so it is not a repeat build.

The experiment used this host's `/home/derka/Documents` filesystem because
`/tmp` is a 2 GiB tmpfs and the release target directory needs more than that.
