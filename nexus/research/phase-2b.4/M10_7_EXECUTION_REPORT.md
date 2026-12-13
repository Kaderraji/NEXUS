# NEXUS M10.7 — Final Ubuntu Release Candidate: Execution Report

Date: 2026-12-13
Gate: **PASS: UBUNTU RELEASE CANDIDATE VERIFIED**

`nexus-desktop_0.1.0-3_amd64.deb` is built from the source that contains the
accepted M10.6 work, installed and used in a clean Ubuntu 24.04 container, and
it keeps user data through upgrade, removal and purge.

## 1. Initial Git state

Recorded before any change.

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged changes | none |
| Porcelain entries | 70 |
| Unstaged tracked files | 25 |
| Untracked entries | 45, including `audit/`, `nexus/data/`, `nexus/packaging/` and the phase reports |
| `audit/` aggregate | `1f1dd66e6c451aa9c1820b78655cfa4c27bfa1d4d343affd983b91092fe6bf19` |

`audit/` was not inspected beyond this aggregate, was not modified and is not
in any package. Nothing was staged, committed, pushed, stashed, reset or
rebased.

## 2. Historical package checksum verification

Recalculated before the build.

| Artifact | Size | SHA-256 | Reported in M10.5 | Match |
|---|---|---|---|---|
| `nexus-desktop_0.1.0-1_amd64.deb` | 977,346 | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` | same | yes |
| `nexus-desktop_0.1.0-2_amd64.deb` | 977,456 | `c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc` | same | yes |

Both files were opened read-only. They keep the same names, sizes and hashes at
the end of the phase. They were copied into test containers for the upgrade
test and were not changed there.

## 3. Source reconciliation

| Item | Value |
|---|---|
| Git HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Tracked modifications used by the build | `nexus/src/webkit.rs`, `nexus/src/ui/app_window.rs`, `nexus/tests/webkit_graphical.rs` (all uncommitted, read from the working tree) |
| Untracked files used by the build | `nexus/packaging/`, `nexus/data/desktop/`, `nexus/data/icons/` |
| M10.6 report identity | `nexus/research/phase-2b.4/M10_6_EXECUTION_REPORT.md` (gate PASS), `M10_6_DOWNLOAD_RELIABILITY.md` |
| Source state | working tree at HEAD plus the M9/M10 changes listed above; no commit exists for them |
| Toolchain | rustc and cargo 1.93.1 |

The M10.6 code is present in that source. Checked item by item:

| M10.6 requirement | Where |
|---|---|
| Cancellation is requested once per download | `DownloadTracker::cancel_all` filters on `ActiveDownload::cancel_requested` |
| Tracking stays alive until the engine's end report | `cancel_all` keeps the entries; `finished` and `failed` remove them |
| `.part` and `.wkdownload` cleanup after the engine released the path | `remove_partial`, called from `failed`, `finished`, and the incomplete and publication-error paths |
| Cleanup failures are logged | `remove_file_logged` with `tracing::error!` |
| Web process stopped at most once | `WebRuntime::terminate_web_process_once` and the `terminated` cell |
| Cancel-only path | `WebRuntime::cancel_downloads` |
| A cancelled or incomplete file is never published | `finished` checks `closed` before publishing; length check before publication |
| `Frame load interrupted` does not replace a download message | `handle_event`, `LoadFailed` branch |

The regression tests are present in `nexus/tests/webkit_graphical.rs`:
`d_a_failed_transfer_removes_its_partial_file`,
`d_stale_partial_files_are_never_published`,
`e_closing_the_window_cancels_an_in_flight_download`,
`e_shutdown_cancels_an_in_flight_download`,
`e_cancellation_racing_with_completion_never_publishes_a_partial_file`,
`e_repeated_cancellation_is_safe`.

No runtime code was changed in this phase. The only source edit was none; the
changed files in this phase are `docs/STATUS.md`, `nexus/packaging/build-deb.sh`
(default version) and `nexus/packaging/README.md` (version examples).

## 4. M10.6 inclusion verification

The package was built from a copy of the working tree inside the build
container. Hashes of that copy and of the repository agree:

| File | Repository | Build copy |
|---|---|---|
| `src/webkit.rs` | `c434a48cbf09da37521d06c87e9a53adf7d127f995b60b5e6f76c91e9f31d4b1` | same |
| `src/ui/app_window.rs` | `bb91d0243efade12b3d6dac5cd95550f2ddee4e22cacf03f69504759b45d2d95` | same |
| `tests/webkit_graphical.rs` | `a5681cacb1ea3f068eedc83b1aedea314d8fa508b5de46e27c60be005c6e8250` | same |

The binary inside the package is byte-identical to the release binary of that
build:

| Binary | SHA-256 |
|---|---|
| `/build/target/release/nexus` in the build container | `a5cade37e49ad7d2008fb8ab07463e9ff470d95aba42693d7cb2c386f68863b1` |
| `usr/bin/nexus` extracted from the package | `a5cade37e49ad7d2008fb8ab07463e9ff470d95aba42693d7cb2c386f68863b1` |

The M10.6 strings are in the packaged binary: `the partial download file could
not be removed` and `Frame load interrupted`. The literal `.wkdownload` is not
a contiguous string in a release build, because the optimiser writes it as two
immediate stores; the debug build of the same source does contain it, and the
behaviour was observed live in the container (section 13). The inclusion claim
rests on the source hashes and the binary hash, not on the version number.

## 5. Documentation updates

`docs/STATUS.md`:

- Added an M10.5 block: identity and metadata fixes, the `md5sums` rule,
  `0.1.0-2` and its install/upgrade evidence, the reviewed M10.4 change, and the
  open cancellation flake. Verdict CONDITIONAL.
- Added an M10.6 block: root cause, the second defect, the correction, and the
  evidence (10 of 10 targeted tests, 10 consecutive suites of 30 tests, 2
  Chromium suites, 230/229 tests, `make check`). Verdict PASS. It states that
  `rustfmt` is not installed.
- Added an M10.7 block: version `0.1.0-3`, its SHA-256, provenance, the Noble
  install and the download results, and the data-preservation result.
- Updated "In progress" to M0–M10.7, and the packaging next step: unsigned, no
  repository, no update mechanism, GNOME Shell and native Wayland still
  unverified.
- Corrected the download limitation: a download still logs one
  `Frame load interrupted` warning, but since M10.6 it no longer replaces the
  download message. Crash leftovers are named.
- The M10.3 and M10.5 history keeps its own wording, including the placeholder
  note that was true then.

`nexus/packaging/build-deb.sh`: default `--version` is `0.1.0-3`.
`nexus/packaging/README.md`: the example build and install lines name
`0.1.0-3`.

No other documentation was rewritten.

## 6. Packaging metadata

| Item | Value |
|---|---|
| Package | `nexus-desktop` |
| Version | `0.1.0-3` |
| Architecture | `amd64` |
| Maintainer | `Kader Raji <kaderraji9@gmail.com>` |
| Homepage | `https://github.com/Kaderraji/NEXUS` |
| Section, Priority | `web`, `optional` |
| Installed-Size | 2752 KiB |
| Depends | `libadwaita-1-0 (>= 1.5~beta)`, `libc6 (>= 2.39)`, `libgcc-s1 (>= 4.2)`, `libglib2.0-0t64 (>= 2.54.0)`, `libgtk-4-1 (>= 4.0.0)`, `libsoup-3.0-0 (>= 3.0.3)`, `libsqlite3-0 (>= 3.44.0)`, `libwebkitgtk-6.0-4 (>= 2.41.4)` |
| Recommends | `x11-utils` |
| Maintainer scripts | none |
| Placeholder identities | none |

