# NEXUS M11.2 — Build Provenance Format

**Version:** 1
**Date:** 2026-12-13
**Tools:** `nexus/packaging/release/nexus-provenance`,
`nexus/packaging/release/build-release.sh`,
`nexus/packaging/release/nexus-release`

This document defines the on-disk release directory and the `provenance.txt`
format. The verifier implements this document and nothing else.

## 1. Release directory

A release directory holds exactly four files and no subdirectory:

| File | Content |
|---|---|
| `nexus_<version>_<arch>` | release executable (`0755`) |
| `nexus-desktop_<version>_<arch>.deb` | Debian package |
| `provenance.txt` | build record, ASCII, format version 1 |
| `SHA256SUMS` | `sha256sum` manifest over the three files above |

The build creates these four files in a hidden staging directory
(`.staging.<pid>`) inside the output directory, verifies them there, and only
then moves them into place. The staging directory is removed on failure. The
verifier ignores hidden files, which is why a leftover staging directory or a
facts file cannot be mistaken for an artifact.

Hidden files are ignored by the verifier. A symlink and any other regular file
are rejected. The provenance record is **outside** the package, so there is no
circular hash: the record describes the finished `.deb` and is hashed by the
manifest, which covers the `.deb`, the executable and the record only.

`SHA256SUMS` is the conventional text format, one line per file:

```text
<64 lowercase hex>  <filename>\n
```

