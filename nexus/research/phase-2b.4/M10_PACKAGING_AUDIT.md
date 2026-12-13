# NEXUS M10 — Ubuntu Debian Packaging Feasibility and Release-Readiness Audit

Date: 2026-12-12
Scope: read-only audit. No package, source, test, dependency or system change.
Method: build metadata, linker data, actual runtime symbols, live startup test
with redirected XDG directories, and Ubuntu archive evidence.

## 1. Executive verdict

**CONDITIONAL — a credible Ubuntu `.deb` path exists, with bounded decisions
still open.**

Facts established:

- NEXUS builds a 2.76 MB stripped, dynamically linked `amd64` ELF.
- It links only system libraries. Nothing is bundled and nothing needs bundling.
- Its actual symbol use fits Ubuntu 24.04 LTS: `libadwaita` symbols need at most
  1.5, GTK symbols at most 4.0, GLib 2.54, libsoup 3.0.3, WebKitGTK 2.41.4.
  Noble ships 1.5.0, 4.14.2, 2.80.0, 3.4.4 and WebKitGTK 6.0 2.52.6.
- The binary needs `GLIBC_2.39`. Noble ships glibc 2.39.
- It starts from any working directory, writes only under the user's XDG
  directories, and creates no file beside the executable (verified).
- The project has **no** `.desktop` file, icon, AppStream metainfo, package
  metadata or changelog.
- The source package name `nexus` is already used in Ubuntu (NeXus scientific
  data format). NEXUS needs another package name, for example `nexus-desktop`.
- The build manifest requires GTK 4.18 and libadwaita 1.9 features, which cannot
  be built against Ubuntu 24.04's GTK 4.14/libadwaita 1.5. The binary does not
  use any API newer than those releases, so the floors can probably be lowered,
  but that is a source change and needs review.
- A database newer than the compiled migration set is accepted without a check
  (M8.3-L5). A package downgrade could therefore open a newer schema with older
  code and write to it.

The gate is CONDITIONAL, not BLOCKED: none of these is an architectural dead end.
The packaging phase must decide the version floor, add desktop assets and the
downgrade guard, build the package, and prove installability on a clean VM.

Do not describe the package as installable before that test.

## 2. Current project and build architecture

| Item | Value | Evidence |
|---|---|---|
| Repository | `/home/derka/Documents/Proj/light`, branch `feat/phase-1-foundation` | `git rev-parse` |
| Crate | `nexus` 0.1.0, edition 2021, `rust-version = "1.92"` | `nexus/Cargo.toml` |
| Binary target | `nexus` → `target/release/nexus` | `Cargo.toml`, `cargo build --release` |
| Release profile | `debug = false`, `strip = true` | `Cargo.toml` (end) |
| Binary size / kind | 2,757,696 bytes; ELF 64-bit PIE, x86-64, dynamically linked, stripped | `file`, `wc -c` |
| Build scripts | none (`build.rs` absent) | file scan |
| Native build inputs | GTK 4, libadwaita, WebKitGTK 6, SQLite, GLib/GIO, pkg-config | `Cargo.toml`, `pkg-config` |
| Runtime resource files | none (no `.gresource`, no data path in the binary) | file scan |
| Tests | 220 headless, 25 WebKit graphical, 27 Chromium graphical (M9) | M9 report |

The application resolves every path at runtime through `directories::ProjectDirs`
and never uses `current_dir()` or `current_exe()` (`src/config/settings.rs:24-35`,
`src/application.rs`). It therefore does not assume the repository layout.

Cargo features that set the native library floor:

- `gtk = { package = "gtk4", features = ["v4_18"] }`
- `adw = { package = "libadwaita", features = ["v1_9"] }`
- `webkit6 = { features = ["v2_42"] }`

`webkit6` itself does not enable the GTK 4.18 feature; the application manifest
does. The symbol evidence in section 3 shows the code uses no GTK API newer than
4.0 and no libadwaita API newer than 1.5.

## 3. Native dependency inventory

Direct `DT_NEEDED` entries (`readelf -d`):

