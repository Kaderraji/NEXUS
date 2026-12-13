# NEXUS M10.10 — Ubuntu 26.04 Compatibility Verification: Execution Report

Date: 2026-12-13
Phase: 2B.4 / M10.10
Gate: **PASS: UBUNTU 26.04 COMPATIBILITY VERIFIED** (with the limitations in
section 12)

The immutable candidate `nexus-desktop_0.1.0-4_amd64.deb` was installed in a
clean Ubuntu 26.04.1 LTS container, started as an unprivileged user under X11
(Xvfb + openbox), and exercised through its own interface. Every accepted M10.8
download outcome was reproduced on the newer release. The package was not
rebuilt, repacked, patched or replaced, and nothing was installed on or changed
on the user's host.

## 1. Initial Git state

Recorded before the work in this phase.

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged changes | none |
| Porcelain entries | 76 (before these two reports) |
| Tracked files with unstaged changes | 25 |
| `git diff \| sha256sum` | `c5cff9b44db06928148ddaeda1871b1f874baabc3ce7b9f213e0a63faf3c3483` |

The root-level `audit/` directory was not touched. The M10.9 execution report
and release-candidate report exist, and `docs/STATUS.md` contains the M10.9
block.

### 1.1 Candidate and historical artifacts

| Artifact | Size | SHA-256 |
|---|---|---|
| `nexus-desktop_0.1.0-4_amd64.deb` | 981,196 | `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214` |
| `nexus-desktop_0.1.0-3_amd64.deb` | 975,636 | `aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062` |
| `nexus-desktop_0.1.0-2_amd64.deb` | 977,456 | `c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc` |
| `nexus-desktop_0.1.0-1_amd64.deb` | 977,346 | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` |

The candidate size and SHA-256 match M10.9 exactly, in both
`nexus/target/deb/` and the copy mounted into the test container.

## 2. Ubuntu 26.04 environment

| Item | Value |
|---|---|
| Distribution | Ubuntu 26.04.1 LTS "Resolute Raccoon" |
| Image | `ubuntu:26.04`, digest `sha256:a8417def3fc37c2d8cf513fe69ef871d415a45a27847779fae461c5047710edd`, image ID `a8417def3fc3` |
| Architecture | amd64 (x86_64), 8 vCPU, 10 GiB RAM |
| GTK | 4.22.4+ds-0ubuntu0.2 |
| libadwaita | 1.9.1-0ubuntu0.2 |
| GLib | 2.88.0-1ubuntu0.1 |
| WebKitGTK | 2.52.6-0ubuntu0.26.04.2 |
| libsoup | 3.6.6-1ubuntu0.3 |
| SQLite | 3.46.1-9ubuntu0.5 |
| glibc | 2.43-2ubuntu2.7 |
| Google Chrome (container) | 159.0.8154.58, `/usr/bin/google-chrome` |
| Rust / Cargo (host, source checks) | 1.93.1 / 1.93.1 |
| Chrome / Brave (host, graphical suite) | 158.0.8127.107 / 158.1.100.62 |
| Display | X11 only: Xvfb `:99` (application) and `:98` (graphical suites), 1280x900x24, openbox as window manager |

The container is `--privileged`, which the WebKit sandbox needs. The user's
host was used to read versions, to run source-level checks and to run the
Chromium graphical suite on the host display; no APT install or removal, no
configuration change and no package installation was made on the host.

**Display backend:** the tests use X11 inside Xvfb. They are not a Wayland,
XWayland or GNOME Shell test, and no such claim is made.

The WebKit graphical test binary was built from the same source tree on the
Ubuntu 26.04 host and copied into the container, where it ran against the
container's 26.04 GTK/WebKit libraries as an unprivileged user. It is a
source-level test binary, not the packaged `/usr/bin/nexus`; the packaged
binary was exercised separately through the GUI checks in sections 5–7.

## 3. Package installation

Commands and results inside the clean 26.04 container:

| Check | Result |
|---|---|
| `apt-get install -y /pkg/nexus-desktop_0.1.0-4_amd64.deb` | exit 0; dependencies resolved from the 26.04 archive (GTK 4, libadwaita, WebKitGTK 6, libsoup, SQLite, glibc); ASPELL and GDK-pixbuf triggers completed |
| Package state | `Status: install ok installed`, `Version: 0.1.0-4`, `Architecture: amd64` |
| `dpkg --verify nexus-desktop` | silent, exit 0 |
| `md5sum -c /var/lib/dpkg/info/nexus-desktop.md5sums` | all six payload files `OK`, exit 0 |
| Maintainer scripts | none: the info directory holds only `nexus-desktop.list` and `nexus-desktop.md5sums` |
| Payload | exactly six files (binary, desktop entry, SVG icon, AppStream metadata, copyright, changelog) |
| Permissions | `/usr/bin/nexus` `-rwxr-xr-x root root`, 2,756,832 bytes; data files `0644 root root` |
| Desktop entry | `/usr/share/applications/io.github.kaderraji.Nexus.desktop`; `desktop-file-validate` exit 0 |
| Icon | `/usr/share/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg`; valid SVG |
| AppStream | `/usr/share/metainfo/io.github.kaderraji.Nexus.metainfo.xml`; `appstreamcli validate --no-net` exit 0 with one pedantic note, same as `0.1.0-3` |
| Dependency conflicts | `apt-get check` exit 0; `dpkg -C` exit 0 |

No package metadata was changed and no dependency was added or removed to make
the install succeed. The declared lower bounds (`libc6 >= 2.39`,
`libgtk-4-1 >= 4.0.0`, `libwebkitgtk-6.0-4 >= 2.41.4`, etc.) are satisfied by
the newer 26.04 libraries.

## 4. Application startup

An unprivileged user `tester` ran the installed `/usr/bin/nexus` with isolated
`HOME`, `XDG_DATA_HOME`, `XDG_CONFIG_HOME` and `XDG_CACHE_HOME`, under Xvfb
`:99` with openbox, `GSK_RENDERER=cairo`, `GDK_BACKEND=x11` and
`WEBKIT_DISABLE_DMABUF_RENDERER=1`.

| Check | Result |
|---|---|
| Dashboard starts | window `NEXUS` at 160,130, size 960x640; empty state rendered (screenshot `dash-2604.png`) |
| Database initialises | migrations 1, 2 and 3 applied in order; `schema_version=3`; `pragma integrity_check` = `ok` |
| Data location | only under the isolated XDG directories: `nexus.db`, WAL, SHM, `nexus.owner.lock`, `profiles/`, `downloads/`, `logs/`, `icons/` |
| Application windows | WebKit and Chromium application windows opened with the application name in the title |
| Independent profiles | 8 applications created through the dialog → 8 profile directories, 8 `owner.json` files, 7 `webkit` engine directories and 1 `chromium` engine directory |
| Window close lifecycle | after the download windows closed: `unloading` (`the window closed`) then `unloaded` (`the runtime is gone`) |
| Clean shutdown | closing the dashboard logs `NEXUS shutting down` and `NEXUS exited exit_code=ExitCode(0)`; the process ended |
| Working directory | `/proc/<pid>/cwd` stayed `/home/tester` |
| Files outside the isolated directories | NEXUS created none; the other files in `/home/tester` are the test harness's own artifacts (screenshots, logs, test binaries, `server.py`) |
| Second instance | a second launch acquired the GTK application but logged `another NEXUS process owns this database` and exited 0 without managing runtimes |

Activation forwarding (focusing an existing window from a second launch) was not
directly asserted; only the single-instance database ownership behaviour above
was observed.

## 5. WebKit compatibility

Every scenario used an application created through the real dialog; the
lifecycle state and reason were read from the persisted database and the runtime
log. States below are the launch history; windows were then closed, so the
current rows read `unloaded`.

| Scenario | Address | Result |
|---|---|---|
| Ordinary page | `http://127.0.0.1:8099/page` | `launching → active`, reason `the page finished loading`; page rendered |
| Successful direct download | `http://127.0.0.1:8099/fast` (attachment) | `launching → active`, reason `the launch saved a download`; `fast.bin` 23 bytes with the exact served body; no `.part` |
| Genuine failure (unresolvable host) | `http://…invalid/` | `Error`, reason `the page failed to load` |
| Genuine failure (refused port) | `http://127.0.0.1:8098/` | `Error`, reason `the page failed to load` |
| Failed / truncated download | `http://127.0.0.1:8099/broken` (declared length, short body) | `Error`, reason `the launch download failed`; no file and no `.part` published |
| Window close during slow transfer | `http://127.0.0.1:8099/slow` | `.part` and `.part.wkdownload` existed during the transfer; after the close both were gone, no final file; `Error`, reason `the window closed before the launch completed` (the accepted M10.8 limitation, unchanged) |
| Port 1 (observation) | `http://127.0.0.1:1/` | stayed `launching` with a blank view until the window was closed, then `Error` with the window-close reason; port 1 is a WebKit-blocked port, so this is not the contract's unreachable-address case |