Two spaces separate the hash from the name. Lines are sorted by name in byte
order. The manifest never lists itself, never uses `sha256sum` escaping
(a leading `\`), never repeats a name, and never contains a path separator,
an absolute path or a control character.

A manifest proves integrity against a trusted copy. It does not prove who
published it; that needs a signature, which this phase does not create.

## 2. `provenance.txt`

Flat ASCII, one `key: value` line per field, no comments, no blank lines, in the
fixed order below, and a final newline. The parser rejects any other key, any
repeated key, any wrong order, and any control character in a value. Values are
single-line and are stripped of surrounding spaces.

| # | Field | Meaning |
|---|---|---|
| 1 | `format-version` | `1` |
| 2 | `provenance-format` | `nexus-build-provenance` |
| 3 | `project` | `nexus-desktop` |
| 4 | `package` | Debian package name |
| 5 | `version` | release version, for example `0.1.0-5`. It must be the `Cargo.toml` `[package]` version plus a Debian revision; both build entry points refuse anything else (Gate D2.1) |
| 6 | `architecture` | Debian architecture, for example `amd64` |
| 7 | `source-commit` | full Git commit SHA-1/SHA-256 of `HEAD` at build time |
| 8 | `source-tree` | full Git tree object ID of that commit |
| 9 | `source-tag` | annotated tag that peels to the commit, or `none` |
| 10 | `source-clean` | `yes` only when index and worktree are clean |
| 11 | `source-untracked` | `none`, or the dirty paths recorded in test mode |
| 12 | `release-candidate` | `yes` only from release mode with a clean source |
| 13 | `cargo-toml-sha256` | SHA-256 of `nexus/Cargo.toml` |
| 14 | `cargo-lock-sha256` | SHA-256 of `nexus/Cargo.lock` |
| 15 | `rustc-version` | `rustc --version` line |
| 16 | `cargo-version` | `cargo --version` line |
| 17 | `rustc-commit-hash` | `rustc -vV` `commit-hash` |
| 18 | `toolchain-channel` | pin from `rust-toolchain.toml` |
| 19 | `target-triple` | host triple from `rustc -vV` |
| 20 | `build-profile` | `release` |
| 21 | `build-features` | enabled Cargo features |
| 22 | `build-command` | exact command, for example `cargo build --release --locked` |
| 23 | `source-date-epoch` | fixed timestamp used by the build, decimal seconds |
| 24 | `source-date-epoch-source` | how it was derived |
| 25 | `remap-path-prefix` | rustc prefix remaps, space separated |
| 26 | `c-compiler-flags` | `CFLAGS`/`CXXFLAGS` prefix maps |
| 27 | `os-name` | `/etc/os-release` `NAME` |
| 28 | `os-version` | `/etc/os-release` `VERSION_ID` |
| 29 | `kernel` | `uname -r` |
| 30 | `host-architecture` | `uname -m` |
| 31 | `c-compiler` | `cc --version` first line |
| 32 | `linker` | `ld --version` first line |
| 33 | `pkg-config-gtk4` | `pkg-config --modversion gtk4` |
| 34 | `pkg-config-libadwaita-1` | `pkg-config --modversion libadwaita-1` |
| 35 | `pkg-config-glib-2.0` | `pkg-config --modversion glib-2.0` |
| 36 | `pkg-config-webkitgtk-6.0` | `pkg-config --modversion webkitgtk-6.0` |
| 37 | `pkg-config-sqlite3` | `pkg-config --modversion sqlite3` |
| 38 | `dpkg-deb-version` | `dpkg-deb --version` first line |
| 39 | `binary-file` | executable file name in the release directory |
| 40 | `binary-size` | executable size in bytes |
| 41 | `binary-sha256` | executable SHA-256 |
| 42 | `package-file` | `.deb` file name in the release directory |
| 43 | `package-size` | `.deb` size in bytes |
| 44 | `package-sha256` | `.deb` SHA-256 |
| 45 | `build-start-utc` | UTC start, `YYYY-MM-DDTHH:MM:SSZ` |
| 46 | `build-end-utc` | UTC end, same form |
| 47 | `status` | `incomplete` from `write`, `complete` only from `finalize` |

`binary-size`, `binary-sha256`, `package-size` and `package-sha256` are always
computed from the files by the writer. The writer refuses a facts file that
supplies them, and it refuses a missing or unknown facts key. It strips values
and only accepts the documented value forms (a full hex commit, a hex hash, a
positive decimal timestamp, a Debian version, a supported architecture,
`yes`/`no`, safe file names).

`version` and `architecture` must agree with the two file names:
`<binary-file>` is `nexus_<version>_<architecture>` and `<package-file>` is
`nexus-desktop_<version>_<architecture>.deb`. Both are validated as Debian
values, and `architecture` must be one of `amd64`, `arm64`, `armhf` or `i386`.

### Completion state

`write` always records `status: incomplete`. `nexus-provenance finalize` is the
only command that records `status: complete`, and it does so only after the
whole directory has verified: the manifest, every hash, the sizes, the two file
names, the ELF machine of the executable, the Debian control metadata and the
hash of the executable inside the `.deb`. `finalize` then rewrites the manifest
and verifies the directory again. A failed `finalize` leaves the record
incomplete, and a release directory that is incomplete does not verify.

No separate field records a user name, hostname, token or environment dump.
Host and library versions are recorded because they can change the bytes.

The path-normalisation fields (`remap-path-prefix` and `c-compiler-flags`) do
record the compiler prefix maps verbatim, including the local source, build,
Cargo-home and sysroot absolute paths that were mapped away. These paths are
legitimate build metadata: they let a verifier reproduce the exact remap flags,
and a local build can therefore contain a user name in its home-directory
prefix (for example `/home/<name>/...`). The fields must not be edited after the
build: changing them changes `provenance.txt`, and its hash in `SHA256SUMS`
must be recomputed and the directory re-verified. Build a candidate from a
neutral path if the builder's local path must not appear.

## 3. Verifier

`nexus-provenance verify --directory DIR` checks, in order, and stops at the
first failure:

1. `provenance.txt` exists, is a regular non-empty file and is ASCII.
2. Each line is `key: value`, every key is known, no key repeats, and the order
   is the order above.
3. `format-version` is `1` and `provenance-format` is
   `nexus-build-provenance`.
4. `source-commit` and `source-tree` are full Git object IDs (40 or 64
   lowercase hex), `status` is `complete`, `release-candidate` is `yes`/`no`.
5. `version` is a Debian version, `architecture` is supported, and both agree
   with `binary-file` and `package-file`.
6. `SHA256SUMS` parses, its entries are exactly the executable, the package and
   `provenance.txt`, with no extra and no missing entry.
7. The directory contains no symlink, no non-regular file and no unexpected
   regular file apart from the four release files.
8. Every manifest hash matches the bytes on disk.
9. `binary-size`, `binary-sha256`, `package-size` and `package-sha256` in the
   record match the bytes on disk.
10. `source-date-epoch` is a positive decimal, both Cargo hashes are SHA-256
    values, and `build-command` is non-empty.
11. The executable is a little-endian ELF file whose `e_machine` matches
    `architecture`.
12. `dpkg-deb -f` reports the same package name, version and architecture as
    the record.
13. The package payload, read through `dpkg-deb --fsys-tarfile` (never
    installed, never extracted as a tree), contains exactly one regular
    `usr/bin/nexus`; no other member may be named `nexus`; no member may have
    an absolute path or `..`; the payload hash and size must equal
    `binary-sha256` and `binary-size`; the payload must be the right ELF
    machine. The payload is copied into a private temporary directory for
    hashing and removed again.

`--require-release` adds the release conditions after those checks:
`source-clean: yes`, `release-candidate: yes`, `source-tag` is not `none`, the
tag is annotated, it resolves through `refs/tags/` to `source-commit`, `HEAD`
of `--repo` equals `source-commit`, and the index and worktree of `--repo` are
clean. Without the flag a test-mode record verifies, but its own text still
says `release-candidate: no`, and `verify` prints a note.

Exit status is 0 on success, 1 on a verification failure and 2 on a usage
error. A failure prints `RESULT: FAIL` and the reason on stderr.

`nexus-release verify-release` is still the tool for a **signed** manifest
(M11.4). It checks the OpenPGP signature first and only then the checksums. The
provenance verifier is for the unsigned record of this phase and does not
replace it.

## 4. Clean-source and timestamp policy

`build-release.sh` release mode refuses:

* a non-empty index,
* any modified tracked file,
* any untracked file,
* a missing `--tag`,
* a tag that is not annotated,
* a tag that does not peel to `HEAD`,
* a `rustc` that does not match `rust-toolchain.toml`,
* version `0.1.0-4`,
* an existing output artifact.

`--test-mode` allows a dirty tree but records every dirty path in
`source-untracked`, sets `source-clean: no` and `release-candidate: no`. It
does not satisfy `verify --require-release`.

The script never creates, moves or deletes a tag. `--preflight-only` runs every
rule above and exits without building or writing anything.

`SOURCE_DATE_EPOCH` is the `HEAD` commit time unless `--source-date-epoch` gives
another value. `build-deb.sh` applies it to the changelog date, to every staged
file mtime and to `dpkg-deb` (which uses it for the `ar` member timestamps).
The wall clock is never used and there is no silent fallback: an unresolvable
value stops the build.

## 5. Path normalisation

The build rewrites these prefixes to fixed values:

| Original prefix | Replacement |
|---|---|
| build directory (`CARGO_TARGET_DIR`) | `/build/target` |
| source root | `/build/nexus` |
| Cargo home | `/cargo` |
| rustc sysroot | `/rustc` |
| home directory | `/home/user` |

Order matters. `rustc` applies the **last** matching `--remap-path-prefix`, so
the flags are passed with the broadest prefix first and the narrowest last:
home, Cargo home (and its resolved path), sysroot, source root, build directory.
A specific rule therefore wins over the home rule.

`rustc` gets the flags in `RUSTFLAGS`; the C compiler gets
`-ffile-prefix-map` and `-fdebug-prefix-map` in `CFLAGS`/`CXXFLAGS`, recorded
in `provenance.txt`. Remaining absolute strings are measured after the build
(`embedded-paths` line) and reported; the tool does not claim that every path
is gone.
