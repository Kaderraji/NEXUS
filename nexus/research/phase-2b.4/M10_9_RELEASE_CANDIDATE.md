# NEXUS — Ubuntu Release Candidate 0.1.0-4

Date: 2026-12-13
Gate: **PASS: UBUNTU RELEASE CANDIDATE VERIFIED**
Status: built and verified, **not published and not distributed**

## Candidate

| Item | Value |
|---|---|
| Package | `nexus-desktop` |
| Version | `0.1.0-4` |
| Architecture | `amd64` |
| File | `nexus-desktop_0.1.0-4_amd64.deb` |
| Path | `nexus/target/deb/nexus-desktop_0.1.0-4_amd64.deb` |
| Size | 981,196 bytes |
| SHA-256 | `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214` |
| Built | 2026-12-13 10:10 UTC, Ubuntu 24.04.5 container |
| Maintainer | `Kader Raji <kaderraji9@gmail.com>` |
| Homepage | `https://github.com/Kaderraji/NEXUS` |

This candidate contains the accepted M10.8 download-outcome work.

The earlier candidates are kept unchanged:

- `nexus-desktop_0.1.0-1_amd64.deb`, SHA-256 `e29d5d25…`
- `nexus-desktop_0.1.0-2_amd64.deb`, SHA-256 `c615180c…`
- `nexus-desktop_0.1.0-3_amd64.deb`, SHA-256 `aed13743…`

## Contents

| Path | Mode | Content |
|---|---|---|
| `/usr/bin/nexus` | 0755 | release executable, 2,756,832 bytes |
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
- **Unverified:** Ubuntu 26.04 native build, GNOME Shell integration, native
  Wayland window association.

## Install

```sh
sudo apt install ./nexus-desktop_0.1.0-4_amd64.deb   # resolves the dependencies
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
| Provenance | packaged binary SHA-256 `7d06db36…` equals the release binary of the build byte-for-byte; source hashes equal the working tree |
| M10.8 inclusion | `DownloadOutcome`, the download-triggered interruption flag and all seven regression tests are in the released source; no M10.8 line was changed |
| Installation | APT resolved the dependencies; `dpkg -l` shows `0.1.0-4`; first launch created the database at `schema_version=3` |
| Rendering | application window with WebKitGTK 2.52.6 showed a page |
| Successful direct download | app state `active`, reason `the launch saved a download`, exact file saved, no `.part` |
| Genuine failure | unreachable address still gives `Error` / `the page failed to load` |
| Failed download | truncated transfer gives `Error` / `the launch download failed`; no file |
| Cancelled download | window close during a slow transfer removes `.part` and `.wkdownload`; state `Error` with the window-close reason |
| Profile isolation | five applications, five profile directories, one engine directory each |
| Chromium absent | `Could not start the application` dialog; NEXUS stays usable |
| Upgrade | `0.1.0-3` → `0.1.0-4` kept every stable user file identical except the SQLite SHM index; remove, reinstall and purge kept the data readable |
| Regression | 230 debug and 229 release tests pass; `make check` exit 0; 10 WebKit graphical suites (37/37 each) and 2 Chromium graphical suites pass |

## Known limitations

- Real GNOME Shell integration (application grid, shell icon rendering, window
  association) is not verified.
- Native Wayland window association is not verified.
- Ubuntu 26.04 native build is not verified.
- The package is unsigned; no APT repository and no update mechanism exist.
- Windows support is not implemented and no RAM savings are claimed.
- A direct download cancelled by closing the window is not reported as
  successful: it ends in `Error` with `the window closed before the launch
  completed`, the accepted M10.8 behaviour.
- A crashed web process can leave `.part` and `.wkdownload` files; they are
  never published.
- `rustfmt` and Clippy were not available, so those gates were not run.

## Distribution recommendation

The candidate is ready for a distribution decision, not for publication yet.
Before release, decide on package signing and an APT repository, and test a real
GNOME Shell session on Ubuntu 24.04. Publication and signing are outside this
phase.