| SONAME | Ubuntu package (noble) | Used symbol floor | Notes |
|---|---|---|---|
| `libwebkitgtk-6.0.so.4` | `libwebkitgtk-6.0-4` | 2.41.4 | hard runtime dependency |
| `libjavascriptcoregtk-6.0.so.1` | `libjavascriptcoregtk-6.0-1` | (indirect) | pulled by WebKitGTK |
| `libgtk-4.so.1` | `libgtk-4-1` | 4.0.0 | all used symbols exist in 4.14.2 |
| `libadwaita-1.so.0` | `libadwaita-1-0` | 1.5 | noble has 1.5.0 |
| `libsoup-3.0.so.0` | `libsoup-3.0-0` | 3.0.3 | noble has 3.4.4 |
| `libsqlite3.so.0` | `libsqlite3-0` | system 3.x | `rusqlite` uses the system library, not the bundle |
| `libgio-2.0.so.0`, `libgobject-2.0.so.0`, `libglib-2.0.so.0` | `libglib2.0-0t64` | 2.54 | noble has 2.80.0 |
| `libpango-1.0.so.0`, `libgdk_pixbuf-2.0.so.0`, `libcairo.so.2` | `libpango-1.0-0`, `libgdk-pixbuf-2.0-0`, `libcairo2` | old | pulled through GTK bindings |
| `libgcc_s.so.1` | `libgcc-s1` | – | toolchain runtime |
| `libc.so.6`, `ld-linux-x86-64.so.2` | `libc6` | 2.39 | binary uses `GLIBC_2.39` |

Measurement method: `objdump -T` for undefined symbols, then the host's
`/var/lib/dpkg/info/*.symbols` files for the introduction version of each used
symbol. A second check against the noble `libadwaita 1.5.0` and `libgtk 4.14.2`
symbols files showed **0 missing symbols**.

Policy:

- **Declare**: all of the above through `${shlibs:Depends}`. WebKitGTK must be a
  hard dependency; the binary links it directly and cannot start without it.
- **Bundle**: nothing. GTK/WebKit have no legal or technical reason to bundle,
  and bundling them would add tens of megabytes and fight the distro.
- **Discover at runtime**: Chrome/Brave only. They are not linked and remain
  optional (`src/chromium/discovery.rs`).
- **Optional external tool**: `x11-utils` (`xwininfo`, `xprop`) for Chromium
  window attribution (`src/chromium/x11.rs:108,115`). Recommend it; do not
  depend on it.

The binary is not static. Rust crates are statically linked into the executable;
system GUI libraries are dynamic. This is the normal and preferred shape for a
Debian package.

## 4. Recommended Ubuntu minimum version

**Recommendation: Ubuntu 24.04 LTS (noble) as the minimum supported release.**

Evidence:

| Component | Binary needs | Noble 24.04 | Satisfied |
|---|---|---|---|
| glibc | 2.39 | 2.39 | yes, no headroom |
| libadwaita | 1.5 | 1.5.0 | yes |
| GTK 4 | 4.0 used | 4.14.2 | yes |
| GLib/GIO | 2.54 | 2.80.0 | yes |
| libsoup 3 | 3.0.3 | 3.4.4 | yes |
| WebKitGTK 6.0 | 2.41.4 used | 2.52.6 (security update; base 2.44.0) | yes |
| SQLite | system 3.x | 3.45 | yes |

Ubuntu 22.04 is **not** viable: it ships libadwaita 1.1.7, below the 1.5 API
this binary uses. A 22.04 build would need code changes to avoid
`adw::AlertDialog`/`adw::PreferencesDialog` and is out of scope.

Two build-environment facts temper the claim:

1. Ubuntu 24.04 ships rustc 1.75; NEXUS declares `rust-version = "1.92"`. A
   current Rust toolchain (for example a pinned rustup toolchain) is needed in
   the build environment.
