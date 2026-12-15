# NEXUS M11.2 — Gate A: Build Provenance Evidence Audit

**Date:** 2026-12-13
**Mode:** strictly read-only. Nothing in the repository changed except this report.
**Repository:** `Kaderraji/NEXUS` (public)
**Audited release:** `nexus-desktop_0.1.0-4_amd64.deb`
**Gate verdict:** **CONDITIONAL**

---

## 1. Executive verdict

The existing package is a real, internally consistent Debian artifact, and its
bytes can be identified by a stable digest. The packaged executable matches the
hash that the historical reports recorded. The non-binary payload files are
byte-identical to the tagged source tree.

What does **not** exist is a contemporaneous, independent build record. The tag
was created about ten hours after the package was built. The build came from a
dirty working tree whose HEAD was `263a7e8`, not from the released commit. There
is no `.buildinfo`, no `.changes`, no builder log, no toolchain pin file, no
published checksum list and no signature. The build environment is evidenced
only by strings inside the binary and by a report written by the same person who
built it.

Verdicts:

| Question | Verdict |
|---|---|
| A. Artifact integrity (stable digest) | **VERIFIED** |
| B. Source association (package ↔ tagged source) | **PARTIALLY VERIFIED** |
| C. Build provenance (toolchain, inputs, flags, environment) | **HISTORICALLY REPORTED** |
| D. Binary traceability (binary ↔ a recorded build output) | **PARTIALLY VERIFIED** |
| E. Reproducibility (independent byte-identical rebuild) | **NOT VERIFIED** |
| Artifact authenticity (who built it, proven cryptographically) | **NOT APPLICABLE** (no signature exists) |

Responsible claim today: *"A Debian package with this digest was reported as
built on Ubuntu 24.04.5 from source content equal to the tagged tree."* Not
allowed: "reproducible", "build-provenanced" or "cryptographically tied to the tag".

## 2. Repository and tag identity

| Item | Value |
|---|---|
| Remote | `https://github.com/Kaderraji/NEXUS.git` |
| Visibility | public |
| Default branch | `main` |
| Public `main` (remote) | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` |
| Local branch | `feat/phase-1-foundation` |
| Local HEAD | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` |
| Worktree | clean at audit start (0 porcelain entries) |
| Tag `v0.1.0-4` (local = remote) | annotated, object `316e2bfda5649213e7f5fb8acc3fb4181c1c9f99` |
| Tag peeled commit | `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` |
| Tagged tree | `1fd15fa12715bfac35e6d15c4b99f1116a5cb6e3` |
| Tag commit time | 2026-12-13T22:03:40Z |
| Tag signed | no |
| `d3ec8b9` ancestor of `origin/main` | yes |
| Other visible branches/tags | none (`main` + one tag) |

Local `main` ref still points at `0c1e0e0` (it was never moved after the push);
`origin/main` is the published branch. This is a stale local pointer, not a
release problem, and it was not "repaired".

All anchors match the task statement: `main` = `db2ede1`, tag = `d3ec8b9`,
package = `92a4b9ee…a354214`.

## 3. Package inventory

| Item | Value |
|---|---|
| Path | `nexus/target/deb/nexus-desktop_0.1.0-4_amd64.deb` |
| Size | 981,196 bytes |
| SHA-256 | `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214` |
| Package | `nexus-desktop` |
| Version | `0.1.0-4` |
| Architecture | `amd64` |
| Maintainer | `Kader Raji <kaderraji9@gmail.com>` |
| Homepage | `https://github.com/Kaderraji/NEXUS` |
| Section / Priority | `web` / `optional` |
| Installed-Size | 2,760 KiB |
| `Source:` field | **absent** |
| Depends | `libadwaita-1-0 (>= 1.5~beta)`, `libc6 (>= 2.39)`, `libgcc-s1 (>= 4.2)`, `libglib2.0-0t64 (>= 2.54.0)`, `libgtk-4-1 (>= 4.0.0)`, `libsoup-3.0-0 (>= 3.0.3)`, `libsqlite3-0 (>= 3.44.0)`, `libwebkitgtk-6.0-4 (>= 2.41.4)` |
| Recommends | `x11-utils` |

Payload (6 files, all `root:root`, all with mtime `2026-12-13 10:10`):

