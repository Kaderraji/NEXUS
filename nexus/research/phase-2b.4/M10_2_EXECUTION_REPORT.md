# NEXUS M10.2 — Debian Package Implementation and Clean-Environment Validation

Date: 2026-12-12
Phase: 2B.4 / M10.2
Verdict: **CONDITIONAL** (see section 20)

The package exists, installs in a clean Ubuntu 24.04 environment, starts from
its desktop entry, runs WebKit applications, saves a download, reports a missing
browser clearly, upgrades and reinstalls without touching user data. The gaps
are listed in section 18; the largest is that no real GNOME Shell session was
available, so the application grid, icon rendering and window-manager behaviour
were exercised only under a virtual X server.

## 1. Initial Git state

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged files | 0 |
| Working-tree entries | 59 before this phase |
| Unrelated untracked `audit/` | 20 files, aggregate `sha256sum audit/* \| sha256sum` = `1f1dd66e6c451aa9c1820b78655cfa4c27bfa1d4d343affd983b91092fe6bf19` |

The phase opened no file in `audit/`, and the aggregate hash is unchanged at the
end (section 19). All 59 pre-existing modifications and untracked files were
left as they were; nothing was staged, committed, stashed or reset.

## 2. Packaging approach and rationale

**Chosen:** a controlled staging tree plus `dpkg-deb --build`, driven by
`nexus/packaging/build-deb.sh`.

Why:

- The audit (`M10_PACKAGING_AUDIT.md` §10) recommends this route for the first
  tested package: it is small, readable and needs no `debian/rules`.
- One property matters more than convention here: the dependency list must come
  from the binary. The script runs `dpkg-shlibdeps` on the release executable
  inside the target release environment, so `Depends` is the real ELF
  requirement, not a hand-kept list.
- `debian/` with `dpkg-buildpackage` would add `debhelper`, `dh-cargo`, a
  vendored crate strategy and a second build system that builds the same binary
  again. Nothing in this phase needs that.
- No maintainer scripts are generated, so install, upgrade, remove and purge are
  pure `dpkg` file operations.

The script:

1. copies `usr/bin/nexus`, the desktop entry, the icon, the AppStream metadata,
   the licence and a generated `changelog.Debian.gz`;
2. writes `DEBIAN/control` with `Depends:` from `dpkg-shlibdeps -O` and
   `Installed-Size` from `du`;
3. writes `DEBIAN/md5sums`;
4. builds with `dpkg-deb --build --root-owner-group`, so every file is
   `root:root` without needing `fakeroot`.

Output directory: `nexus/target/deb/` by default (`--out DIR` to change it).
`nexus/target/` is in `.gitignore`.

## 3. Package metadata

```text
Package: nexus-desktop
Version: 0.1.0-1            (0.1.0-2 built for the upgrade test)
Architecture: amd64
Maintainer: NEXUS contributors <nexus@invalid>
Section: web
Priority: optional
Installed-Size: 2748        (KiB)
Recommends: x11-utils
```

- `Size` on disk: 977,346 bytes (0.1.0-1), 977,284 bytes (0.1.0-2).
- `Homepage` is omitted; no project site exists, so nothing was invented.
- The maintainer address is a placeholder (`.invalid` is reserved for this). A
  real address is required before publication.
- No `conffiles`. No `preinst`/`postinst`/`prerm`/`postrm`.

## 4. Runtime dependency derivation

`dpkg-shlibdeps` ran on the Noble-built executable and produced:

```text
libadwaita-1-0 (>= 1.5~beta), libc6 (>= 2.39), libgcc-s1 (>= 4.2),
libglib2.0-0t64 (>= 2.54.0), libgtk-4-1 (>= 4.0.0), libsoup-3.0-0 (>= 3.0.3),
libsqlite3-0 (>= 3.44.0), libwebkitgtk-6.0-4 (>= 2.41.4)
```

These are the ELF `DT_NEEDED` libraries of the binary. Transitive libraries
(libjavascriptcoregtk, libsecret, libgst*, libicu, and so on) are pulled in by
the packages above and are deliberately not listed.

| Kind | Packages | Note |
|---|---|---|
| Hard runtime | the eight above | the loader fails before `main` without them |
| Recommended | `x11-utils` | `xwininfo`/`xprop` for Chromium window attribution only |
| Optional external | Google Chrome, Brave | discovered at launch; never required |
| Build only | `libgtk-4-dev`, `libadwaita-1-dev`, `libwebkitgtk-6.0-dev`, `libsqlite3-dev`, `pkg-config`, `build-essential`, `dpkg-dev` | absent from `Depends` |