2. The manifest's `gtk/v4_18` and `adw/v1_9` features cannot be compiled
   against noble's 4.14/1.5 development packages. The code does not use newer
   APIs (symbol evidence above), so the packaging phase should lower the two
   feature floors to `v4_14`/`v1_5` and prove the build. This is a small,
   reviewable source change, not a redesign.

If that change is not authorized, the honest minimum becomes **Ubuntu 26.04
LTS**, the build host. Do not claim 24.04 support from a 26.04 build until a
clean 24.04 VM has installed and run it.

Architecture: start with `amd64`. WebKitGTK 6.0 exists for arm64 on noble, but
no arm64 build or test exists; do not claim it.

## 5. Desktop integration readiness

| Requirement | Current state | Needed for a `.deb` |
|---|---|---|
| `GApplication` id | `io.github.kaderraji.Nexus` (`src/application.rs:21`) | keep; must match the `.desktop` basename |
| `.desktop` launcher | **absent** | yes: `/usr/share/applications/io.github.kaderraji.Nexus.desktop` |
| Icon | **absent** (only themed symbolic icons used in UI) | yes: hicolor scalable icon with the application id name |
| AppStream metainfo | **absent** | yes for GNOME Software/Discover; not required to launch |
| Display name | `NEXUS` in UI, package description only in `Cargo.toml` | one name across `.desktop`, metainfo and About |
| Working-directory independence | yes, verified by running from an empty directory | none |
| Single instance | yes: D-Bus `GApplication` plus `nexus.owner.lock` | none |
| D-Bus activation from launcher | possible only with a `.desktop` file; direct launch works today | `.desktop` with the same id |
| First-run setup | none; the dashboard opens empty | none |
| Startup from GNOME menu | impossible without a `.desktop` file | add one |

The application id is already reverse-DNS and suitable. `io.github.kaderraji.Nexus`
is a valid desktop file name and icon name. There is no `StartupWMClass` need:
the window title and app id are set by GTK.

No `.desktop`, icon or metainfo may be invented in this phase.

## 6. Filesystem and user-data audit

All paths come from `directories::ProjectDirs::from("", "", "nexus")`
(`src/config/settings.rs:24-35`):

| Purpose | Path | Created | Notes |
|---|---|---|---|
| Data root | `$XDG_DATA_HOME/nexus` (`~/.local/share/nexus`) | `Paths::ensure` | |
| Database | `<data>/nexus.db` (+ `-wal`, `-shm`) | database open | SQLite WAL |
| Profiles | `<data>/profiles/<profile-uuid>/webkit/{data,cache,cookies.sqlite}` | on first launch of an app | mode 0700 |
| Downloads | `<data>/downloads/<app-uuid>/` | on first download | mode 0700 |
| Icons (app icons) | `<data>/icons` | `Paths::ensure` | currently unused by the UI? |
| Logs | `<data>/logs/nexus.log` | logging init | appended; no rotation |
| Instance lock | `<data>/nexus.owner.lock` | startup | held for process lifetime |
| Settings | `$XDG_CONFIG_HOME/nexus/settings.toml` | on first save | defaults used when absent |
| Cache | `$XDG_CACHE_HOME/nexus` | `Paths::ensure` | created but not used by NEXUS code |

Policy check:

- User data stays under the user's home. Nothing is written to `/usr`, `/etc`,
  `/var` or beside the executable.
- Upgrade preserves data: the database path is fixed and migrations run in
  place.
- Removal: the `.deb` owns only `/usr/...` files; removing it leaves the home
  data untouched. Purge has nothing extra to remove unless a maintainer script
  is added (do not add one).
- Reinstall reuses the same data.
- No root-owned files, no setuid, no system-wide configuration.
- The runtime test with redirected `XDG_*` created exactly the paths above,
  plus Mesa's shader cache under `$XDG_CACHE_HOME`, and left the working
  directory empty.

Deviations worth fixing later, not blockers:

- Logs live in the data directory instead of `$XDG_STATE_HOME` (Low).
- The cache directory is created but unused (Low).
- No log rotation; the file grows with use (Low).

## 7. Browser runtime dependency policy

### WebKitGTK