| Path | Mode | Size |
|---|---|---|
| `usr/bin/nexus` | 0755 | 2,756,832 |
| `usr/share/applications/io.github.kaderraji.Nexus.desktop` | 0644 | 222 |
| `usr/share/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg` | 0644 | 986 |
| `usr/share/metainfo/io.github.kaderraji.Nexus.metainfo.xml` | 0644 | 1,715 |
| `usr/share/doc/nexus-desktop/copyright` | 0644 | 1,075 |
| `usr/share/doc/nexus-desktop/changelog.Debian.gz` | 0644 | 196 |

Control member holds only `control` and `md5sums`. **No maintainer scripts.**

`md5sums` lists exactly the six payload files, and all six checksums match the
extracted files (verified with `md5sum`). `md5sums` does not list itself or
`DEBIAN/`, which is correct. This is an integrity check inside the package, not
an independent provenance record: anyone who rebuilds the package can compute
the same file.

Changelog content: version `0.1.0-4`, `unstable`, urgency `medium`, date
`Sun, 13 Dec 2026 10:10:42 +0000`. The date is generated at build time by
`date -u -R` (`packaging/build-deb.sh:69`), so it records when the package was
wrapped, not a release approval date.

Alongside the artifact: **no** `.buildinfo`, `.changes`, `.dsc`, source package,
build log or checksum manifest exists anywhere in the repository (`find` for
`*.buildinfo`, `*.changes`, `*.dsc`, `SHA256SUMS*`, `*.asc`, `*.gpg` returns
nothing outside `target/`).

`ar` member timestamps are `1797156644` (2026-12-13T10:10:44Z) for all three
members. They follow the build time, and no `SOURCE_DATE_EPOCH` is set.

## 4. Executable and ELF inspection

| Item | Value |
|---|---|
| Path in package | `usr/bin/nexus` |
| SHA-256 | `7d06db369d22e75dd2e95af17e755a19859ff0b5982ebbe02e12fb9f38dc39b2` |
| MD5 (as listed in md5sums) | `fd927c0c6c2f86a0fd0f665e86968358` |
| Size | 2,756,832 bytes |
| Type | ELF 64-bit LSB PIE, x86-64, dynamically linked, interpreter `/lib64/ld-linux-x86-64.so.2`, stripped |
| Build ID | `291e2b6e9b55394a8f061ed2b45af208363c85c6` |
| Debug sections | 0 (stripped; `[profile.release] strip = true`) |
| ABI tag | Linux 3.2.0 |

`.comment` strings:

```
rustc version 1.93.1 (01f6ddf75 2026-02-11)
Linker: LLD 21.1.8 (/checkout/src/llvm-project/llvm 85a90d119deb25b518867cd37d62c7b93b575a6f)
GCC: (Ubuntu 13.3.0-6ubuntu2~24.04.2) 13.3.0
```

Needed libraries: `libwebkitgtk-6.0.so.4`, `libgtk-4.so.1`, `libsoup-3.0.so.0`,
`libgio-2.0.so.0`, `libgobject-2.0.so.0`, `libglib-2.0.so.0`,
`libsqlite3.so.0`, `libadwaita-1.so.0`, `libgcc_s.so.1`, `libc.so.6`,
`ld-linux-x86-64.so.2`. No `RPATH` or `RUNPATH`.

Symbol versions: the highest required GLIBC version is **GLIBC_2.39**, which
matches `libc6 (>= 2.39)` in control and is consistent with building on Ubuntu
24.04 (glibc 2.39). A newer system would normally add higher-versioned symbols
when the code calls newer functions; this binary does not.

Embedded paths: 141 strings contain `/root/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/…`
(e.g. `chrono-0.4.45`, `gio-0.22.11`, `glib-0.22.11`). Zero contain `/home/`.
No `/out`, `/build`, `/work` or `/tmp` build-directory strings were found.

What this establishes: the binary was built by rustc 1.93.1 with LLD 21.1.8 and
the Ubuntu 24.04 GCC 13.3.0 toolchain, by a build user whose Cargo home was
`/root/.cargo`. It does **not** establish which machine, when, or from which
commit. Strings are produced by the compiler and are not a trusted record of
the build.

