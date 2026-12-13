# NEXUS M10 — Execution Report

Date: 2026-12-12
Phase: read-only packaging feasibility and release-readiness audit.
Authorization: investigation and documentation only. No package, source, test,
dependency or system change.

## 1. Initial state

Recorded before any investigation:

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| `git status --porcelain` entries | 46 |
| Staged files (`git diff --cached`) | 0 |
| Host | Ubuntu 26.04.1 LTS (`resolute`), x86_64 |
| Rust | rustc 1.93.1, cargo 1.93.1 |

The historical reference values in the task (HEAD `263a7e8`, 46 entries,
nothing staged) matched exactly.

## 2. Commands executed

All commands were read-only with respect to the project and the system. Writes
went only to `/tmp/m10/`.

```text
git rev-parse --abbrev-ref HEAD; git rev-parse HEAD
git status --porcelain | wc -l; git diff --cached --stat | wc -l
cat /etc/os-release; uname -m; rustc --version; cargo --version
sed -n '1,80p' nexus/Cargo.toml
file nexus/target/release/nexus; wc -c nexus/target/release/nexus
readelf -d nexus/target/release/nexus | grep NEEDED
ldd nexus/target/release/nexus
objdump -T nexus/target/release/nexus | awk '$3=="*UND*"{print $NF}'
objdump -T nexus/target/release/nexus | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail
pkg-config --modversion gtk4 libadwaita-1 webkitgtk-6.0 javascriptcoregtk-6.0 \
    sqlite3 glib-2.0 gio-2.0 libsoup-3.0
dpkg -l | grep -E "libgtk-4-1|libadwaita-1-0|libwebkitgtk-6|libsqlite3-0|libglib2.0-0"
python3 (symbol introduction-version check against /var/lib/dpkg/info/*.symbols)
python3 (same check against noble libadwaita 1.5.0 / libgtk 4.14.2 symbols)
curl (noble .deb files to /tmp/m10 — downloaded, not installed)
dpkg-deb -e (extract control metadata only, to /tmp/m10/symbols)
timeout 8 env HOME=/tmp/m10/run/home XDG_DATA_HOME=... XDG_CONFIG_HOME=... \
    XDG_CACHE_HOME=... DISPLAY=:0 nexus/target/release/nexus
read_url (packages.ubuntu.com, ubuntu.com/security notices)
```

## 3. Evidence collected

### 3.1 Binary

- `target/release/nexus`, 2,757,696 bytes, stripped ELF 64-bit PIE, x86-64.
- Dynamically linked; interpreter `/lib64/ld-linux-x86-64.so.2`.
- Direct `DT_NEEDED`: WebKitGTK 6, GTK 4, Pango, GDK Pixbuf, Cairo, libsoup 3,
  GIO, GObject, GLib, SQLite, libadwaita, libgcc_s, libc.
- Highest `GLIBC_` symbol version: **2.39**.
- No `build.rs`, no bundled resources, no `current_dir()`/`current_exe()` use.

### 3.2 Symbol floors (used symbols only)

| Library | Used symbols | Missing in noble | Highest introduction version |
|---|---|---|---|
| libadwaita | 51 | 0 | 1.5 |
| GTK 4 | 55 | 0 | 4.0.0 |
| GLib/GIO/GObject | 51 | 0 | 2.54 |
| libsoup 3 | 3 | 0 | 3.0.3 |
| WebKitGTK 6 | 33 | 0 | 2.41.4 |

Noble provides libadwaita 1.5.0, GTK 4.14.2, GLib 2.80.0, libsoup 3.4.4,
WebKitGTK 6.0 2.52.6 and glibc 2.39. Every used symbol is available.

Host build versions (for contrast): GTK 4.22.4, libadwaita 1.9.1,
WebKitGTK 2.52.6, GLib 2.88.0, libsoup 3.6.6, SQLite 3.46.1.

### 3.3 Startup outside the development environment

Command: the release binary, run from an empty working directory, with `HOME`
and all `XDG_*` directories redirected to `/tmp/m10/run`.

Observed in `stderr`:

```text
database ownership acquired lock=/tmp/m10/run/home/.local/share/nexus/nexus.owner.lock
applied migration version=1
applied migration version=2
applied migration version=3
database ready schema_version=3
```

Files created: `nexus.db`, `nexus.db-wal`, `nexus.db-shm`, `nexus.owner.lock`,
`profiles/`, `downloads/`, `icons/`, `logs/nexus.log`, plus the configuration
and cache roots. The working directory stayed empty. No file appeared beside
the executable. Exit status 124 is the expected `timeout` kill after 8 s.