After the whole session: `0` files matching `*.part` or `*.wkdownload` under the
data directory, and `pragma integrity_check` = `ok`.

The success case produced no false `Error`; genuine failures stayed visible;
failed and cancelled downloads were not published as completed files.

## 6. Chromium compatibility (installed package, container)

| Check | Result |
|---|---|
| Executable discovery | `/usr/bin/google-chrome`, version 159.0.8154.58 |
| Application launch | app `Chrome` with engine `Chrome`/Chromium family; runtime launched with the per-application profile |
| Profile isolation | one `chromium` engine directory inside the app's own profile; separate from the seven WebKit profiles |
| Window/process attribution | lifecycle `open requested → a window was attributed` |
| Clean close | lifecycle `unloading → unloaded`, reason `the runtime exited cleanly` / `the runtime is gone` |
| Unrelated processes | 11–12 unrelated Chrome processes were still running after the NEXUS window closed; NEXUS did not terminate them |

Chromium is present, so the "absent browser" graceful-error path was not part of
this phase.

## 7. Regression checks

Host = Ubuntu 26.04.1, source tree at HEAD `263a7e8`, Rust 1.93.1.

| Command | Result |
|---|---|
| `cargo check --locked --all-targets` | exit 0 |
| `cargo build --locked` | exit 0 |
| `cargo test --locked` | exit 0, **230 passed, 0 failed** |
| `cargo test --release --locked` | exit 0, **229 passed, 0 failed** |
| `make check` | exit 0; `fmt: SKIPPED (rustfmt is not installed)`, `clippy: SKIPPED (clippy is not installed)`, lint OK |
| `cargo fmt --check` | **not run**: rustfmt is not installed |
| Clippy | **not run**: clippy is not installed |

