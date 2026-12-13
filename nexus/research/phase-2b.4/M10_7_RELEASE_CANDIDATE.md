# NEXUS — Ubuntu Release Candidate 0.1.0-3

Date: 2026-12-13
Gate: **PASS: UBUNTU RELEASE CANDIDATE VERIFIED**
Status: built and verified, **not published and not distributed**

## Candidate

| Item | Value |
|---|---|
| Package | `nexus-desktop` |
| Version | `0.1.0-3` |
| Architecture | `amd64` |
| File | `nexus-desktop_0.1.0-3_amd64.deb` |
| Path | `nexus/target/deb/nexus-desktop_0.1.0-3_amd64.deb` |
| Size | 975,636 bytes |
| SHA-256 | `aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062` |
| Built | 2026-12-13 06:49 UTC, Ubuntu 24.04.5 container |
| Maintainer | `Kader Raji <kaderraji9@gmail.com>` |
| Homepage | `https://github.com/Kaderraji/NEXUS` |

This candidate contains the accepted M10.6 download-reliability work.

The earlier candidates are kept unchanged:

- `nexus-desktop_0.1.0-1_amd64.deb`, SHA-256 `e29d5d25…`
- `nexus-desktop_0.1.0-2_amd64.deb`, SHA-256 `c615180c…`

## Contents

| Path | Mode | Content |
|---|---|---|
| `/usr/bin/nexus` | 0755 | release executable, 2,750,096 bytes |
| `/usr/share/applications/io.github.kaderraji.Nexus.desktop` | 0644 | desktop entry |
| `/usr/share/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg` | 0644 | icon |
| `/usr/share/metainfo/io.github.kaderraji.Nexus.metainfo.xml` | 0644 | AppStream metadata |
| `/usr/share/doc/nexus-desktop/copyright` | 0644 | licence |
| `/usr/share/doc/nexus-desktop/changelog.Debian.gz` | 0644 | changelog |

Nothing else. The package has no maintainer scripts and no file under `$HOME`.

## Ubuntu compatibility

- Built on Ubuntu 24.04.5 LTS (Noble) with rustc and cargo 1.93.1, GTK 4.14.5,
  libadwaita 1.5.0, WebKitGTK 2.52.6, SQLite 3.45.1.
- `Depends`: `libadwaita-1-0 (>= 1.5~beta)`, `libc6 (>= 2.39)`,
  `libgcc-s1 (>= 4.2)`, `libglib2.0-0t64 (>= 2.54.0)`, `libgtk-4-1 (>= 4.0.0)`,
  `libsoup-3.0-0 (>= 3.0.3)`, `libsqlite3-0 (>= 3.44.0)`,
  `libwebkitgtk-6.0-4 (>= 2.41.4)`.
- `Recommends: x11-utils` (Chromium window attribution only).
- No browser is required. Google Chrome and Brave are optional.
- The binary needs no symbol newer than `GLIBC_2.39`.
- **Unverified:** Ubuntu 26.04 native build, GNOME Shell integration, native
  Wayland window association.

## Install

```sh
sudo apt install ./nexus-desktop_0.1.0-3_amd64.deb   # resolves the dependencies
sudo apt remove nexus-desktop                        # keeps user data
sudo apt purge nexus-desktop                         # keeps user data
```

User data lives in `$XDG_DATA_HOME/nexus` (`~/.local/share/nexus` by default):
database, profiles, downloads, icons and the log. Removal and purge never touch
it, and a reinstall reuses it. Settings live in `$XDG_CONFIG_HOME/nexus`, the
cache in `$XDG_CACHE_HOME/nexus`.

## Verification evidence

Verified in clean Ubuntu 24.04 containers, with the installed package:

| Area | Evidence |
|---|---|
| Package integrity | 6 payload files, `root:root`, modes 0755/0644, no maintainer scripts, `md5sum -c` all OK, no `DEBIAN/` line, no self entry, `dpkg --verify` clean |
| Metadata | name, version, architecture, maintainer and homepage from the artifact; `desktop-file-validate` exit 0; `appstreamcli validate --no-net` exit 0 |
| Provenance | packaged binary SHA-256 `a5cade37…` equals the release binary of the build; source hashes of `src/webkit.rs`, `src/ui/app_window.rs` and `tests/webkit_graphical.rs` equal the working tree |
| M10.6 inclusion | the cleanup message and the interrupted-load branch are in the binary; the M10.6 tests pass in the source of that build |
| Installation | APT resolved 184 dependencies (80 MB); `dpkg -l` shows `0.1.0-3`; first launch created the database at `schema_version=3` |
| Rendering | application window with WebKitGTK 2.52.6 showed a page |
| Download | attachment saved as `downloads/<app-id>/fast.bin`, 25 bytes, exact content, no `.part` left |
| Window-close cancellation | during a slow transfer, closing the window left no `.part`, no `.wkdownload`, no final file; NEXUS stayed alive |
| Shutdown cancellation | during a slow transfer, `NEXUS shutting down` → `NEXUS exited exit_code=ExitCode(0)`; no `.part`, no `.wkdownload`, no final file |
| Data preservation | upgrade `0.1.0-2` → `0.1.0-3` kept 12 stable user files byte-identical; `remove`, `reinstall` and `purge` kept 10 files identical |
| Regression | 10 consecutive complete WebKit suites, 30 of 30 tests each, no failure; 2 complete Chromium suites passed; 230 debug and 229 release tests; `make check` exit 0 |

Not verified: GNOME Shell (grid, shell icon, window association), native Wayland,
Ubuntu 26.04, any real Chromium browser with this build.

## Known limitations

- The package is unsigned. `apt` will warn about a package it cannot
  authenticate.
- No APT repository, no update mechanism, no automatic updates.
- Real GNOME Shell integration and native Wayland window association are
  unverified.
- No Ubuntu 26.04 native build exists.
- `rustfmt` and `clippy` are not installed, so the formatting and lint gates were
  not run.
- An application whose start address is a download is recorded as `Error` after
  the interrupted navigation, although the file is saved. This predates M10.6
  and was not changed here.
- A hard crash can leave `.part` and `.wkdownload` files. They are never
  published, and there is no startup sweep.
- No Windows support. No RAM-saving claim.
- The build comes from an uncommitted working tree; provenance is the file
  hashes above, not a commit.

## Distribution recommendation

This candidate is suitable for **controlled testing by the owner** on Ubuntu
24.04 with a real GNOME session. Do not distribute it publicly yet.

Before public distribution:

1. Run it in a real GNOME Shell session on 24.04 and check the application grid,
   the shell icon and window association.
2. Sign the package and decide on a repository, or state that neither exists.
3. Decide on the `Error` state for download-only start addresses, or document it
   for users.
4. Commit the sources that produced the package, so the artifact has a commit
   identity as well as file hashes.
