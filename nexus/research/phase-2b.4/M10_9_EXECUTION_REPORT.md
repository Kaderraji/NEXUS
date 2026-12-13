# NEXUS M10.9 — Ubuntu Release Candidate 0.1.0-4: Execution Report

Date: 2026-12-13
Phase: 2B.4 / M10.9
Gate: **PASS: UBUNTU RELEASE CANDIDATE VERIFIED**

`nexus-desktop_0.1.0-4_amd64.deb` was built on Ubuntu 24.04.5 from the working
tree that contains the accepted M10.8 source, installed in clean Noble
containers, exercised through the real graphical interface, and checked for
upgrade and data preservation. It is **not published and not distributed**.

## 1. Initial Git state

Recorded before any change in this phase.

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged changes | none |
| Porcelain entries | 74 |
| Tracked files with unstaged changes | 25 |
| Untracked entries | 49, including `audit/`, `nexus/data/`, `nexus/packaging/` and the phase reports |
| `git diff \| sha256sum` | `73838010289b1a2e7cceb62b9789ed08c230af17e0f2f1b984df9190c906cf45` |

The root-level `audit/` directory was not modified, moved or staged.

### 1.1 Historical package artifacts

Recalculated before the build. All three match the recorded values and were not
overwritten, renamed or modified.

| Artifact | Size | SHA-256 (start = end) |
|---|---|---|
| `nexus/target/deb/nexus-desktop_0.1.0-1_amd64.deb` | 977,346 | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` |
| `nexus/target/deb/nexus-desktop_0.1.0-2_amd64.deb` | 977,456 | `c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc` |
| `nexus/target/deb/nexus-desktop_0.1.0-3_amd64.deb` | 975,636 | `aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062` |

## 2. M10.8 source reconciliation

Source hashes of the release build:

| File | SHA-256 |
|---|---|
| `nexus/src/core/coordinator.rs` | `51fddef71d6712d7c3a70cd3c18fb61af34e20c8c38935ddcf52292788d4cc43` |
| `nexus/src/webkit.rs` | `4f03c3d3357d2e3dc02e223c4ef1916e0cd1c98fc84a6d11efc237e96b54663a` |
| `nexus/src/ui/app_window.rs` | `953c1b1427320a601efb8e5307fdda6a3e33def13b0707e3161f2923b53e8c5c` |
| `nexus/tests/webkit_graphical.rs` | `861f31466bc14761a92b30b28b9f40510ab092825f4fef8e33fd238fb8d9e3bf` |

| Requirement | Evidence in the build source |
|---|---|
| `Observation::DownloadOutcome { saved }` exists | `coordinator.rs:151`, decided at `:823-825` |
| Saved download in `Launching` becomes `Active` | `:825` records `the launch saved a download` |
| Failed download in `Launching` records an error | `:823-825` records `the launch download failed` |
| `Active`, `Idle`, terminal states ignore the observation | `:876`, `:903` |
| Generation/token checks remain in force | existing `Coordinator::observe` / `accept_for` unchanged |
| Per-view flag set right after `decision.download()` | `webkit.rs`, `download_took_over.set(true)` in the same call |
| Load-failure handler consumes and clears the flag | `webkit.rs`, `download_took_over.replace(false)` |
| Event identifies a download-triggered interruption | `WebEvent::LoadFailed { interrupted_by_download }` |
| No dependence on `download_started` arriving first | the flag is set before any download object exists |
| Expected interruption creates no page failure | `app_window.rs:521`, `if interrupted_by_download` branch |
| M10.6 banner behaviour intact | banner still shown and hidden by the same paths |
| `DownloadSaved` / `DownloadFailed` report through `observe` | `app_window.rs:603`, `:611` |
| Stale outcomes refused | generation/token check in `observe`, tested by `i_a_stale_download_outcome_cannot_change_a_newer_launch` |

M10.8 regression tests present in the release source:

1. `i_a_successful_direct_download_does_not_create_an_error_state`
2. `i_a_genuine_navigation_failure_is_still_reported`
3. `i_a_failed_direct_download_is_not_a_successful_launch`
4. `i_a_cancelled_direct_download_is_not_a_success`
5. `i_ordinary_page_navigation_keeps_the_existing_lifecycle`
6. `i_a_stale_download_outcome_cannot_change_a_newer_launch`
7. `i_a_completion_racing_a_cancellation_is_deterministic`

No M10.8 source line was changed during packaging.

## 3. Documentation changes

`docs/STATUS.md`:

- M10.8 block added before this phase (recorded the correction, the event order,
  the accepted cancellation limitation, the tests and the skipped format/lint
  gates, and that `0.1.0-3` does not contain M10.8).
- M10.9 block added after the build, with the artifact identity, provenance,
  installation and behavioural evidence and the remaining limitations.
- "In progress", "Next steps" 8 and 9 and the blockers text adjusted to name
  `0.1.0-4` as the current candidate while keeping the historical ones.

No other documentation was rewritten.

## 4. Packaging metadata

Reported from the installed artifact (`dpkg-deb -f` and the control file):

| Field | Value |
|---|---|
| Package | `nexus-desktop` |
| Version | `0.1.0-4` |
| Architecture | `amd64` |
| Maintainer | `Kader Raji <kaderraji9@gmail.com>` |
| Homepage | `https://github.com/Kaderraji/NEXUS` |
| Section / Priority | `web` / `optional` |
| Installed-Size | 2,760 KiB |
| Depends | `libadwaita-1-0 (>= 1.5~beta)`, `libc6 (>= 2.39)`, `libgcc-s1 (>= 4.2)`, `libglib2.0-0t64 (>= 2.54.0)`, `libgtk-4-1 (>= 4.0.0)`, `libsoup-3.0-0 (>= 3.0.3)`, `libsqlite3-0 (>= 3.44.0)`, `libwebkitgtk-6.0-4 (>= 2.41.4)` |
| Recommends | `x11-utils` |