`Depends` is generated by `dpkg-shlibdeps` from the Noble-built binary. It is
identical to the `0.1.0-2` line, which matches an unchanged dependency set.
`Recommends: x11-utils` is still justified: it supplies `xwininfo` and `xprop`
for Chromium window attribution only.

Validators on the installed files: `desktop-file-validate` exits 0;
`appstreamcli validate --no-net` exits 0 with "pedantic: 1".

## 7. Build environment

| Item | Value |
|---|---|
| System | Ubuntu 24.04.5 LTS (Noble), Docker container |
| Source mount | repository mounted read-only at `/src`, copied to `/build/src` |
| rustc | 1.93.1 (01f6ddf75 2026-02-11), rustup, minimal profile |
| cargo | 1.93.1 (083ac5135 2025-12-15) |
| GTK | 4.14.5 |
| libadwaita | 1.5.0 |
| WebKitGTK 6.0 | 2.52.6 |
| SQLite | 3.45.1 |
| Build dependencies | `build-essential pkg-config dpkg-dev libgtk-4-dev libadwaita-1-dev libwebkitgtk-6.0-dev libsqlite3-dev curl ca-certificates` |
| Build command | `cargo build --release --locked && cargo build --locked && packaging/build-deb.sh --binary /build/target/release/nexus --version 0.1.0-3 --out /build/deb` |
| Build exit status | 0 |

The build wrote only under `/build`; the repository stayed read-only. Nothing
was installed on the host and no virtual machine was used.

## 8. Build provenance

- `nexus/packaging/build-deb.sh` printed its own `md5sum -c` result and built
  the package with `dpkg-deb --build --root-owner-group`.
