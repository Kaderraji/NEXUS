# NEXUS M10.5 — Release Candidate

Date: 2026-12-12
Gate: **CONDITIONAL**

## Candidate

| Item | Value |
|---|---|
| Package | `nexus-desktop` |
| Version | `0.1.0-2` |
| Architecture | `amd64` |
| File | `nexus-desktop_0.1.0-2_amd64.deb` |
| Path | `nexus/target/deb/nexus-desktop_0.1.0-2_amd64.deb` |
| Size | 977,456 bytes |
| SHA-256 | `c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc` |
| Maintainer | `Kader Raji <kaderraji9@gmail.com>` |
| Homepage | `https://github.com/Kaderraji/NEXUS` |

The previous artifact `nexus-desktop_0.1.0-1_amd64.deb`
(SHA-256 `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a`)
is kept unchanged. `0.1.0-2` replaces it.

## Ubuntu compatibility

- Built on Ubuntu 24.04.5 LTS (Noble).
- `Depends` comes from `dpkg-shlibdeps` on Noble: `libadwaita-1-0 (>= 1.5~beta)`,
  `libc6 (>= 2.39)`, `libgcc-s1 (>= 4.2)`, `libglib2.0-0t64 (>= 2.54.0)`,
  `libgtk-4-1 (>= 4.0.0)`, `libsoup-3.0-0 (>= 3.0.3)`, `libsqlite3-0 (>= 3.44.0)`,
  `libwebkitgtk-6.0-4 (>= 2.41.4)`.
- `Recommends: x11-utils`. No browser is required. Chrome and Brave are optional.
- The binary needs no symbol newer than `GLIBC_2.39`, so Ubuntu 26.04 also runs
  it.
- Qualifications: installation and launch were checked in Noble containers with
  Xvfb, not in a GNOME Shell session. No Ubuntu 26.04 native build exists, and
  no upgrade was tested on 26.04.

## Install

```sh
sudo apt install ./nexus-desktop_0.1.0-2_amd64.deb   # resolves the dependencies
```

Upgrade from `0.1.0-1`:

```sh
sudo apt install ./nexus-desktop_0.1.0-2_amd64.deb
```

Remove, and purge:

```sh
sudo apt remove nexus-desktop    # keeps user data
sudo apt purge nexus-desktop     # also keeps user data
```

User data lives in `~/.local/share/nexus` (database, profiles, downloads, icons,
log), `~/.config/nexus` and `~/.cache/nexus`. No package step touches it.

The package is unsigned and there is no APT repository. APT shows an unsigned
local file; that is expected for this candidate.

## Verification evidence

| Check | Result |
|---|---|
| `md5sum -c` from the extracted package root | all 6 payload files `OK` |
| `md5sums` content | payload files only; no `DEBIAN/` line, no self entry |
| Maintainer and Homepage in `DEBIAN/control` | present, exact values |
| Changelog trailer | `Kader Raji <kaderraji9@gmail.com>` |
| `appstreamcli validate --no-net` | exit 0, valid |
| `desktop-file-validate` | exit 0 |
| Payload | 6 files, `root:root`, `0755` binary, `0644` data |
| Maintainer scripts, `conffiles`, `$HOME` files | none |
| Desktop entry, icon, metainfo, licence | byte-identical to the repository |
| Binary | stripped PIE, 11 shared libraries, `GLIBC_2.39` floor, `ldd` 0 missing |
| M10.4 download correction | present in the packaged binary |
| Noble install and upgrade | success for `0.1.0-1` and `0.1.0-2` |
| Applications and database start | `schema_version=3`, primary instance and lock acquired |
| User data through upgrade and launch | 4 of 4 files identical (log grows on launch) |
| User data through remove, reinstall, purge | 4 of 4 files identical |
| `cargo check`, `build`, `test`, `test --release`, `make check` | exit 0 |
| Chromium graphical suite | 27 of 27 passed |
| WebKit graphical suite | 26 of 27 passed in two full runs; the failing test changes between runs |

The source state is the working tree at HEAD
`263a7e8cd44f26f1ae7a1367f7ea69d518321545` plus the uncommitted M9/M10 work.
The M10.5 key hashes are listed in the execution report, section 6.

## Known limitations

1. **Download cancellation can leave a `.part` file.** Closing a window or
   shutting down during a slow download leaves the temporary file in the
   application's download directory in about half the runs. Nothing is
   overwritten, published or exposed. The defect is older than this phase and
   is not caused by the included change. It makes the WebKit graphical suite
   unstable.
2. Downloads work for links and attachment responses. A response the engine
   cannot display is saved for `http` and `https` links, not for other schemes.
3. Popups, uploads and every permission request are refused. There is no UI for
   them.
4. Chromium applications need X11/XWayland and `x11-utils` for attribution.
   Native Wayland Chromium windows are not attributed.
5. GNOME Shell integration (grid, dock, window association, launch feedback) is
   not verified. The candidate was tested in containers with Xvfb.
6. No automatic unloading, scheduler, backup, profile deletion or cross-engine
   migration.
7. A database from a newer NEXUS is refused at startup; the file is not changed.
8. Hard-killing NEXUS can leave a row marked `Active` until the next start
   reconciles it.
9. The package is unsigned and has no repository. There is no update path.

## Distribution recommendation

**Controlled distribution only. Not for public release.**

The candidate may go to a small group of users. Use these rules:

- Give the exact file name and SHA-256 above. Ask users to check the SHA-256
  before they install.
- State the known limitations, especially the leftover `.part` file and the
  unsigned status.
- Tell users this is a release candidate. Ask them to report problems.
- Do not publish to a repository. Do not announce a public release.

Before a public release:

- Fix the `.part` leftover in the cancellation path, then give the WebKit
  graphical suite two clean full runs.
- Sign the package and set up a repository, or state an explicit manual-install
  policy.
- Complete a real Ubuntu 24.04 GNOME Shell check.
- Publish release notes that repeat the limitations above.