`libglib2.0-0t64` and `libc6 (>= 2.39)` are Noble names and versions; the package
is therefore marked for Noble and later (section 15).

## 5. Build environment and toolchain

Ubuntu 24.04 container (`ubuntu:24.04`), repository copied read-only, build tree
inside the container:

| Component | Version |
|---|---|
| rustc / cargo | 1.93.1 (01f6ddf75 2026-02-11) / 1.93.1 (083ac5135 2025-12-15) |
| libgtk-4-dev | 4.14.5+ds-0ubuntu0.10 |
| libadwaita-1-dev | 1.5.0-1ubuntu2 |
| libwebkitgtk-6.0-dev | 2.52.6-0ubuntu0.24.04.2 |
| libsqlite3-dev | 3.45.1-1ubuntu2.12 |
| dpkg-dev | Noble default |

Command:

```sh
cargo build --release --locked
packaging/build-deb.sh --binary target/release/nexus --version 0.1.0-1
```

Binary: 2,747,792 bytes, SHA-256
`112fa1806bb55fae208c8dc1b8e3c9460bd458e2b6c5e4d7b504b9c47e1cb9da`,
`ldd` reports 0 "not found" entries, highest symbol `GLIBC_2.39`.

No reproducible-build claim: the two package versions differ only in the
version string and changelog date, but no independent rebuild was compared.

## 6. Package contents and permissions

`dpkg-deb --contents`:

```text
-rwxr-xr-x root/root 2747792 ./usr/bin/nexus
-rw-r--r-- root/root     222 ./usr/share/applications/io.github.kaderraji.Nexus.desktop
-rw-r--r-- root/root     986 ./usr/share/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg
-rw-r--r-- root/root    1651 ./usr/share/metainfo/io.github.kaderraji.Nexus.metainfo.xml
-rw-r--r-- root/root    1075 ./usr/share/doc/nexus-desktop/copyright
-rw-r--r-- root/root     191 ./usr/share/doc/nexus-desktop/changelog.Debian.gz
```

Six files and the directories they need. No `.git`, no `target/`, no test
fixtures, no report, no database, no profile, no download, no temporary file, no
`audit/`. `dpkg --verify nexus-desktop` after installation printed nothing.

The desktop entry keeps the M10.1 identity: `Exec=nexus`,
`Icon=io.github.kaderraji.Nexus`, `Categories=Utility;`,
`StartupWMClass=nexus`.

## 7. Artifact

| Item | Value |
|---|---|
| Path | `nexus/target/deb/nexus-desktop_0.1.0-1_amd64.deb` |
| SHA-256 | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` |
| Size | 977,346 bytes |
| Installed size | 2,748 KiB |
| Upgrade test artifact | `nexus-desktop_0.1.0-2_amd64.deb`, 977,284 bytes, SHA-256 `84ae9aaa68de7b01b8bf0d54acca4e0ce104aec0e2f26221ef859ca82e794376` |

The checksum was re-read from the copied file in `nexus/target/deb/` after the
build, and it matches the checksum the build script printed.

## 8. Noble clean installation results

Container: `ubuntu:24.04`, no NEXUS package, no NEXUS database, no browser.

```sh
apt-get install -y /root/nexus-desktop_0.1.0-1_amd64.deb   # exit 0
```

- APT resolved and downloaded 73.1 MB of dependencies, 311 MB installed. No
  `--force-*` flag, no manual package.
- `dpkg -l` → `ii nexus-desktop 0.1.0-1 amd64`.
- `dpkg -L` lists exactly the six files above.
- Modes: `0755` binary, `0644` for every data file; owner `root:root`.
- `/var/lib/dpkg/info/nexus-desktop.*` contains no `postinst`, `preinst`,
  `prerm`, `postrm` or `conffiles`.
- `desktop-file-validate /usr/share/applications/io.github.kaderraji.Nexus.desktop`
  → exit 0, no output.
- GTK icon theme lookup (`Gtk.IconTheme.get_for_display`):
  `name: io.github.kaderraji.Nexus`, `file:
  /usr/share/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg`, not a
  fallback icon.
- First run wrote nothing outside the user's home. `find /usr -newer
  /var/lib/dpkg/info/nexus-desktop.list -type f` returned only `dpkg` trigger
  caches (`gschemas.compiled`, `icon-theme.cache`, `mimeinfo.cache`,
  `giomodule.cache`, `immodules.cache`), which every install of a GTK or icon
  package regenerates.

## 9. Desktop launcher results

No GNOME Shell session was available, so the launcher was driven through the
installed desktop entry with `gio launch` on a virtual X server (`Xvfb :99`) and
a private session bus, working directory `/tmp` (outside the repository), fresh
`HOME`. Development-only variables were not set.

- `gio launch /usr/share/applications/io.github.kaderraji.Nexus.desktop` starts
  the application; the window is `"NEXUS": ("nexus" "nexus") 960x640+0+0`.
- A second `/usr/bin/nexus` exits `0` within a second and logs
  `another NEXUS instance is primary; forwarding activation and exiting` and
  `activation presented the existing dashboard`; the window count stays 1. GApplication
  ownership and the single-instance lock both work outside the repository
  directory.
- The first window shows the empty state, the search field and the header
  buttons; the title is `NEXUS`.
- Screenshots were inspected: dashboard, add dialog, application list, WebKit
  window, Chromium error dialog.

Not verified: the GNOME application grid entry, the icon as rendered by the
shell, and window-manager decoration (`WM_CLASS` was correct, `StartupWMClass`
was not exercised because no shell or WM ran).

## 10. WebKit runtime results

Fresh install, no browser present, one application added through the UI
(`Example Site`, `https://example.com`), then `Open`.