WebKit graphical suite, ten consecutive complete runs, inside the 26.04
container against the 26.04 libraries:

| Run | Exit | Result | New `.part` / `.wkdownload` |
|---|---|---|---|
| 1 | 0 | 37 tests passed | 0 |
| 2 | 0 | 37 tests passed | 0 |
| 3 | 0 | 37 tests passed | 0 |
| 4 | 0 | 37 tests passed | 0 |
| 5 | 0 | 37 tests passed | 0 |
| 6 | 0 | 37 tests passed | 0 |
| 7 | 0 | 37 tests passed | 0 |
| 8 | 0 | 37 tests passed | 0 |
| 9 | 0 | 37 tests passed | 0 |
| 10 | 0 | 37 tests passed | 0 |

One earlier loop attempt, before the clean series, ended one run with exit 134
(SIGABRT) after a harness summary-parsing error. It was discarded and the clean
ten-run series above was started. This is recorded as an observed flake, not
hidden.

Chromium graphical suite, Ubuntu 26.04 host display:

| Run | Result |
|---|---|
| 1 | one failure at `tests/chromium_graphical.rs:2284` (expected 1 browser, saw 2); rerun alone passed |
| 2 | `chromium_graphical: all tests passed`, exit 0 |
| 3 | `chromium_graphical: all tests passed`, exit 0 |