- Hard dependency. The linker requires `libwebkitgtk-6.0.so.4`; without it the
  loader fails before `main`, so there is no clean NEXUS error to show.
- Declare `libwebkitgtk-6.0-4` through `${shlibs:Depends}`.
- Runtime library discovery is the dynamic loader's job; NEXUS does not
  `dlopen`, so no extra configuration path is needed.
- Errors after startup (web-process crash, load failure) are already surfaced
  in the window (`WebEvent::ProcessTerminated`, `LoadFailed`).

### Chromium / Brave

- Optional. Discovered at launch from `PATH`, `/usr/bin`, `/usr/local/bin`,
  `/snap/bin`, then exact paths `/opt/google/chrome/google-chrome`,
  `/opt/brave.com/brave/brave`, `/snap/bin/brave`
  (`src/chromium/discovery.rs:69-87,136-147`).
- No browser installed: the add/open flow reports a discovery error; NEXUS
  itself still runs.
- Window attribution needs `xwininfo` and `xprop` from `x11-utils`. Without
  them, Chromium tracking degrades to uncertain evidence rather than killing
  NEXUS. Declare `Recommends: x11-utils`, not `Depends`.
- Packaging does not change profile isolation: Chrome launches with its own
  profile directory under the NEXUS data directory, and process attribution
  uses `/proc` plus X11.

Do not name Chrome or Brave in `Depends`: neither exists in the Ubuntu archive,
and their vendor package names differ.

## 8. Package lifecycle and database migration assessment

Current migration design: ordered SQL files, `PRAGMA user_version`, each
migration in a transaction, foreign-key check before commit
(`src/database/migrations.rs:33-91`). Three migrations exist.

`run()` reads `user_version`, applies any migration above it, and returns the
version. It does **not** reject a version above the newest known migration.

| Scenario | Current behavior | Required package behavior |
|---|---|---|
| Fresh install | creates DB, migrates 1→3 | same |
| First launch | empty dashboard, XDG dirs created | same |
| Upgrade | existing DB migrates forward | same; back up? not required by policy |
| Downgrade | older binary opens newer schema silently | **must refuse with a clear message** |
| Remove | home data untouched | same |
| Purge | home data untouched | acceptable; document it |
| Reinstall | data reused | same |
| Interrupted upgrade | SQL transaction rolls back | same |
| Shutdown during upgrade | not applicable: migrations run before the UI | same |

Assessment of M8.3-L5: a downgrade is possible with `apt install pkg=old`, and
it would let 0.1.0 read and write a schema it does not understand. M8.3 rated
it Low because downgrades are explicit. For a distributed package it becomes a
**Medium** release risk, not a Critical one. Recommended fix before the first
public release: after reading `user_version`, if it is greater than the newest
known migration, return a configuration/data error that names both versions and
tells the user to upgrade NEXUS. That is a small, testable change for the
packaging phase; it is not made in M10.

No schema change is needed for packaging.

## 9. Security and supply-chain assessment

- Package files: root-owned, `0755` binary, `0644` desktop/icon/metainfo/docs.
- No maintainer scripts are needed: no service, no user creation, no cache
  update, no alternatives, no setuid. The package installs files and stops.
- No privileged runtime action: NEXUS runs as the user and writes only to the
  user's XDG directories.
- Dependencies come from the Ubuntu archive through `${shlibs:Depends}`; no
  private library copies.
- Reproducibility: `Cargo.lock` is present, but a Debian build needs vendored
  crates or network access. For a reproducible first release, vendor the
  crates, pin the Rust toolchain, set `SOURCE_DATE_EPOCH`, and add
  `--remap-path-prefix` for the workspace path. Not all of this is required for
  a first `.deb`, but the build inputs must be recorded.
- Version identity: `0.1.0`; a Debian revision `-1`; a `changelog.Debian.gz`
  should exist. The About/dashboard can show `CARGO_PKG_VERSION`.
- Signing: sign the `.deb` with the release key and publish a signed
  `SHA256SUMS`. Debian tooling does not verify `.deb` signatures by default, so
  the checksum is the effective check.