`Depends` is generated by `dpkg-shlibdeps` from the release binary in the Noble
environment. The version does not appear in the binary or the metadata except
in the control file and the changelog staged by the script.

## 5. Noble build environment

| Item | Value |
|---|---|
| Distribution | Ubuntu 24.04.5 LTS (Noble), clean `ubuntu:24.04` container |
| Compiler | `rustc 1.93.1 (01f6ddf75 2026-02-11)` |
| Cargo | `cargo 1.93.1 (083ac5135 2025-12-15)` |
| GTK | 4.14.5 |
| libadwaita | 1.5.0 |
| WebKitGTK | 2.52.6 |
| SQLite | 3.45.1 |
| Build command | `cargo build --release --locked`, then `packaging/build-deb.sh --binary … --version 0.1.0-4 --out /out` |
| Build exit status | 0 |
| Debug build | `cargo build --locked`, exit 0 |

## 6. Source-state provenance

| Item | Value |
|---|---|
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Working-tree diff hash | `73838010289b1a2e7cceb62b9789ed08c230af17e0f2f1b984df9190c906cf45` |
| Source used for the build | copied byte-for-byte from `/home/derka/Documents/Proj/light` into the container |
| Source hashes in the container | equal to section 2 |

The M10.8 implementation and its regression tests were compiled into the release
binary, not taken on trust from the version string: the resulting binary is
byte-identical to the release binary built from the reconciled tree (section 7),
and the reconciled tree contains the M10.8 code paths listed in section 2.

## 7. Binary and package identity

| Item | Value |
|---|---|
| Release binary size | 2,756,832 bytes |
| Release binary SHA-256 | `7d06db369d22e75dd2e95af17e755a19859ff0b5982ebbe02e12fb9f38dc39b2` |
| Binary extracted from the `.deb` | same size, same SHA-256 |
| Comparison | `cmp` silent; **byte-identical** |
| Package file | `nexus/target/deb/nexus-desktop_0.1.0-4_amd64.deb` |
| Package size | 981,196 bytes |
| Package SHA-256 | `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214` |

## 8. Package integrity

`dpkg-deb -R` extraction and inspection:

- Payload is exactly six files:

| Path | Mode | Owner |
|---|---|---|
| `/usr/bin/nexus` | 0755 | `root:root` |
| `/usr/share/applications/io.github.kaderraji.Nexus.desktop` | 0644 | `root:root` |
| `/usr/share/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg` | 0644 | `root:root` |
| `/usr/share/metainfo/io.github.kaderraji.Nexus.metainfo.xml` | 0644 | `root:root` |
| `/usr/share/doc/nexus-desktop/copyright` | 0644 | `root:root` |
| `/usr/share/doc/nexus-desktop/changelog.Debian.gz` | 0644 | `root:root` |

- `md5sum -c DEBIAN/md5sums` from the extracted root: all six OK.
- `md5sums` lists payload files only: no `DEBIAN/` entry and no self entry.
- `DEBIAN/` holds only `control` and `md5sums`; **no maintainer scripts**.
- No development files, no temporary files, no user data, no credentials, no
  test artifacts.
- `dpkg --verify nexus-desktop` is silent in the installed container.
- `desktop-file-validate …desktop`: exit 0.
- `appstreamcli validate --no-net …metainfo.xml`: exit 0 (one pedantic note,
  same as `0.1.0-3`).
- Package SHA-256 calculated independently from the file: matches section 7.

## 9. Clean Noble installation

Clean `ubuntu:24.04` container, no NEXUS present, package installed with APT
(281 packages installed in that container including the graphical test tools):

| Check | Result |
|---|---|
| APT dependency resolution | `libwebkitgtk-6.0-4`, GTK 4, libadwaita and the rest resolved from the Noble archive |
| Package installation | `ii nexus-desktop 0.1.0-4 amd64` |
| Desktop entry | `/usr/share/applications/io.github.kaderraji.Nexus.desktop` present |
| Icon | `/usr/share/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg` present |
| AppStream | `/usr/share/metainfo/io.github.kaderraji.Nexus.metainfo.xml` present |
| Application launch | `nexus` starts as an unprivileged user under Xvfb |
| Dashboard initialisation | window `NEXUS` renders; empty state shown |
| WebKit rendering | an application window titled with the app name shows `WebKitGTK 2.52.6` |
| Database | `schema_version=3`, migrations 1–3 applied, `pragma integrity_check` = `ok` |
| Profile isolation | five applications got five profile directories; four `webkit` and one `chromium` |

## 10. M10.8 behaviour verification (installed package, real UI)

All checks were made by driving the installed `nexus` through its own dialog and
reading the persisted database and the runtime log.

| Check | Method | Result |
|---|---|---|
| Successful direct download | app `Fast` → `http://127.0.0.1:8099/fast` (attachment) | state `active`, reason `the launch saved a download`, `fast.bin` (23 bytes) saved, no `.part` |
| No false page error | same run, log and history | only `launching → active`; no `Error` |
| Genuine navigation failure | app `Broken` → `http://127.0.0.1:8098/` (connection refused) | state `Error`, reason `the page failed to load`, `interrupted_by_download=false` |
| Failed direct download | app `Failed` → `/broken` (declared length, truncated body) | state `Error`, reason `the launch download failed`; no file, no `.part` |
| Cancelled direct download | app `Slow` → `/slow`, window closed during transfer | `.part` and `.part.wkdownload` existed during the transfer; after close both are gone and there is no final file; state `Error` with reason `the window closed before the launch completed` |
| M10.6 banner | successful run | banner `Saved fast.bin to …` visible; application listed as unloaded after window close |
| Chromium absent | engine `Chromium family` | dialog `Could not start the application` with the full no-browser message; NEXUS stays usable |
| Profile isolation | five applications | one profile directory per application |

Database after the run: `pragma integrity_check` = `ok`, schema version 3.

## 11. Upgrade and data preservation

Fresh container, fresh home, `0.1.0-3` installed first, then `0.1.0-4`.

