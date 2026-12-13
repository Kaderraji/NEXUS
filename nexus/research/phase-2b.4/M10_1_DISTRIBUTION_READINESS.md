# NEXUS M10.1 — Distribution Readiness Baseline

Date: 2026-12-12
Status: the technical baseline for a `nexus-desktop` `.deb`. M10.1 built no
package. **M10.2 has since built and installed one**; see
`M10_2_EXECUTION_REPORT.md` and section 9 below for the current state.

## 1. Supported platforms

| Target | State |
|---|---|
| Ubuntu 24.04 LTS (Noble), x86_64 | **minimum supported baseline**, build verified |
| Ubuntu 26.04 LTS (Resolute), x86_64 | development host, build and tests verified |
| Other distributions with GTK 4.14 / libadwaita 1.5 | not verified |
| Windows `.exe` | out of scope |

Noble is the floor: the native libraries the release binary uses are all present
in Noble, and the Cargo manifest now requests only APIs that Noble has.

## 2. Native dependency floors

The binary is dynamically linked. These are the floors a target system must have.

| Library | Floor the binary needs | Noble provides |
|---|---|---|
| glibc | 2.39 (`GLIBC_2.39` is the highest symbol) | 2.39 |
| GTK 4 | 4.14 (`v4_14` feature) | 4.14.5 |
| libadwaita | 1.5 (`v1_5` feature) | 1.5.0 |
| WebKitGTK 6.0 | 2.42 (`v2_42` feature) | 2.44.0 base, security updates newer |
| libsoup 3 | 3.0 | 3.4.4 |
| SQLite | system 3.x (`rusqlite` is not bundled) | 3.45 |
| GLib/GIO/GObject | 2.54 | 2.80 |

`cargo build` in a Noble container produced a binary whose `ldd` resolves every
library with zero "not found" entries.

Development packages needed to build from source on Noble:

```
build-essential pkg-config libgtk-4-dev libadwaita-1-dev
libwebkitgtk-6.0-dev libsqlite3-dev
```

## 3. Rust toolchain

- `rust-version = "1.92"` in `nexus/Cargo.toml`.
- Verified with rustc/cargo 1.93.1 on both Ubuntu 24.04 and 26.04.
- Noble's packaged `rustc` is too old; a current toolchain (rustup or a backport)
  is needed to build. The runtime package needs no Rust.

## 4. Application identity and desktop resources

| Item | Value | Install path in the `.deb` |
|---|---|---|
| GApplication ID | `io.github.kaderraji.Nexus` | — |
| Binary | `nexus` | `/usr/bin/nexus` |
| Desktop entry | `io.github.kaderraji.Nexus.desktop` | `/usr/share/applications/` |
| Icon | `io.github.kaderraji.Nexus.svg` | `/usr/share/icons/hicolor/scalable/apps/` |
| AppStream | `io.github.kaderraji.Nexus.metainfo.xml` | `/usr/share/metainfo/` |
| Package / source name | `nexus-desktop` | — |

The desktop entry name matches the GApplication ID, so GNOME groups the window
with its launcher icon.

`Exec=nexus` relies on `PATH`, which `/usr/bin` is in. Nothing in the application
reads the working directory or writes beside the executable.

## 5. Database compatibility

- Schema version 3, tracked with `PRAGMA user_version`.
- `SUPPORTED_SCHEMA_VERSION` is derived from the migration list.
- Startup refuses a database newer than that version, or one whose version
  cannot be read. It refuses before any pragma with a side effect, before WAL
  mode and before any migration, so the file is unchanged and gets no
  `-wal`/`-shm` file.
- Older supported versions (1, 2) still migrate normally.
- A refused start writes the reason to stderr and the log and exits non-zero.
  The user is told to install a newer NEXUS or use a different data directory.

## 6. Data locations

Resolved by the `directories` crate from XDG variables, not hardcoded:

| Data | Location |
|---|---|
| Database, profiles, downloads, icons, logs | `$XDG_DATA_HOME/nexus` (default `~/.local/share/nexus`) |
| Settings | `$XDG_CONFIG_HOME/nexus` |
| Cache | `$XDG_CACHE_HOME/nexus` |

Package removal therefore cannot delete user data, and an upgrade keeps it. The
package must not own any path under `$HOME`.

## 7. Packaging prerequisites

1. ~~Package metadata and install rules~~ — done in M10.2 with a staging tree and
   `dpkg-deb`, dependencies from `dpkg-shlibdeps`, no maintainer scripts. See
   `nexus/packaging/README.md`.
2. ~~Clean install, launcher test, one WebKit and one Chromium launch~~ — done in
   M10.2 in Ubuntu 24.04 and 26.04 containers under a virtual X server, not in a
   real GNOME Shell session.
3. AppStream still reports `url-homepage-missing`; a project URL must be decided
   before a store submission. It is a warning, not an error.
4. Optional: a symbolic icon for the header bar, screenshots for AppStream.
5. Version and release date in the metainfo file must be updated per release.
6. The package is unsigned, the maintainer address is a placeholder, and no
   repository exists.

## 8. What is verified where

| Claim | Verified on |
|---|---|
| Build, check, build and headless tests with GTK 4.14 / libadwaita 1.5 | Ubuntu 24.04 container, real Noble dev packages |
| Build, tests, `make check` | Ubuntu 26.04 development host |
| Desktop entry syntax, AppStream XML, icon XML | development host tools |
| Package build, install, launch, WebKit load, download, Chromium present/absent, upgrade, remove, purge | Ubuntu 24.04 container, M10.2 |
| Package install and launch | Ubuntu 26.04 container, M10.2 |
| Real GNOME Shell launcher, icon rendering in the grid, window manager behaviour | **not verified** (no desktop session available) |
| Package signing and a real maintainer address | **not done** |

## 9. What M10.2 added

- `nexus/packaging/build-deb.sh` and `nexus/packaging/README.md`.
- `nexus-desktop_0.1.0-1_amd64.deb`, SHA-256
  `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a`,
  977,346 bytes, 2,748 KiB installed, built on Ubuntu 24.04 with rustc 1.93.1
  and Noble dev packages (GTK 4.14.5, libadwaita 1.5.0, WebKitGTK 6.0 2.52.6).
- Runtime dependencies generated from the binary:
  `libadwaita-1-0 (>= 1.5~beta), libc6 (>= 2.39), libgcc-s1 (>= 4.2),
  libglib2.0-0t64 (>= 2.54.0), libgtk-4-1 (>= 4.0.0), libsoup-3.0-0 (>=
  3.0.3), libsqlite3-0 (>= 3.44.0), libwebkitgtk-6.0-4 (>= 2.41.4)`, with
  `Recommends: x11-utils`. No browser is a dependency.
- Documentation of installation, removal, data preservation and the known
  limits in `nexus/packaging/README.md` and `M10_2_EXECUTION_REPORT.md`.