- A new window `"Example Site": ("nexus" "nexus") 980x760+0+0` appears. The page
  renders; the header shows `WebKitGTK 2.52.6`.
- `pgrep -fc WebKitWebProcess` → 3, `WebKitNetworkProcess` → 1.
- Navigation: `https://example.com` loaded from the network; a second
  application opened a local page and its link was followed.
- Isolation: each application got its own profile directory
  `profiles/<profile-uuid>/` with `0700`, `owner.json` `0600` and a `webkit/`
  subdirectory of its own; the log line `webkit runtime started
  app=… profile=… engine_dir=…` names a distinct profile per application.
- Download: clicking a link whose response carries `Content-Disposition:
  attachment` saved
  `downloads/<app-id>/nexus-sample.bin` (1900 bytes, directory `0700`, file
  `0644`); the log shows `download destination chosen` and `download saved`.
- Failure handling: an application whose load fails ends in the `Error` state
  with a Retry action, and the state persists across a restart (observed on the
  tarball URL).
- Close and reopen: killing the process and starting again restores the list, the
  `Active` state and reuses the profile; a second WebKit load works.

Observed limit: a main-frame navigation to a file whose response has no
`Content-Disposition` ends with `WARN web load failed … Frame load interrupted`
and produces no file. The download capability only fires when WebKit decides to
download.

## 11. Chromium-present results

A browser cannot be installed here without authorization, so a second container
bind-mounted the host's existing Google Chrome read-only
(`/opt/google`, `/usr/bin/google-chrome`) and ran NEXUS as an ordinary
non-root user (`tester`). Nothing was installed from a browser package; the
system library packages Chrome links against were installed inside the
container.

- Chrome reported `Google Chrome 158.0.8127.107`.
- NEXUS discovered it and logged `chromium runtime launched brand="chrome"
  executable=/usr/bin/google-chrome version=158.0.8127.107 child=…`.
- The child command line was `--user-data-dir=<data>/profiles/<profile-uuid>/chromium
  --app=https://example.org/ --ozone-platform=x11 --no-first-run
  --no-default-browser-check`: an external window, its own profile, no shared
  data with WebKit applications.
- The window appeared as `"Example Domain": ("example.org" "Google-chrome")`,
  so X11 attribution found it; the profile directory is `0700` and contains the
  Chrome `SingletonLock`.
- Killing the browser was detected: `runtime released; its identity stays with
  the coordinator`, and the next `Open` launched Chrome again with the same
  profile.

Limits of this evidence: the close was a `SIGKILL` of the browser process, not a
window-manager close; without a WM the four helper processes of the killed
instance stayed alive while a new instance started. Focus and close actions do
not exist in the UI, so they were not tested.

## 12. Chromium-absent results

Clean Noble container, no Chrome, Chromium or Brave anywhere on `PATH` or in the
hard-coded search paths.

- NEXUS starts normally; the dashboard works.
- An application created with the `Chromium family` engine and then opened
  produces a dialog titled **Could not start the application** with the message:
  `No supported browser is installed. … NEXUS does not install browsers; install
  Google Chrome or Brave Browser, or add one to PATH (searched /usr/local/sbin,
  /usr/local/bin, /usr/sbin, /usr/bin, /sbin, /bin, /snap/bin,
  /opt/google/chrome/google-chrome, /opt/brave.com/brave/brave, /snap/bin/brave).`
- After closing the dialog NEXUS stays operational: an embedded WebKit
  application still opens (4 WebKit processes after the error), and the list
  keeps the failed application in the `Installed` state, ready to retry.