- The packaged binary hash equals the build's release binary hash (section 4).
- The changelog entry is generated per build with the build date, so two builds
  of the same source are not byte-identical. This is the established M10.2/M10.5
  behaviour and was not changed.

## 9. Candidate artifact identity

| Item | Value |
|---|---|
| Path | `nexus/target/deb/nexus-desktop_0.1.0-3_amd64.deb` |
| Size | 975,636 bytes |
| Package version (from the artifact) | `0.1.0-3` |
| Control archive | 910 bytes: `control` 907 bytes, `md5sums` 487 bytes |
| Binary | 2,750,096 bytes, stripped PIE, dynamically linked |
| Source state | working tree at `263a7e8c`, with the M10.6 sources as listed in sections 3 and 4 |
| Build environment | section 7 |
| Historical artifacts | `0.1.0-1` and `0.1.0-2` kept, hashes unchanged |

## 10. Candidate SHA-256

`aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062`

Calculated independently with `sha256sum` on the copied artifact on the host
and by the build script inside the container; both agree.

## 11. Package integrity results

| Check | Result |
|---|---|
| Package name | `nexus-desktop` |
| Version | `0.1.0-3` |
| Architecture | `amd64` |
| Maintainer | exact identity |
| Homepage | `https://github.com/Kaderraji/NEXUS` |
| Depends, Recommends | section 6 |
| Installed file list | 6 files, no development files, no test data, no user data, no credentials |
| Ownership and modes | `root:root`; binary 0755; resources and docs 0644; directories 0755 |
| Desktop entry | installed at `/usr/share/applications/io.github.kaderraji.Nexus.desktop`, valid |
| SVG icon | `/usr/share/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg`, valid, registered by the hicolor trigger |
| AppStream metadata | `/usr/share/metainfo/io.github.kaderraji.Nexus.metainfo.xml`, valid |
| Licence and copyright | `/usr/share/doc/nexus-desktop/copyright`, `/usr/share/doc/nexus-desktop/changelog.Debian.gz` |
| Maintainer scripts | none; the control archive holds `control` and `md5sums` only |
| `md5sums` content | 6 payload lines, no `DEBIAN/` line, no self entry, C-locale order |
| `md5sum -c` from the package root | all 6 `OK` |
| `dpkg --verify` after install | clean |

## 12. Noble installation results

Clean `ubuntu:24.04.5` container, no NEXUS present.

- `apt-get install ./nexus-desktop_0.1.0-3_amd64.deb` resolved the dependencies
  from the Noble archive: 184 new packages, 80.0 MB of archives, 330 MB of disk.
- `dpkg -l` reports `ii nexus-desktop 0.1.0-3 amd64`.
- The desktop entry, icon and AppStream file are installed at the correct paths
  and are readable by a non-root user.
- `dpkg --verify nexus-desktop` is silent.
- First launch as a normal user creates
  `~/.local/share/nexus/nexus.db` with `schema_version=3` and one migration set,
  and the dashboard window `NEXUS` (960x640) renders.

## 13. WebKit download behavior

The GUI checks ran in a privileged Noble container with Xvfb, openbox and a
local test server, with the package installed. WebKitGTK 2.52.6
(`libwebkitgtk-6.0-4 2.52.6-0ubuntu0.24.04.2`).

| Check | Result |
|---|---|
| Page render | an application window titled with the app name, header shows `WebKitGTK 2.52.6` |
| Download start | app pointed at an attachment URL: `download destination chosen …/fast.bin.part` |
| Download completion | `download saved …/fast.bin`, 25 bytes, byte content equal to the served body |
| No `.part` after success | yes |
| `.part` during a slow transfer | `.part` (0 bytes) and `.part.wkdownload` (487,440 bytes) present |
| Window close during transfer | closed with the window manager; the download directory became empty: no `.part`, no `.wkdownload`, no final file; NEXUS stayed alive |
| Orderly shutdown during transfer | both windows closed; log shows `NEXUS shutting down` and `NEXUS exited exit_code=ExitCode(0)`; the download directory was empty afterwards |
| Database | `schema_version=3`, `pragma integrity_check` returns `ok` |
| Profile isolation | three applications got three profile directories; the two WebKit apps each have `profiles/<id>/webkit`, the Chromium app has `profiles/<id>/chromium`; each WebKit app has its own `downloads/<app-id>` |
| Chromium absent | a Chromium application shows the dialog `Could not start the application` with the full "no supported browser" message; NEXUS stays usable |

Not verified: GNOME Shell integration (application grid, shell icon rendering),
native Wayland window association, and Chromium with a real browser inside this
phase.

## 14. Upgrade and data-preservation results