## 5. Source-to-package evidence matrix

Source tree at the tag (`d3ec8b9`). The tracked parts of this tree are identical
to current `HEAD` for `nexus/src`, `nexus/tests`, `nexus/Cargo.toml`,
`nexus/Cargo.lock`, `nexus/packaging`, `nexus/data` and `nexus/LICENSE`
(`git diff --quiet d3ec8b9 HEAD -- <path>` returns 0 for each).

| Artifact | Package value | Tagged tree value | Established |
|---|---|---|---|
| `usr/bin/nexus` | `7d06db36…39b2` | not in Git (built output) | binary hash matches the M10.9/M11.0 record; no source file can be derived from it |
| `…Nexus.desktop` | `7e8f9bd0…799f` | `7e8f9bd0…799f` | byte-identical |
| `…Nexus.metainfo.xml` | `3a759998…3120` | `3a759998…3120` | byte-identical |
| `…Nexus.svg` | `854c0438…7acc` | `854c0438…7acc` | byte-identical |
| `copyright` | `86b10e4e…96ae` | `nexus/LICENSE` = `86b10e4e…96ae` | byte-identical |
| `changelog.Debian.gz` | generated | not in Git | build-time output |

Recorded source hashes (M10.9 §2) and current values:

| File | Recorded | Now | Establishes |
|---|---|---|---|
| `nexus/src/core/coordinator.rs` | `51fddef7…d4cc43` | same | the file content built was this content |
| `nexus/src/webkit.rs` | `4f03c3d3…54663a` | same | same |
| `nexus/src/ui/app_window.rs` | `953c1b14…3e8c5c` | same | same |
| `nexus/tests/webkit_graphical.rs` | `861f3146…d9e3bf` | same | same |

Build inputs at the tag:

| Input | SHA-256 |
|---|---|
| `nexus/Cargo.toml` | `3044c8f96a70e0875fed1c905eeaec43046cb3a21370c66db1c7c6bc66065a89` |
| `nexus/Cargo.lock` | `6ca082a2fb5d4b666f1dcbdd6776d285810c1c9bd7755263df819448a249cb3b` |
| `nexus/packaging/build-deb.sh` | `9b26028fd8dac49d75e142858422ba410017fd64234bd5b16070b051159a5b75` |
| `nexus/data/desktop/…metainfo.xml` | `3a7599988056285177ae64febd33057a8e8b26c3fa8ab3d07a81521d67163120` |
| `nexus/data/desktop/…Nexus.desktop` | `7e8f9bd0d024343bf21b9041af01715848a675950a2515f2caac7caaff92799f` |
| `nexus/data/icons/…Nexus.svg` | `854c0438c2067d46514ac16ca22f79345e9a3bffa4b9918d9467d329ed797acc` |

Cargo.lock hash matches the value recorded in M11.0 §2.3.

Build configuration: edition 2021, `rust-version = "1.92"`, default target
(`x86_64-unknown-linux-gnu` implied), release profile with `strip = true`,
`debug = false`. GTK features `v4_14`, libadwaita `v1_5`, webkit6 `v2_42`.
No `rust-toolchain.toml`, no `.cargo/config.toml`, no `Dockerfile` and no CI
configuration exist at the tag. The toolchain was whatever the build machine
had, not a pinned toolchain.

**Critical limit:** these hashes tie file contents to the package's *reported*
build inputs. They do not prove that the shipped executable was produced from
those files. Only the M10.9 narrative asserts that; no build record does.

## 6. Historical evidence verification matrix

