# NEXUS 0.1.0-4 — Ubuntu Compatibility Matrix

Date: 2026-12-13
Phase: 2B.4 / M10.10
Candidate: `nexus-desktop_0.1.0-4_amd64.deb`,
SHA-256 `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214`

Every 26.04 entry below is evidence from M10.10, not an inference from the
24.04 result. The 24.04 column cites M10.9.

| Component | Ubuntu 24.04 (M10.9) | Ubuntu 26.04 (M10.10) | Evidence |
|---|---|---|---|
| Package installation | Verified | **Verified** | `apt-get install` exit 0; `ii nexus-desktop 0.1.0-4`; `dpkg --verify` silent; six `md5sum` OK; no maintainer scripts |
| Dependency resolution | Verified | **Verified** | 26.04 archive: GTK 4.22.4, libadwaita 1.9.1, GLib 2.88.0, WebKitGTK 2.52.6, libsoup 3.6.6, SQLite 3.46.1, glibc 2.43; `apt-get check` 0; `dpkg -C` 0 |
| Dashboard startup | Verified | **Verified** | `NEXUS` window 960x640 under Xvfb `:99`; screenshot `dash-2604.png` |
| GTK / libadwaita | Verified | **Verified** | GTK 4.22.4 and libadwaita 1.9.1 render the dashboard, dialog and application windows |
| Database initialisation | Verified | **Verified** | migrations 1–3, `schema_version=3`, `pragma integrity_check` = `ok` |
| WebKit rendering | Verified | **Verified** | app window titled with the app name; ordinary page `active` / `the page finished loading` |
| Direct downloads | Verified | **Verified** | `fast.bin` 23 bytes, exact body, `active` / `the launch saved a download`, no `.part` |
| Download failure handling | Verified | **Verified** | truncated transfer → `Error` / `the launch download failed`, no file; genuine DNS/refused failure → `Error` / `the page failed to load`; window close during slow transfer → `Error` / `the window closed before the launch completed` and cleanup |
| Chromium runtime | Verified | **Verified (container)** | Chrome 159.0.8154.58 discovered; launch; window attributed; `unloaded` / `the runtime exited cleanly`; unrelated Chrome processes survive |
| Chromium graphical suite | Verified (host) | **Verified (host 26.04)** | 2 clean complete runs on 26.04 host, `all tests passed`; not runnable inside the container (host-path-bound test binary, no Brave) |
| Profile isolation | Verified | **Verified** | 8 applications → 8 profile directories, 7 `webkit` + 1 `chromium`, each with `owner.json` |
| Clean shutdown | Verified | **Verified** | `NEXUS shutting down`, `exit_code=ExitCode(0)`; cwd unchanged |
| WebKit graphical suite | 10 × 37/37 | **10 × 37 passed** | 10 consecutive complete runs in the 26.04 container, 0 stray `.part`/`.wkdownload` |
| Source-level checks | 230 debug / 229 release | **230 debug / 229 release** | on 26.04 host; `make check` exit 0; rustfmt/clippy not installed |
| GNOME Shell | Unverified | **Unverified** | Xvfb/X11 only; no GNOME Shell session was tested |
| Native Wayland | Unverified | **Unverified** | no Wayland compositor was tested |
| Ubuntu 26.04 native build | Not applicable | **Unverified** | the exact 0.1.0-4 candidate (built on 24.04) was tested; it was not rebuilt on 26.04 |

## Reading the matrix

- "Verified" means an observed result in this phase, named in the execution
  report, not a deduction.
- The Chromium runtime was verified with the installed package in the isolated
  container. The complete Chromium suite ran on the Ubuntu 26.04.1 host because
  the prebuilt suite binary embeds the host build path and the container has no
  Brave.
- The WebKit graphical suite is a source-level suite built from the same tree on
  26.04 and run in the container against the 26.04 libraries; it is not a test
  of the packaged binary. The packaged binary was tested through the GUI checks.
- GNOME Shell and native Wayland are outside what this container can test; they
  remain known limitations, not passes.