## 13. Upgrade and data-preservation results

Two controlled package builds of the same commit: `0.1.0-1` then `0.1.0-2`.

1. Installed `0.1.0-1`, created four applications, opened WebKit windows, saved a
   download.
2. Recorded 39 user files with `sha256sum` under `~/.local/share/nexus`.
3. `apt-get install ./nexus-desktop_0.1.0-2_amd64.deb` → `Unpacking … over
   (0.1.0-1)`, `Setting up nexus-desktop (0.1.0-2)`, exit 0.
4. Re-recorded the inventory: **identical** (39 files, same hashes).
5. `pragma user_version` = 3, five applications still present.
6. After the upgrade the application starts from the desktop entry and the list
   shows all five applications.

Comparing the inventory taken after the upgrade with one taken after the removal
step shows four changed hashes (`nexus.db`, `nexus.db-shm`, `nexus.db-wal`,
`logs/nexus.log`). Those files were rewritten by NEXUS itself when it started and
stopped between the two snapshots, not by `dpkg`; no hash changed during the
package operations themselves.

## 14. Removal and reinstallation results

```sh
apt-get remove -y nexus-desktop    # exit 0
apt-get install -y ./nexus-desktop_0.1.0-2_amd64.deb   # exit 0
apt-get purge -y nexus-desktop     # exit 0
```

- After `remove`: `/usr/bin/nexus` and the desktop entry are gone, `dpkg -l` no
  longer lists the package, and all 39 user files are still present.
- After reinstall: the application starts, the list shows the same five
  applications, and the existing database and profiles are reused (`schema 3`).
- After `purge`: every package file is gone (`/usr/bin/nexus`,
  `/usr/share/metainfo/io.github.kaderraji.Nexus.metainfo.xml`), `dpkg-query`
  reports no such package, and all 39 user files remain. Only `logs/nexus.log`
  differs, because NEXUS wrote to it between the two snapshots.
- Nothing in the package can delete `~/.local/share/nexus`: no maintainer script
  and no file under `$HOME`.

## 15. Ubuntu 26.04 compatibility

Container: `ubuntu:26.04` (`26.04.1 LTS (Resolute Raccoon)`), glibc 2.43, GTK
4.22.4, libadwaita 1.9.1, WebKitGTK 6.0 2.52.6.

- **Install of the Noble-built package:** `apt-get install ./nexus-desktop_0.1.0-2_amd64.deb`
  → exit 0, `ii nexus-desktop 0.1.0-2`. Every declared dependency resolved from
  the 26.04 archive; the `libglib2.0-0t64` and `libgtk-4-1` names still exist
  there, and the `>= 2.39` glibc floor is satisfied by 2.43.
- **Launch smoke test:** the window `"NEXUS": ("nexus" "nexus")` appears from the
  desktop entry, an application was added, opening it started a real WebKit
  runtime (3 `WebKitWebProcess` + 1 `WebKitNetworkProcess`), the database
  migrated to `user_version 3`, and a second instance forwarded activation and
  exited 0.
- **Not done on 26.04:** a package *build* on 26.04 (`dpkg-shlibdeps` there would
  raise the dependency floors to 26.04 versions), APT upgrade testing, and the
  Chromium paths.

The minimum supported version stays 24.04. 26.04 is an additional target.

## 16. Package security review

| Check | Result |
|---|---|
| `dpkg-deb --info` / `--field` / `--contents` | as in sections 3 and 6 |
| Package scripts | none |
| File ownership | `root:root` everywhere, `--root-owner-group` |
| Executable mode | `0755` on `/usr/bin/nexus` only |
| World-writable files | none |
| User data in the package | none |
| Bundled system libraries | none — the binary links the system GTK, libadwaita, WebKitGTK, libsoup and SQLite |
| Paths outside `/usr` | none |
| `dpkg --verify` after install | clean |
| Signature | **not signed**, no repository, no `Release` file |
| Maintainer identity | placeholder |

The package cannot write into `$HOME` or modify another package's files: it has
no scripts and owns six files. Any behaviour that touches user data is the
application's own, at runtime, under the user's account.

## 17. Exact commands and outcomes