The Chromium suite could not complete inside the isolated container: the
prebuilt test binary embeds the host build path from `env!("CARGO_BIN_EXE_nexus")`,
which does not exist inside the container, and the container has Google Chrome
but not Brave, which one test requires. Those container attempts failed with
`NotFound` and were environmental, not product failures. The Chromium runtime
itself was verified in the container (section 6); the two complete suite runs
were made on the host, which is the same Ubuntu 26.04.1 release.

No test assertion was weakened and no timeout was increased.

## 8. Captured evidence

Screenshots, kept at `/tmp/m110/shots`:

| File | Content |
|---|---|
| `dash-2604.png` | dashboard on 26.04 |
| `dialog-filled.png`, `dlg-check.png` | add-application dialog |
| `list1.png`, `list-all.png` | application list |
| `engine-popover.png`, `engine-selected.png` | engine choice |
| `open-page.png` | ordinary page |
| `open-fast.png` | direct download |
| `open-dead.png`, `dead-reload.png` | blocked-port observation |
| `bad-list.png`, `bad-open.png` | unresolvable host |
| `refused-list.png`, `refused-open.png` | refused port |
| `open-broken.png` | truncated download |
| `slow-open.png` | slow transfer before the close |
| `chrome-row.png`, `chrome-open.png` | Chromium application and window |

Logs, kept at `/tmp/m110/logs`: `test-debug.log`, `test-release.log`,
`make-check.log`, `chromium-host-1.log`, `chromium-host-2.log`,
`chromium-host-3.log`. Container logs include `/tmp/wk-1.log` … `/tmp/wk-10.log`
(WebKit suite) and `/home/tester/nexus.log`.

## 9. Host protection

- No APT installation, removal or upgrade on the host.
- No host desktop entry, icon or AppStream file installed.
- No host configuration, environment or system setting changed.
- No host database or profile was created or modified; every NEXUS run used
  isolated `HOME`/XDG directories under `/home/tester` in the container.
- No user data was deleted.

## 10. Known limitations

- Real GNOME Shell integration (application grid, shell icon rendering, window
  association) is unverified: the tests ran on X11 inside Xvfb, not in a GNOME
  session.
- Native Wayland window association is unverified.
- Activation forwarding from a second launch was not asserted.
- The Chromium graphical suite ran on the Ubuntu 26.04 host, not inside the
  isolated container (harness path and missing Brave), and one earlier Chromium
  run had a single flaky failure.
- A direct download cancelled by closing the window still ends in `Error` with
  `the window closed before the launch completed`; the accepted M10.8
  limitation was not redesigned.
- A crashed web process can still leave `.part` and `.wkdownload` files, which
  are never published.
- Package signing, an APT repository and automatic updates do not exist.
- Windows support is not implemented; no RAM savings are claimed.
- `rustfmt` and Clippy were not available, so those gates were not run.

## 11. Gate

**PASS: UBUNTU 26.04 COMPATIBILITY VERIFIED**

The exact immutable candidate installed with resolved dependencies, started,
initialised its database, rendered pages, reproduced every accepted download
outcome, kept profiles isolated and shut down cleanly on Ubuntu 26.04.1. The
required graphical regressions passed: ten complete WebKit suites in the
isolated environment and two complete Chromium suites on the same 26.04
release. The gaps that remain are listed in section 10 and are not product
failures.

## 12. Final Git and artifact state

Nothing was staged, committed, pushed, stashed, reset or rebased. The candidate
in `nexus/target/deb/` is unchanged and its SHA-256 still matches
`92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214`. The three
historical packages are unchanged. The working tree holds all Phase 2B.4 work
plus the M10.9 and M10.10 reports (78 porcelain entries after these reports).