- Repository: the simplest credible first release is a GitHub Releases page with
  the `.deb`, checksums and a signature. A PPA or Launchpad recipe is the next
  step; it provides archive signing and builds from source. Do not build a
  custom APT repository for the first release.
- Update mechanism: rely on APT. No self-updater, no embedded downloader.

## 10. Proposed package structure

Names:

- Source package and binary package: **`nexus-desktop`**. The name `nexus` is
  already the Ubuntu source package for the NeXus scientific data format
  (`libnexus1`, `libnexus-dev`, `nexus-tools`). Do not collide with it.
- Installed executable: `/usr/bin/nexus` (currently free; `nexus-tools`
  installs `nxbrowse`, `nxconvert`, `nxdir`, `nxsummary`, `nxtranslate`,
  `nxtraverse`). If a collision appears later, rename the executable and update
  the desktop file.
- Desktop file: `io.github.kaderraji.Nexus.desktop`; icon and metainfo use the
  same id.

Proposed file list:

```text
/usr/bin/nexus
/usr/share/applications/io.github.kaderraji.Nexus.desktop
/usr/share/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg
/usr/share/metainfo/io.github.kaderraji.Nexus.metainfo.xml
/usr/share/doc/nexus-desktop/copyright
/usr/share/doc/nexus-desktop/changelog.Debian.gz
/usr/share/doc/nexus-desktop/README.md
```

Control fields (shape, not final text):

```text
Package: nexus-desktop
Version: 0.1.0-1
Architecture: amd64
Depends: ${shlibs:Depends}, ${misc:Depends}
Recommends: x11-utils
Section: web
Priority: optional
Maintainer: <name and address>
Homepage: <project page>
Description: Native application manager for independent web applications
 NEXUS keeps each web application in its own WebKitGTK or external Chromium
 profile and manages its lifecycle.
```

No `conffiles`, no `preinst`/`postinst`/`prerm`/`postrm`.

Two build routes:

1. **First release (simple, credible):** build `nexus` with Cargo, stage the
   tree, add the four integration files, `dpkg-deb --build`, test, sign, upload.
   Low tooling risk; dependency fields can still be generated with
   `dpkg-shlibdeps`.
2. **Repeatable Debian packaging:** `debian/` with `control`, `rules`,
   `install`, `changelog`, `copyright`, `source/format`, vendored crates, build
   with `dpkg-buildpackage -b` in a noble container. More work, but it is the
   shape a PPA or future archive upload needs.

The audit recommends route 1 for the first tested package, then route 2 once
the version floor is settled.

## 11. Clean-environment test plan

Never run the install/remove steps on the primary development machine.

| Step | Check | Environment |
|---|---|---|
| 1 | `cargo build --release --locked` produces the binary | build container/VM |
| 2 | `dpkg-deb --build` creates `nexus-desktop_0.1.0-1_amd64.deb` | build container/VM |
| 3 | `dpkg-deb -I` shows the expected `Depends`, `Recommends`, size | any host |
| 4 | `dpkg-deb -c` shows exactly the proposed file list, no build paths | any host |
| 5 | `apt install ./nexus-desktop_...deb` on a clean system, no unmet deps | clean noble VM |
| 6 | Launch from the GNOME application grid; icon and name appear | clean noble VM |
| 7 | First launch creates `~/.local/share/nexus` and `~/.config/nexus`; no root-owned files | clean noble VM |
| 8 | Add a WebKit application, load a page, close and reopen it | clean noble VM |
| 9 | Chromium discovery: Chrome/Brave listed and attributed | VM with Chrome or Brave |
| 10 | Chromium absent: clear message, WebKit still works | clean noble VM |
| 11 | Upgrade to `0.1.1-1`: database, profiles, settings and downloads survive | clean noble VM |
| 12 | `apt remove`: binary and desktop entry gone, home data intact | clean noble VM |
| 13 | Reinstall: existing applications and settings reappear | same VM |
| 14 | `apt purge`: no extra files removed by a script; home data still intact | same VM |
| 15 | Downgrade test with the guard in place: refused with a clear message | clean noble VM |
| 16 | `lintian` clean apart from documented, intentional warnings | build container |