| Claim (source) | Classification | Evidence now |
|---|---|---|
| Package SHA-256 `92a4b9ee…a354214` (M10.9 §7, M10.10 §1) | **Directly verified now** | recomputed; matches |
| Packaged binary SHA-256 `7d06db369…39b2` (M10.9 §7) | **Directly verified now** | extracted binary recomputed; matches |
| Binary size 2,756,832 bytes (M10.9 §7) | **Directly verified now** | matches |
| Payload is six files, root-owned, no maintainer scripts (M10.9 §8) | **Directly verified now** | `dpkg-deb -c`/`-R`; matches |
| `md5sums` covers exactly the payload and is correct (M10.9 §8) | **Directly verified now** | all six match |
| Built on Ubuntu 24.04.5 with rustc/cargo 1.93.1, GTK 4.14.5, libadwaita 1.5.0, WebKitGTK 2.52.6, SQLite 3.45.1 (M10.9 §5) | **Historically reported**, now **partially corroborated** | `.comment` shows rustc 1.93.1, LLD 21.1.8, Ubuntu 24.04 GCC 13.3.0; GLIBC max 2.39 is consistent; the library versions themselves are not visible anywhere |
| Binary byte-identical between the release build and the binary extracted from the `.deb` (M10.9 §7) | **Directly verified now** for extraction identity | the `.deb` contains exactly that binary; this compares an artifact to itself, not two independent builds |
| "Resulting binary is byte-identical to the release binary built from the reconciled tree" (M10.9 §6) | **Partially corroborated** | the report shows one `cmp` between the built binary and its extraction; no second independent build, log or command transcript survives; cannot be reproduced |
| Working-tree diff hash `73838010…cf45` at build time (M10.9 §1) | **Unknown / not reproducible** | the working tree has changed; the exact 25-file dirty state no longer exists |
| Build used working tree with HEAD `263a7e8`, 25 modified, 49 untracked (M10.9 §1) | **Historically reported** | consistent with the tag being created later; cannot be re-observed |
| Package lacks `.buildinfo` and `Source:` (M11.0 §2.3) | **Directly verified now** | control has no `Source`; no `.buildinfo` exists |
| Local `nexus/target/release/nexus` is not the packaged binary (M11.0 §2.3) | **Directly verified now**, and true again after later rebuilds | three different hashes from the same source: `7d06db36…` (packaged), `38330e7f…` (M11.0), `bd535575…` (current) |
| Package installs and runs on Ubuntu 26.04.1 (M10.10) | **Historically reported** | no 26.04 container evidence remains on this host; affects compatibility, not provenance |
| No reproducible-build claim is made (M11.0 §7) | **Directly verified now** | M11.0 and M11.1 say so explicitly; no rebuild experiment exists |
| No release key exists and no artifact is signed (M11.1 signing report) | **Directly verified now** | no `*.asc`, `SHA256SUMS`, or key material in the tree or artifacts |

## 7. Build environment and inputs

Three different environments must be kept apart.

**1. Historical build environment (claimed).** Ubuntu 24.04.5 container, rustc
and cargo 1.93.1 (distro package, not rustup), GTK 4.14.5, libadwaita 1.5.0,
WebKitGTK 2.52.6, SQLite 3.45.1, `cargo build --release --locked`, then
`packaging/build-deb.sh`. Evidence: M10.9 §5 and the binary's `.comment` and
GLIBC requirements. Build user: `root` in a container (`/root/.cargo` paths);
build time 2026-12-13 10:10 UTC.

**2. Validation environment (claimed).** Clean Noble container for install and
graphical tests; clean 26.04 container for the M10.10 compatibility test.
Evidence: M10.10. A successful runtime test does not show where the package was
built.

**3. Current environment (observed).** Ubuntu 26.04.1, rustc 1.93.1, cargo
1.93.1, GCC 15.2.0, GNU ld 2.46, dpkg-deb 1.23.7, GTK 4.22.4, libadwaita 1.9.1,
WebKitGTK 2.52.6, SQLite 3.46.1. This is **not** the build environment. The
locally rebuilt binary (`bd535575…`) differs from the package, which is expected
and is itself evidence against a reproducibility claim.

Pinning status: `Cargo.lock` is committed and the build used `--locked`, so Rust
crate versions were pinned by the lockfile. The compiler, linker, C toolchain,
system development libraries and packaging tools were **not** pinned or
recorded by any build-time mechanism. `rust-version = "1.92"` is a minimum, not
a pin.

Inputs that could change the bytes and are not recorded: exact distro package
versions of GTK/libadwaita/GLib/WebKitGTK/SQLite dev files, the linker version,
`RUSTFLAGS`, `CFLAGS`, locale, build user name and path, and the build date
(which enters the changelog). None of these is captured anywhere except the
three `.comment` strings.

## 8. Integrity, authenticity, provenance, reproducibility