```text
docker run -d --name m102-builder -v <repo>/nexus:/src:ro ubuntu:24.04 …
  apt-get install build-essential pkg-config ca-certificates curl dpkg-dev
      libgtk-4-dev libadwaita-1-dev libwebkitgtk-6.0-dev libsqlite3-dev
  rustup 1.93.1
  cargo build --release --locked                  → Finished in 2m 42s
  packaging/build-deb.sh --binary target/release/nexus --version 0.1.0-1
      → package + sha256 e29d5d25…, depends (8 packages)

docker run -d --name m102-test --privileged ubuntu:24.04 …
  apt-get install -y /root/nexus-desktop_0.1.0-1_amd64.deb   → exit 0
  desktop-file-validate …desktop                             → exit 0
  dpkg --verify nexus-desktop                                → clean
  Gtk.IconTheme lookup io.github.kaderraji.Nexus             → installed SVG
  gio launch …desktop                                        → window 960x640
  xdotool … /usr/bin/nexus (second instance)                 → exit 0, 1 window
  add app + Open                                             → WebKitGTK 2.52.6,
                                                               3 web processes
  click download link                                        → downloads/<id>/
                                                               nexus-sample.bin
  add app, engine "Chromium family", Open                    → error dialog,
                                                               app still usable
  apt-get install …0.1.0-2                                   → upgrade, data equal
  apt-get remove / install / purge                           → data preserved

docker run -d --name m102-chrome --privileged -v /opt/google:/opt/google:ro
      -v /usr/bin/google-chrome:/usr/bin/google-chrome:ro …
  su tester … add app, engine "Chromium family", Open
      → chrome --app=…, profile in profiles/<uuid>/chromium, window attributed
      → SIGKILL chrome → "runtime released"

docker run -d --name m102-test2604 --privileged ubuntu:26.04 …
  apt-get install -y /root/nexus-desktop_0.1.0-2_amd64.deb   → exit 0
  gio launch …desktop                                        → window, WebKit
                                                               runtime, schema 3
```

Method note: WebKitGTK's own sandbox needs unprivileged user namespaces, which
Docker's default profile blocks (`bwrap: Creating new namespace failed`). The
test containers ran with `--privileged`. This is a property of the container, not
of the package; the same binary runs its WebKit sandbox on the development host.

## 18. Known limitations

1. **No real desktop session.** GNOME Shell was not available: the launcher test
   used the installed desktop entry with `gio launch`, the icon test used the GTK
   icon theme, and no window manager ran. Application-grid entry, shell icon
   rendering and `StartupWMClass` grouping are unverified.
2. **Unsigned, unhosted.** No package signature, no APT repository, placeholder
   maintainer address, no `Homepage`, so AppStream keeps one
   `url-homepage-missing` warning.
3. **Chromium-present test used a mounted browser.** The host's Chrome was
   mounted read-only, not installed in the target environment; the close was a
   `SIGKILL`, and a killed Chrome leaves helper processes behind.
4. **No 26.04 package build.** The Noble-built package installs and runs on
   26.04, but nothing was built there.
5. **Download limitation.** A main-frame navigation to a file without a download
   disposition fails with `Frame load interrupted` and saves nothing.
6. **`Recommends` not tested as `--install-recommends`.** `x11-utils` was present
   because it was installed for the test harness, not because APT pulled it.
7. **Only amd64.** No arm64, no other architecture.

## 19. Final Git state

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (unchanged) |
| Staged files | 0 |
| Working-tree entries | 61 (59 before, plus `nexus/packaging/`, plus a pre-existing root `target/` that git now lists) |
| `audit/` | untouched, 20 files, aggregate hash unchanged |

New untracked paths created by this phase: `nexus/packaging/build-deb.sh`,
`nexus/packaging/README.md`, `nexus/research/phase-2b.4/M10_2_EXECUTION_REPORT.md`,
and the ignored build output `nexus/target/deb/`. Modified: `docs/STATUS.md`.
Updated: `nexus/research/phase-2b.4/M10_1_DISTRIBUTION_READINESS.md` (untracked
since M10.1). The appearance of a root-level `target/` entry in `git status` is
not from this phase: that directory dates from 07:20, before this work started,
and was not touched.

Nothing was staged, committed, pushed, stashed, reset or rebased, and no system
package was installed on the host.

## 20. Gate verdict

**CONDITIONAL.**

Met: a valid `nexus-desktop` `.deb` was built from the locked release build,
installed with APT in a clean Ubuntu 24.04 environment, started through its
installed desktop entry outside the repository, ran embedded WebKit applications,
saved a download to the per-application directory, produced a clear error when no
Chromium-family browser was present, ran an external Chrome with a dedicated
profile when one was present, upgraded with user data byte-identical, and
removed, reinstalled and purged without losing a single user file.

Not met for PASS: no GNOME Shell session, so the launcher and icon were verified
through the desktop entry and the GTK icon theme instead of the application grid;
the Chromium-present test used a mounted browser and a `SIGKILL`; the package is
unsigned with a placeholder maintainer; 26.04 has an install and launch test but
no build.