Also required: a second Ubuntu release test (26.04) after 24.04 passes, and a
machine without Chromium. `x11-utils` present and absent should both be tried
for step 9/10.

No step can be claimed in M10; none was run.

## 12. Windows compatibility observations

Windows is out of scope. Only architecture observations:

- Paths are already platform-neutral (`directories`), and the download code
  keeps platform-specific permissions behind `#[cfg(unix)]`. Good.
- Chromium support is Unix-specific by design: `/opt`, `/snap`, `/proc` and
  X11 live in `src/chromium/` and do not reach the coordinator. A Windows
  engine adapter would replace that module, not the lifecycle core.
- `GTK`/`WebKit` types stay inside `src/ui/` and `src/webkit.rs`; the
  coordinator, registry and database are engine-independent.
- The instance lock and the profile verification use Unix file semantics in
  places (`std::os::unix` in tests, symlink handling, `flock`-style locking).
  These are contained, but they are real porting tasks for a Windows build.
- No dependency was added for Windows. None should be.

No change is recommended now. The Ubuntu `.deb` remains the only goal.

## 13. Findings

| ID | Severity | Finding | Action |
|---|---|---|---|
| P1 | **High** | No `.desktop`, icon or AppStream metainfo exists. A `.deb` without them installs a binary with no launcher entry. | Create all three in the packaging phase |
| P2 | **High** | The minimum release and the build floor are not aligned: 24.04 satisfies every used symbol, but the manifest needs GTK 4.18/libadwaita 1.9 and rustc 1.92, so it cannot be built there as-is. | Decide: lower features to `v4_14`/`v1_5` and build on noble, or declare 26.04 |
| P3 | **Medium** | Ubuntu already has a source package named `nexus` (NeXus). | Use `nexus-desktop` |
| P4 | **Medium** | A newer database schema is accepted silently (M8.3-L5); a downgrade can write to an unknown schema. | Add a version guard before the first public release |
| P5 | **Medium** | No packaging scaffold, no vendored crates, no changelog/copyright for Debian. | Create in the packaging phase |
| P6 | **Medium** | Installability is unproven: no clean-VM install, no dependency resolution test, no launcher test. | Run the section 11 plan |
| P7 | **Low** | Logs are in the data directory, not `$XDG_STATE_HOME`; no rotation. | Consider later |
| P8 | **Low** | The cache directory is created but unused. | Either use it or stop creating it later |
| P9 | **Low** | `x11-utils` is not declared; Chromium attribution degrades without it. | `Recommends: x11-utils` |
| P10 | **Low** | No release changelog or version display in the UI beyond the package version. | Add changelog and About/version |
| P11 | **Low** | No application icon asset exists, so its licence cannot be reviewed. | Create one under the project licence |
| P12 | **Informational** | glibc floor 2.39 equals noble exactly; older releases are excluded by libadwaita anyway. | None |
| P13 | **Informational** | Binary is `amd64` only; arm64 WebKitGTK exists but is untested. | Do not claim arm64 |
| P14 | **Informational** | No installer scripts are needed; removal leaves user data by design. | Document "purge does not delete user data" |

No Critical finding. None of the findings requires a redesign.

## 14. Exact evidence and source locations

Commands executed (details in `M10_EXECUTION_REPORT.md`):

```text
git rev-parse --abbrev-ref HEAD; git rev-parse HEAD; git status --porcelain | wc -l
cat /etc/os-release; uname -m; rustc --version
file nexus/target/release/nexus; readelf -d ...; ldd ...
objdump -T nexus/target/release/nexus | awk '$3=="*UND*"{print $NF}'
objdump -T ... | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail
pkg-config --modversion gtk4 libadwaita-1 webkitgtk-6.0 sqlite3 glib-2.0 libsoup-3.0
dpkg -l | grep -E "libgtk-4-1|libadwaita-1-0|libwebkitgtk-6|libsqlite3-0|libglib2.0-0"
python3 symbol-floor check against /var/lib/dpkg/info/*.symbols
python3 symbol check against noble libadwaita 1.5.0 / libgtk 4.14.2 symbols files
timeout 8 env HOME=/tmp/... XDG_DATA_HOME=/tmp/... DISPLAY=:0 target/release/nexus
```