**A. Artifact integrity — VERIFIED.** The `.deb` has a stable SHA-256, its
internal `md5sums` are correct, the payload matches the manifest, and the
extracted binary matches the recorded digest. This proves the bytes are the
bytes that were hashed. It says nothing about origin.

**B. Source association — PARTIALLY VERIFIED.** Four recorded source hashes, the
`Cargo.lock` hash, the packaging script hash and the byte-identical non-binary
payload files connect the package to the tagged tree. The source content built
matches the tagged source content. But the build happened from a dirty tree at
`263a7e8` ten hours before the tag existed, and the only statement that the
package came from that content is the builder's own report.

**C. Build provenance — HISTORICALLY REPORTED.** The report records the distro,
versions, command and flags. The binary corroborates the compiler, linker and
C-toolchain strings, and the glibc floor. Nothing records the remaining inputs,
and no build log or `.buildinfo` exists. No third party could reconstruct the
exact environment from the repository alone.

**D. Binary traceability — PARTIALLY VERIFIED.** The packaged executable is
exactly the recorded `7d06db36…` binary. There is no separately archived build
output, no build ID registry, and no signature over either the binary or the
package. A later local rebuild from the same source gives a different digest.

**E. Reproducibility — NOT VERIFIED.** No independent rebuild was attempted in
this phase, and none exists historically. Known obstacles: absolute
`/root/.cargo` paths embedded 141 times, `date -u -R` in the changelog, build-time
mtimes in the data tar, no `SOURCE_DATE_EPOCH`, and an unpinned C toolchain and
system libraries. Three observed builds of the same source differ.

**Authenticity — NOT APPLICABLE.** The `.deb` carries no publisher signature,
there is no release key, and the tag is unsigned. The package's origin rests on
the GitHub account that published it and on this repository's word.

## 9. Explicit unknowns and limitations

1. No contemporaneous build record exists. The tag postdates the build by about
   ten hours, and the build commit did not exist yet.
2. The exact dirty working tree used for the build cannot be reconstructed; its
   recorded diff hash cannot be checked.
3. The exact versions of GTK, libadwaita, WebKitGTK, SQLite dev packages, the
   linker and any `RUSTFLAGS`/`CFLAGS` are unrecorded.
4. No build log, environment dump, `.buildinfo`, `.changes` or source package
   exists.
5. The "byte-identical" comparison in M10.9 compares the binary to itself after
   extraction; it is not an independent rebuild.
6. The binary's embedded strings are compiler output, not a trusted record.
7. No signature, no published `SHA256SUMS`, no key.
8. The currently available machine cannot reproduce the Noble environment
   without installing packages, which this phase forbids.
9. M10.10 compatibility evidence (Ubuntu 26.04 install) is not available for
   re-verification here.
10. The local rebuilt binary differs from the package; that is expected and is
    not a defect, but it means a naive "rebuild and compare" today would fail.

## 10. Recommended minimum future-release provenance design

Proportional to one maintainer; no CI required.

**Build step (scripted, no new service).**

1. Build only from a clean, tagged commit; record `git rev-parse HEAD`,
   `git status --porcelain` (must be empty) and the tree hash.
2. Record `rustc -vV`, `cargo -V`, `cc --version`, `ld --version`,
   `dpkg-deb --version`, `dpkg-shlibdeps --version` and the OS release file.
3. Record the exact dev-library versions: `pkg-config --modversion` for gtk4,
   libadwaita-1, webkitgtk-6.0 and sqlite3.
4. Record the exact build command, target triple, and `RUSTFLAGS`/`CFLAGS`.
5. Set `SOURCE_DATE_EPOCH` from the commit time, and stop using `date -u -R` in
   the changelog; generate it from the commit date.
6. Hash the built binary and the `.deb`; write `SHA256SUMS`.
7. Write a small `provenance.txt` next to the artifact: commit, tree, tag,
   `Cargo.lock` hash, tool versions, library versions, command, binary hash,
   package hash, builder identity, build time. ASCII text, no new tooling.
8. Keep the build directory out of the artifact: build under a fixed path or
   pass `--remap-path-prefix` (or set `CARGO_HOME` to a stable path) so
   `/root/.cargo` strings do not leak environment details.

**Release step.**