Fresh container, fresh home, `0.1.0-2` installed first.

| Step | Result |
|---|---|
| Install `0.1.0-2` | `ii nexus-desktop 0.1.0-2` |
| Create data | one application `Fast`, one completed download `fast.bin` (25 bytes), database at schema 3, a lifecycle history of 2 events |
| Snapshot | 101 files; 12 stable files (database, WAL and SHM, owner lock, profile owner file, downloaded file) |
| Upgrade to `0.1.0-3` | `Unpacking nexus-desktop (0.1.0-3) over (0.1.0-2)`, `Setting up nexus-desktop (0.1.0-3)`, exit 0 |
| Launch `0.1.0-3` | dashboard shows the existing `Fast` application; `schema_version=3` |
| Data after upgrade | the 12 stable files are byte-identical; 101 files before, 401 after, the growth is WebKit cache and GPU cache from the launch |
| Database after upgrade | `integrity_check` = `ok`, application row present, 2 lifecycle events |
| `apt remove` | package files gone (`/usr/bin/nexus` absent), 10 user files identical |
| Reinstall `0.1.0-3` | `ii nexus-desktop 0.1.0-3`, 10 user files identical |
| `apt purge` | desktop entry removed, 10 user files identical, database still readable with the `Fast` row and schema 3 |

Method: `sha256sum` of every file under `~/.local/share/nexus`,
`~/.config/nexus` and `~/.cache/nexus`, compared with `diff`. Only files under
`logs/` and engine caches were excluded from the stable set, because normal
operation writes them.

## 15. Regression results

| Command | Result |
|---|---|
| `cargo check --locked --all-targets` | exit 0 |
| `cargo build --locked` | exit 0 |
| `cargo test --locked` | exit 0, 230 tests, 0 failed |
| `cargo test --release --locked` | exit 0, 229 tests, 0 failed |
| `make check` | exit 0; `fmt: SKIPPED`, `clippy: SKIPPED`, lint OK |
| `cargo fmt --check` | **not run**: `rustfmt` is not installed on this host or in the build container |

Complete WebKit graphical suite, `--ignored --test-threads=1`, ten consecutive
runs:

| Run | Exit | Tests passed | Failed | Stray `.part` |
|---|---|---|---|---|
| 1 | 0 | 30 | 0 | 0 |
| 2 | 0 | 30 | 0 | 0 |
| 3 | 0 | 30 | 0 | 0 |
| 4 | 0 | 30 | 0 | 0 |
| 5 | 0 | 30 | 0 | 0 |
| 6 | 0 | 30 | 0 | 0 |
| 7 | 0 | 30 | 0 | 0 |
| 8 | 0 | 30 | 0 | 0 |
| 9 | 0 | 30 | 0 | 0 |
| 10 | 0 | 30 | 0 | 0 |

Chromium graphical suite:

| Run | Result |
|---|---|
| 1 | all tests passed |
| 2 | all tests passed |

No assertion was weakened and no timeout was increased in this phase.

## 16. Remaining limitations

- Real GNOME Shell integration is unverified: application grid entry, shell icon
  rendering and window association have no test.
- Native Wayland window association is unverified.
- No Ubuntu 26.04 native build exists; the 26.04 claim rests on `GLIBC_2.39`
  only.
- The package is unsigned and no APT repository or automatic update exists.
- No Windows support exists.
- No RAM-saving measurement supports a claim.
- `rustfmt` and `clippy` are not installed; the formatting and lint gates are
  not part of this result.
- Behaviour found during the install test, not fixed here: an application whose
  start address is a download is recorded as `Error` in the dashboard after the
  interrupted navigation, although the file is saved. This comes from the
  load-failure observation and predates M10.6. Fixing it would change runtime
  behaviour, which this packaging phase must not do.
- A hard crash can still leave `.part` and `.wkdownload` files; they are never
  published. There is no startup sweep.
- The package was built from an uncommitted working tree. Provenance is given by
  the file hashes in section 4, not by a commit.

## 17. Final Git state

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (unchanged) |
| Staged changes | none |
| Porcelain entries | 72 (70 before, plus the two new reports; `docs/STATUS.md`, `nexus/packaging/` were already listed) |
| `audit/` aggregate | `1f1dd66e6c451aa9c1820b78655cfa4c27bfa1d4d343affd983b91092fe6bf19` (unchanged) |
| `0.1.0-1` SHA-256 | `e29d5d25…` (unchanged) |
| `0.1.0-2` SHA-256 | `c615180c…` (unchanged) |
| `0.1.0-3` SHA-256 | `aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062` |

Nothing was published or distributed. The test containers, the local test image
and the test volumes were removed after the checks.