Source evidence:

- `nexus/Cargo.toml` — rust-version, GTK/libadwaita/WebKit features, SQLite,
  release profile.
- `nexus/src/application.rs:21` — `APP_ID`.
- `nexus/src/application.rs:215-240` — GTK init, `GApplication` registration,
  remote-instance handling.
- `nexus/src/application.rs:198-260` — ownership, context, startup.
- `nexus/src/config/settings.rs:24-100` — XDG paths and every derived path.
- `nexus/src/core/instance_lock.rs:24` — `nexus.owner.lock`.
- `nexus/src/database/migrations.rs:33-91` — three migrations, transaction and
  foreign-key check, no newer-version refusal.
- `nexus/src/chromium/discovery.rs:69-87,136-147` — search paths and brands.
- `nexus/src/chromium/x11.rs:108,115` — `xwininfo`, `xprop`.
- `nexus/src/chromium/mod.rs:518` — browser spawn.
- `nexus/src/webkit.rs` — embedded runtime, profile storage, downloads.
- `nexus/src/logging/mod.rs:45-70` — log file and stderr layer.
- `nexus/Makefile` — `make check` gate.
- `nexus/research/phase-2b.4/M8_3_FINAL_AUDIT.md` — L5 entry.
- `nexus/docs/ARCHITECTURE.md`, `nexus/docs/LIFECYCLE.md` — current behavior.

Archive evidence:

- packages.ubuntu.com noble: libadwaita-1-0 1.5.0, libgtk-4-1 4.14.2,
  libsoup-3.0-0 3.4.4, libc6 2.39.
- Ubuntu security notices USN-8703-1 / USN-8237-1: `libwebkitgtk-6.0-4` 2.52.6
  on noble; noble base is 2.44.0.
- packages.ubuntu.com: source package `nexus` (NeXus), `nexus-tools` file list.
- Git branch/HEAD and 46 worktree entries, verified before and after.

## 15. Recommended implementation sequence

Bounded packaging phase, in order:

1. Decide the version floor (P2). Recommended: lower `gtk` to `v4_14` and `adw`
   to `v1_5`, compile, and run the full suite on the change. If not authorized,
   declare 26.04 and record the decision.
2. Add the newer-schema guard (P4) with tests before building a public package.
3. Create the desktop assets (P1, P11): `.desktop`, scalable icon, metainfo,
   with the application id as the common name.
4. Add `debian/` (P3, P5) using the name `nexus-desktop`, `${shlibs:Depends}`,
   `Recommends: x11-utils`, no maintainer scripts, `MIT` copyright.
5. Build the package in the decided environment, inspect with
   `dpkg-deb -I/-c` and `lintian`.
6. Run the section 11 plan on a clean noble VM (and 26.04), including removal,
   reinstall and downgrade.
7. Sign the `.deb`, publish `SHA256SUMS` and its signature, and write install
   notes that say where user data lives and that removal keeps it.
8. Only then report the package as installable.

## 16. Gate verdict

**CONDITIONAL.**

The dependency and filesystem architecture is sound, all used symbols fit
Ubuntu 24.04 LTS, and the application runs outside its build directory without
touching `/usr` or the working directory. The remaining work is bounded:
desktop assets, a package name, a version-floor decision, a downgrade guard,
and an actual clean-VM install test.

The gate becomes **READY FOR PACKAGING IMPLEMENTATION REVIEW** when:

- P1, P3, P5 are resolved by concrete assets and `debian/` files.
- P2 has an owner decision and a compile-tested feature floor.
- P4 is implemented with tests.
- P6 has a pass/fail record from a clean 24.04 VM.

It must not be described as READY on the strength of this audit alone.