| Step | Result |
|---|---|
| Install `0.1.0-3` | `ii nexus-desktop 0.1.0-3` |
| Create data | one application `Fast`, one completed download `fast.bin` (23 bytes), schema 3, two lifecycle events (`launching → error`, the known `0.1.0-3` behaviour) |
| Files before | 12 files under data, config and cache; 6 stable files (database, WAL, SHM, owner lock, profile owner file, downloaded file) |
| Upgrade | `Unpacking nexus-desktop (0.1.0-4) over (0.1.0-3)`, `Setting up nexus-desktop (0.1.0-4)`, exit 0 after an orderly shutdown (`NEXUS exited exit_code=ExitCode(0)`) |
| Launch `0.1.0-4` | dashboard window visible; application `Fast` present; schema 3; `integrity_check` = `ok` |
| Stable files after upgrade | identical except `nexus.db-shm`, which is the SQLite shared-memory index and changes on every open |
| `apt remove` | package files gone; the 6 stable files unchanged (same exception) |
| Reinstall | `ii nexus-desktop 0.1.0-4`; stable files identical (same exception) |
| `apt purge` | desktop entry removed; stable files identical (same exception); database still readable with the `Fast` row and `integrity_check` = `ok` |

Method: `sha256sum` of every file under `~/.local/share/nexus`,
`~/.config/nexus` and `~/.cache/nexus`, with engine caches, `gpu` caches and
`logs/` excluded because normal operation writes them; compared with `diff`.

## 12. Regression results

Host environment (the environment that has the browsers and the display):

| Command | Result |
|---|---|
| `cargo check --locked --all-targets` | exit 0 (also run in the Noble container) |
| `cargo build --locked` | exit 0 |
| `cargo test --locked` | exit 0, **230 passed, 0 failed** |
| `cargo test --release --locked` | exit 0, **229 passed, 0 failed** |
| `make check` | exit 0; `fmt: SKIPPED`, `clippy: SKIPPED`, `lint: python and bash syntax OK` |
| `cargo fmt --check` | **not run**: `rustfmt` is not installed |
| Clippy | **not run**: `cargo-clippy` is not installed |

WebKit graphical suite, ten consecutive complete runs, in the Noble test
container with the packaged source, as an unprivileged user under Xvfb:

| Run | Exit | Tests | New `.part` / `.wkdownload` |
|---|---|---|---|
| 1 | 0 | 37/37 | 0 |
| 2 | 0 | 37/37 | 0 |
| 3 | 0 | 37/37 | 0 |
| 4 | 0 | 37/37 | 0 |
| 5 | 0 | 37/37 | 0 |
| 6 | 0 | 37/37 | 0 |
| 7 | 0 | 37/37 | 0 |
| 8 | 0 | 37/37 | 0 |
| 9 | 0 | 37/37 | 0 |
| 10 | 0 | 37/37 | 0 |

Chromium graphical suite, two complete runs on the host display (Chrome
158.0.8127.107, Brave installed):

| Run | Result |
|---|---|
| 1 | all tests passed, exit 0 |
| 2 | all tests passed, exit 0 |

Failed attempts, recorded rather than hidden: the Chromium suite was first tried
inside a fresh Noble container with the host Chrome mounted read-only. The first
attempt lacked `x11-utils` and could not see the browser window; later attempts
with `x11-utils` and openbox still failed window-close assertions because the
browser process outlived the test-only X client kill in that container. These
attempts were environmental, not source failures; the two complete runs above
were then made in the established host graphical environment, where the suite
passes. No assertion was weakened and no timeout was increased.

## 13. Remaining limitations

- Real GNOME Shell integration (application grid, shell icon rendering, window
  association) remains unverified; the container only proves X11/Xvfb rendering.
- Native Wayland window association is unverified.
- Ubuntu 26.04 native build is unverified.
- Package signing is not implemented; no APT repository and no update mechanism.
- Windows support is not implemented.
- A direct download cancelled by closing the window still ends in `Error` with
  `the window closed before the launch completed`; this accepted M10.8
  limitation was not redesigned.
- A crashed web process can still leave `.part` and `.wkdownload` files, which
  are never published.
- `rustfmt` and Clippy were not run at all.

## 14. Final Git state

Nothing was staged, committed, pushed, stashed, reset or rebased. The working
tree still holds all Phase 2B.4 work plus the two M10.9 reports (76 porcelain
entries, 25 modified tracked files); the new package lives in
`nexus/target/deb/` beside the three historical artifacts, and its SHA-256 was
recalculated from that location and matches section 7.