This is a real launch of the shipped binary, not a mock, but it is **not** an
installed-package test.

### 3.4 Ubuntu archive evidence

- `packages.ubuntu.com` noble: `libadwaita-1-0` 1.5.0, `libgtk-4-1` 4.14.2,
  `libsoup-3.0-0` 3.4.4, `libc6` 2.39.
- `libwebkitgtk-6.0-4`: noble base 2.44.0, security update 2.52.6
  (USN-8703-1, USN-8237-1).
- Source package `nexus` is the NeXus scientific data format (binary packages
  `libnexus1`, `libnexus-dev`, `nexus-tools`). `nexus-tools` installs
  `nxbrowse`, `nxconvert`, `nxdir`, `nxsummary`, `nxtranslate`, `nxtraverse`;
  it does not install `/usr/bin/nexus`.

## 4. Files inspected

Project:

- `nexus/Cargo.toml`, `nexus/Cargo.lock`
- `nexus/src/application.rs`
- `nexus/src/config/settings.rs`
- `nexus/src/core/instance_lock.rs`
- `nexus/src/database/migrations.rs`, `nexus/src/database/mod.rs`
- `nexus/src/chromium/discovery.rs`, `exec.rs`, `x11.rs`, `mod.rs`
- `nexus/src/webkit.rs`
- `nexus/src/logging/mod.rs`
- `nexus/Makefile`
- `nexus/docs/ARCHITECTURE.md`, `nexus/docs/LIFECYCLE.md`
- `nexus/research/phase-2b.4/M8_3_FINAL_AUDIT.md`, `M9_EXECUTION_REPORT.md`
- Filesystem scan for `.desktop`, icons, metainfo, XML and resources (none)

Dependency manifests read from the Cargo registry:

- `webkit6-0.6.1/Cargo.toml` (GTK dependency and feature levels)
- `libadwaita-0.9.2/Cargo.toml` (feature levels)

## 5. Tests run or intentionally not run

Run: none of the M9 test suites were re-run. M10 changes no code, so a test run
would not add evidence; the existing release binary was used as built.

Intentionally not run:

- No `cargo build` or `cargo test` (no source change; not needed for the audit).
- No `.deb` build (`dpkg-deb --build`).
- No package install, upgrade, removal or purge.
- No clean VM or second Ubuntu release test.
- No browser installation or removal.
- No database migration change or downgrade experiment on real data.

These omissions are stated as evidence gaps in the audit, not as passes.

## 6. Environment limitations

- The host is Ubuntu 26.04.1. No 24.04 machine or VM was available, so the
  section 11 install plan could not run.
- The project's tests and the release binary need the desktop session; the
  binary was launched with `DISPLAY=:0` only for the startup check.
- Network access was used for `packages.ubuntu.com`, Ubuntu security notices
  and two noble `.deb` downloads. The `.deb` files were unpacked in `/tmp/m10`
  for control metadata only; nothing was installed.
- The startup check created a temporary database under `/tmp/m10`. The user's
  real NEXUS data (`~/.local/share/nexus`) was not read or written.
- No system package, tool or configuration was installed or changed.

## 7. Initial and final Git state

| Item | Initial | Final |
|---|---|---|
| Branch | `feat/phase-1-foundation` | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` | same |
| Staged files | 0 | 0 |
| `git status --porcelain` entries | 46 | 48 |
| Worktree changes | pre-existing M0–M9 work | unchanged, plus the two M10 reports |

The two new entries are untracked documentation:

- `nexus/research/phase-2b.4/M10_PACKAGING_AUDIT.md`
- `nexus/research/phase-2b.4/M10_EXECUTION_REPORT.md`

Nothing was staged, committed, pushed, stashed, reset, rebased or rewritten.

## 8. Confirmation

- No source file was modified.
- No test file was modified.
- No package was created or installed.
- No system package or tool was installed.
- No system configuration was changed.
- No browser was installed or removed.
- No database schema or migration was changed.
- The user's application data and database were not opened.
- All existing modified and untracked files were preserved.

## 9. Result

The audit is in `M10_PACKAGING_AUDIT.md`. Gate verdict: **CONDITIONAL**.

The dependency, filesystem and desktop-integration evidence is complete enough
to start a bounded packaging implementation. It is not enough to call a `.deb`
installable: no package was built, and no clean-environment install was run.