9. Publish the `.deb`, `SHA256SUMS`, `provenance.txt` and a detached signature
   over `SHA256SUMS` when the key policy exists (M11.4). A Debian `.buildinfo`
   is worth adding only if a real `debian/` source package is created; for this
   project a plain manifest plus a text provenance file is enough.
10. Verify from a clean machine: `sha256sum -c SHA256SUMS`, check the signature
    fingerprint, and compare `provenance.txt` against the tag.

**Optional, later.**

11. One reproducibility experiment: two builds in the same fixed environment
    must produce the same binary hash before *any* reproducibility claim. Until
    then, state "documented build provenance", never "reproducible".

Keep the four concepts apart in public statement:

- **Build provenance** = documented inputs and environment used to make it.
- **Artifact integrity** = the bytes have not changed since hashing.
- **Artifact authenticity** = a trusted key attests to who published it.
- **Reproducible build** = an independent party gets the same bytes.

This release has integrity. It has partial provenance, no authenticity and no
reproducibility.

## 11. Exact commands and evidence

Read-only; run from the repository root. Analysis copies went to
`/tmp/nexus_prov/` only.

```bash
git rev-parse HEAD; git rev-parse --abbrev-ref HEAD; git status --porcelain
git rev-parse v0.1.0-4; git rev-parse v0.1.0-4^{}; git cat-file -p v0.1.0-4
git merge-base --is-ancestor d3ec8b9 origin/main
git ls-remote origin
gh api repos/Kaderraji/NEXUS --jq '{full_name,private,visibility,default_branch}'

sha256sum nexus/target/deb/*.deb
dpkg-deb -f  nexus/target/deb/nexus-desktop_0.1.0-4_amd64.deb
dpkg-deb -c  nexus/target/deb/nexus-desktop_0.1.0-4_amd64.deb
dpkg-deb -R  nexus/target/deb/nexus-desktop_0.1.0-4_amd64.deb /tmp/nexus_prov/pkg
(cd /tmp/nexus_prov/pkg && md5sum -c DEBIAN/md5sums)

B=/tmp/nexus_prov/pkg/usr/bin/nexus
sha256sum "$B"; file "$B"; readelf -n "$B"; readelf -d "$B"; readelf -p .comment "$B"
objdump -T "$B" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -3
strings -a "$B" | grep -c '/root/\.cargo'
strings -a "$B" | grep -c '/home/'

git diff --quiet d3ec8b9 HEAD -- nexus/src nexus/tests nexus/Cargo.toml \
    nexus/Cargo.lock nexus/packaging nexus/data nexus/LICENSE
git show d3ec8b9:nexus/Cargo.toml
git show d3ec8b9:nexus/data/desktop/io.github.kaderraji.Nexus.metainfo.xml | sha256sum
git ls-tree -r --name-only d3ec8b9 | grep -E 'rust-toolchain|\.cargo/|Dockerfile|\.github/'

rustc --version; cargo --version; dpkg-deb --version
pkg-config --modversion gtk4 libadwaita-1 webkitgtk-6.0 sqlite3
find . -name '*.buildinfo' -o -name '*.changes' -o -name '*.dsc' \
       -o -name 'SHA256SUMS*' -o -name '*.asc' -o -name '*.gpg'
```

Key observed values: package `92a4b9ee…a354214`; binary `7d06db36…39b2`
(2,756,832 bytes; build ID `291e2b6e9b55394a8f061ed2b45af208363c85c6`);
`Cargo.lock` `6ca082a2…49cb3b`; `build-deb.sh` `9b26028f…9a5b75`; four source
hashes as recorded; three different rebuild hashes from the same source.

## 12. Gate recommendation

**CONDITIONAL.**

The release identity is established, the artifact is intact, and the source
content matches the tag. No unsupported reproducibility claim is made. The
blocking gap is evidence, not intent: the build happened before the tag, from a
dirty tree, without any contemporaneous record, and nothing cryptographically
binds the package to the commit or to a builder.

That gap is bounded and fixable in the next release by the §10 design. It does
not require rewriting this release's history or rebuilding `0.1.0-4`.

---

**Repository state at the end:** HEAD `db2ede1`, worktree clean except this new
untracked report. No package, source, tag, commit, branch or remote state was
changed.
