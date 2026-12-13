# NEXUS M10.4 — Final Ubuntu Release Audit

Date: 2026-12-12
Phase: 2B.4 / M10.4
Kind: **read-only audit**. No source, packaging, package or system change.
Gate verdict: **CONDITIONAL** (section 1 and 17).

## 1. Executive verdict

The existing `nexus-desktop_0.1.0-1_amd64.deb` is technically sound. It installs,
starts, migrates its database, keeps user data and has valid desktop resources.
Neither the package nor the code introduced a safety defect in this audit.

It is **not yet ready for an initial controlled distribution** in its current
built form, for three bounded and fixable reasons:

1. **The authorized maintainer identity and homepage are not in the package.**
   `Maintainer:` is still `NEXUS contributors <nexus@invalid>` and there is no
   `Homepage:` field. The owner has now authorized `Kader Raji`,
   `kaderraji9@gmail.com` and `https://github.com/Kaderraji/NEXUS`.
2. **The package's `md5sums` manifest is malformed.** It lists `DEBIAN/control`
   and `DEBIAN/md5sums`, so a direct checksum verification of the installed
   files reports two missing files. All six real files verify correctly.
3. **The built artifact is older than the current source.** It predates the
   uncommitted M10.4 WebKit response-policy change, so the package and the
   worktree no longer describe the same behaviour.

One evidence gap is disclosed, not a defect: no real Ubuntu 24.04 GNOME Shell
session was available, so grid, icon, launcher and window association are
unverified.

After the small packaging-only correction, a rebuild and a checksum update, the
package is suitable for a first controlled distribution. It is **not** ready for
public distribution: the package is unsigned, there is no APT repository, and
the GNOME Shell behaviour is still unverified.

## 2. Audit scope and read-only guarantee

- Inspected: the artifact, its contents, its control metadata, its binary, the
  repository files it is built from, the packaging script, and the M10.1–M10.3
  evidence.
- Not done: no source edit, no packaging edit, no rebuild, no install on the
  host, no QEMU or virtual machine, no system package, no database change, no
  runtime change, no Git operation.
- Writes were limited to `/tmp/m104/` (artifact extraction and one launch with
  redirected `XDG_*`/`HOME`) and to the two reports named in section 18.
- `audit/` was neither opened, hashed for content, nor touched. Its aggregate
  `sha256sum audit/* | sha256sum` is `1f1dd66e…6bf19`, identical to the value
  recorded in M10.2 and M10.3.

Naming note: `M10_4_EXECUTION_REPORT.md` already exists in the worktree. It
records the earlier, now-uncommitted WebKit response-policy change. It is a
different document from this audit and from the checklist. The two names
collide in phase numbering only; nothing was renamed.

## 3. Initial Git state

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (as reported: yes) |
| Staged files | 0 |
| Unstaged modified files | 25 |
| `git status --porcelain` entries | 64 |
| Untracked paths (recursive) | 804, almost all under `target/test-tmp/` |
| `audit/` | 20 files, aggregate hash unchanged |

The 25 modified files are the pre-existing M0–M10.1 work plus the uncommitted
M10.4 change in `nexus/src/webkit.rs`, `nexus/tests/webkit_graphical.rs` and
`docs/STATUS.md`. Nothing was staged, committed, stashed or reset at any point.

## 4. Package identity

Verified with `dpkg-deb --info` on the artifact, not from a report:

| Field | Actual value |
|---|---|
| Package | `nexus-desktop` |
| Version | `0.1.0-1` |
| Architecture | `amd64` |
| Section / Priority | `web` / `optional` |
| Installed-Size | 2748 KiB |
| Maintainer | `NEXUS contributors <nexus@invalid>` |
| Homepage | **absent** |
| Depends | 8 packages, section 8 |
| Recommends | `x11-utils` |
| Description | present, accurate to current behaviour |
| Maintainer scripts | none (`preinst`/`postinst`/`prerm`/`postrm` absent) |
| `conffiles` | absent |

## 5. Package checksum

| Item | Value |
|---|---|
| Path | `nexus/target/deb/nexus-desktop_0.1.0-1_amd64.deb` |
| Size | 977,346 bytes |
| SHA-256 | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` |
| Matches M10.2 record | **yes** |
| Payload binary SHA-256 | `112fa1806bb55fae208c8dc1b8e3c9460bd458e2b6c5e4d7b504b9c47e1cb9da` (matches the M10.2 Noble build) |

The file was not rebuilt or modified. Its modification time is 11:49; the
current `src/webkit.rs` was last written at 16:10.

## 6. Maintainer and homepage verification

| Authorized value | In the package | Result |
|---|---|---|
| Maintainer `Kader Raji` | `NEXUS contributors` | **absent** |
| Email `kaderraji9@gmail.com` | `nexus@invalid` | **absent** |
| Homepage `https://github.com/Kaderraji/NEXUS` | no `Homepage:` field | **absent** |

The same placeholder appears a second time in the changelog trailer
(`changelog.Debian.gz`) and a third time in `build-deb.sh`, which hard-codes the
maintainer in two control heredocs and the changelog heredoc. The AppStream
metadata has no `<url type="homepage">`, which is the single AppStream warning.

Smallest subsequent packaging-only correction, not applied here:

1. In `nexus/packaging/build-deb.sh`, replace the maintainer line in the
   temporary `$WORK/debian/control` and in `$STAGE/DEBIAN/control` with
   `Maintainer: Kader Raji <kaderraji9@gmail.com>`, add
   `Homepage: https://github.com/Kaderraji/NEXUS` to both control files, and use
   the same name and email in the generated changelog trailer.
2. In `nexus/data/desktop/io.github.kaderraji.Nexus.metainfo.xml`, add
   `<url type="homepage">https://github.com/Kaderraji/NEXUS</url>`. This also
   clears the `url-homepage-missing` warning.
3. Rebuild, install back into a clean Noble container, and publish the new
   checksum.

About the copyright holder: `nexus/LICENSE` and the installed `copyright` say
`Copyright (c) 2026 NEXUS contributors`. Changing it is the owner's decision and
is not required by this audit.

## 7. Package content inspection

`dpkg-deb --contents` and a full extraction show six files and no others:

| Path | Mode | Owner |
|---|---|---|
| `/usr/bin/nexus` | 0755 | root:root |
| `/usr/share/applications/io.github.kaderraji.Nexus.desktop` | 0644 | root:root |
| `/usr/share/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg` | 0644 | root:root |
| `/usr/share/metainfo/io.github.kaderraji.Nexus.metainfo.xml` | 0644 | root:root |
| `/usr/share/doc/nexus-desktop/copyright` | 0644 | root:root |
| `/usr/share/doc/nexus-desktop/changelog.Debian.gz` | 0644 | root:root |

Absent, as required: development files, `debian/` sources, `target/`, test
fixtures, reports, databases, profiles, downloads, temporary files, browser
profiles, credentials, `.env` files and anything under `$HOME`.

The four resource files are **byte-identical** to the repository files that
`build-deb.sh` installs (matching SHA-256 for the desktop entry, the icon, the
metainfo and the licence).

**Defect found — malformed `md5sums`.** The manifest has 8 lines. Two of them
name control files that are not in the data archive:

```text
e89316c224a543de402f4b6058aebbdb  DEBIAN/control
14d947e0ab1dc2bb2cd7fffdaf5f4df4  DEBIAN/md5sums
```

`build-deb.sh` writes `md5sums` with a redirect into the staging tree, so
`find . -type f` sees the half-written `DEBIAN/md5sums` and hashes it. Effect:
`md5sum -c` on the manifest fails for those two lines and tools such as
`debsums` would report two missing files. The six real entries verify.

`dpkg --verify` after installation was reported clean in M10.2 and remains
unaffected, because `dpkg` checks only paths in the package file list. The defect
is packaging hygiene, not a data-integrity or security problem, and a rebuild
after the correction clears it. The fix is one line: generate the manifest into a
temporary file outside `$STAGE`, or exclude `./DEBIAN` from the `find`.

## 8. Dependency and ABI compatibility

Direct `DT_NEEDED` of the packaged binary: `libwebkitgtk-6.0.so.4`,
`libgtk-4.so.1`, `libsoup-3.0.so.0`, `libgio-2.0.so.0`, `libgobject-2.0.so.0`,
`libglib-2.0.so.0`, `libsqlite3.so.0`, `libadwaita-1.so.0`, `libgcc_s.so.1`,
`libc.so.6`, `ld-linux-x86-64.so.2`.

| Item | Value |
|---|---|
| ELF | stripped ELF 64-bit PIE, x86-64, interpreter `/lib64/ld-linux-x86-64.so.2` |
| Highest `GLIBC_` symbol | **2.39** |
| Bundled libraries | none — all system libraries are linked, not shipped |
| `Depends` source | generated by `dpkg-shlibdeps` inside Noble, not hand-written |
| Declared floors | `libadwaita-1-0 (>= 1.5~beta)`, `libc6 (>= 2.39)`, `libgcc-s1 (>= 4.2)`, `libglib2.0-0t64 (>= 2.54.0)`, `libgtk-4-1 (>= 4.0.0)`, `libsoup-3.0-0 (>= 3.0.3)`, `libsqlite3-0 (>= 3.44.0)`, `libwebkitgtk-6.0-4 (>= 2.41.4)` |
| `ldd` on the development host | 0 "not found" |

The strongest ABI evidence is the build itself: the binary was linked on Ubuntu
24.04 against Noble's GTK 4.14.5, libadwaita 1.5.0, WebKitGTK 2.52.6 and glibc
2.39. Every symbol resolved there, so the symbol floors cannot exceed Noble.
M10.1 added a per-symbol introduction-version analysis that found zero missing
symbols; that analysis was not repeated here because the artifact is the Noble
build and `/tmp/m10` no longer exists.

## 9. Ubuntu 24.04 evidence

| Claim | Basis | Status |
|---|---|---|
| Source builds on Noble with real dev packages | M10.1/M10.2: `cargo build --release --locked` in `ubuntu:24.04`, GTK 4.14.5, libadwaita 1.5.0, WebKitGTK 2.52.6, rustc 1.93.1 | **verified in Noble** |
| Package builds on Noble | M10.2: `build-deb.sh` in the same container | **verified in Noble** |
| Clean install resolves dependencies | M10.2: `apt-get install ./…deb`, 73.1 MB, exit 0 | **verified in Noble** |
| Binary starts after install | M10.2: window `NEXUS`, WebKit runtime, schema 3 | **verified in Noble** |
| User data untouched by install | M10.2: nothing written outside `$HOME` except dpkg trigger caches | **verified in Noble** |
| Symbol availability | build-time linking on Noble + M10.1 analysis | **verified by construction** |
| GNOME Shell behaviour | no session available | **not verified** |

## 10. Ubuntu 26.04 evidence

| Claim | Basis | Status |
|---|---|---|
| Noble package installs on 26.04 | M10.2 container `ubuntu:26.04`: exit 0, all dependencies resolved | **verified** |
| Launch, WebKit runtime, migration, single instance | M10.2 container | **verified** |
| The packaged binary starts today, from an extracted copy | this audit: redirected `HOME`/`XDG_*`, empty working directory, `DISPLAY=:0`; log shows lock acquired, migrations 1–3 applied, `database ready schema_version=3`; files only under the XDG roots; working directory empty; exit 124 is the expected timeout kill | **verified on the host** |
| 26.04-native package build | never done | **not done** |
| GNOME Shell behaviour on 26.04 | no session tested | **not verified** |

No full 26.04 release certification is claimed. 24.04 remains the minimum.

## 11. Installation and user-data preservation evidence

From M10.2, in disposable Noble containers, not on the host:

| Operation | Result |
|---|---|
| Fresh install | `ii nexus-desktop 0.1.0-1 amd64`, `dpkg -L` shows exactly six files, `dpkg --verify` clean |
| Launch from the desktop entry | `gio launch` starts `/usr/bin/nexus` from outside the repository |
| Second instance | exits 0, forwards activation, one window stays |
| WebKit application | renders, 3 `WebKitWebProcess` + 1 `WebKitNetworkProcess`, isolated 0700 profile |
| Download | attachment response saved under `downloads/<app-id>/` |
| Chromium present | browser launch, attributed window |
| Chromium absent | clear, actionable error, WebKit still works |
| Upgrade `0.1.0-1` → `0.1.0-2` | **39 user files identical by SHA-256**; `user_version` 3; five applications intact |
| Remove | package files gone, **all 39 user files still present** |
| Reinstall | existing database and profiles reused, schema 3 |
| Purge | every package file gone, **all 39 user files remain** |

Maintainer scripts: none. Every operation above is plain `dpkg` file management.
The package owns no path under `$HOME`, so removal and purge cannot reach the
database, profiles or downloads. Profiles remain isolated per application
(`profiles/<profile-uuid>/`, `0700`, `owner.json` `0600`, engine subdirectory).

The four hashes that changed between two snapshots (`nexus.db`, `nexus.db-shm`,
`nexus.db-wal`, `logs/nexus.log`) were rewritten by NEXUS itself when it ran
between the snapshots, not by `dpkg`.

No install, upgrade, remove or purge was repeated in this audit, and no user
data was opened.

## 12. Desktop integration findings

Verified without a GNOME session:

| Check | Result |
|---|---|
| `desktop-file-validate` on the installed entry | exit 0, no output |
| Application ID in file name, icon name, `<id>` and `<launchable>` | identical: `io.github.kaderraji.Nexus` |
| `Exec=nexus` → `/usr/bin/nexus` | present in the package |
| `Terminal=false` | present |
| `Categories=Utility;` | one main category |
| Exactly one desktop file in the package | yes |
| Icon installed under `hicolor/scalable/apps` with a matching basename | yes |
| Icon SVG | well-formed XML; rendered at 16–256 px in M10.3 |
| AppStream | `appstreamcli validate --no-net`: one warning, `url-homepage-missing`; no errors |
| Metainfo XML | well-formed, `<id>`, `<launchable>`, `<provides>`, developer block, contacts absent |
| `StartupWMClass` | **absent** from the entry |

Note on a report error: M10.2 §6 states that the desktop entry keeps
`StartupWMClass=nexus`. It does not. M10.3 §7 correctly records its absence.
This is a documentation inconsistency in M10.2, not a package defect.

Explicitly **unverified**, and not substituted by container, Xvfb or `gio`
evidence:

- application-grid visibility and the rendered display name;
- icon presentation in the grid, dock and window switcher;
- launch from the shell, including launch feedback;
- window-to-launcher association;
- native Wayland application identity in a real 24.04 GNOME session.

These are evidence gaps. No GNOME session was available, and no virtualisation
or system package was authorized or used.

## 13. Runtime limitations

The documentation does not claim RAM savings, browser memory optimisation,
automatic browser termination, full native Wayland attribution, universal browser
availability, automatic updates or Windows support. The metainfo description,
the package description and `packaging/README.md` were checked against the
source and match it.

Current, disclosed behaviour of a top-level response:

| Response | Behaviour |
|---|---|
| `text/html` | loads |
| `text/plain` | loads inline |
| any type with `Content-Disposition: attachment` | downloads into `downloads/<app-id>/` |
| binary type **without** a disposition | **cancelled** (`Frame load interrupted`), no file |

The last row is the M10.3 finding. The packaged artifact still behaves this way:
the string `response downloaded` is absent from its binary, and the source change
that adds it is uncommitted and newer than the artifact. This audit does not
authorize any download-policy change, and none was made. The behaviour is a
usability limitation with no security impact: nothing is written outside the
application's download directory.

Other limits carried from M9/M10 and still true: per-application isolation for
WebKit, external Chromium windows attributed only on X11/XWayland, `x11-utils`
recommended for that attribution, popups/uploads/permissions refused, no
automatic unloading or scheduler, no profile deletion, a database newer than the
build refused at startup (present in the packaged binary's strings).

## 14. Release risk classification

Two audiences are separated. "Controlled" means a small group of testers who get
the `.deb` and its checksum directly.

| Item | Controlled | Public | Class |
|---|---|---|---|
| Maintainer is a placeholder (`nexus@invalid`) | must fix | must fix | **A** for public; **B** for controlled |
| No `Homepage`; AppStream warning | should fix | must fix | **B** |
| `md5sums` lists two control files | should fix in the same rebuild | must fix | **C** |
| Artifact predates the current source | disclose | rebuild | **B** |
| GNOME Shell behaviour unverified | disclose | disclose | **B** |
| Ubuntu 24.04 compatibility | acceptable | acceptable | **B** (qualified: containers only) |
| Ubuntu 26.04 compatibility | acceptable | acceptable | **B** (install + launch only) |
| Unsupported-MIME navigation cancelled | disclose | disclose | **B** |
| Package not signed | disclose; publish the SHA-256 | signing expected | **B** controlled / **A** public |
| No APT repository | not required | expected for updates | **B** controlled / **A** public |
| No automatic update mechanism | disclose | disclose | **C** |
| Windows support | out of scope | out of scope | **D** |
| Browser/runtime limits (Chromium X11, no browser required, no Wayland attribution) | disclose | disclose | **B** |
| AppStream screenshots, symbolic icon | optional | optional | **C** |
| Release notes, version bump discipline, reproducible build | optional | should have | **C** |

Nothing in the table is class **A** for a controlled distribution. Three items
are class **A** for a public release: the placeholder maintainer contact, the
absence of signing and the absence of a repository.

No critical defect was found: no crash in a supported flow, no data-loss path, no
privilege or filesystem escape, no bundled library, no script, no secret.

## 15. Remaining blockers

Before a **controlled** distribution:

1. Apply the authorized maintainer name, email and homepage.
2. Fix the `md5sums` manifest while rebuilding.
3. Rebuild on Noble, reinstall in a clean container, and publish the new SHA-256
   and the disclosed limitations.
4. Keep the duplicate-path and GNOME evidence gaps in the release notes.

Before a **public** distribution, in addition:

5. A real Ubuntu 24.04 GNOME Shell verification (grid, icon, launcher,
   association, Wayland identity).
6. Package signing and an APT repository, or an explicitly documented
   manual-install policy.
7. A decision on the download-policy change and the resulting rebuild.
8. AppStream screenshots and a release-notes policy.

## 16. Final Git state

| Item | Value |
|---|---|
| Branch / HEAD | `feat/phase-1-foundation` / `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (unchanged) |
| Staged files | 0 |
| Working-tree entries | 64 before, 66 after (the two new reports) |
| Modified files | same 25, no content change from this audit |
| `audit/` | untouched, 20 files, aggregate hash unchanged |
| Artifact | unchanged, SHA-256 `e29d5d25…f1a28a` |

Nothing was staged, committed, pushed, stashed, reset or rebased. No system
package, database or runtime was changed. The extraction and the launch
environment under `/tmp/m104/` were removed after the evidence was collected.

## 17. Final recommendation

**Gate: CONDITIONAL.**

Answer to the owner's question: the existing package can be handed to an initial
group of users **after** the small packaging-only metadata correction and a
rebuild. As it stands, it works, it is safe, and it preserves user data, but it
carries an invalid maintainer address, a malformed checksum manifest and an
unverified desktop-integration layer.

It is **not** ready for public distribution.

Order of work:

1. Metadata and `md5sums` fix in `build-deb.sh` and the metainfo, then rebuild
   (packaging only; no application code change is needed).
2. Reinstall and re-test the new package in a clean Noble container.
3. Publish the artifact with its checksum and the limitation list from the
   checklist.
4. Plan the GNOME verification and the signing/repository decision before any
   wider release.

## 18. Files produced

- `nexus/research/phase-2b.4/M10_4_FINAL_RELEASE_AUDIT.md` (this document)
- `nexus/research/phase-2b.4/M10_4_RELEASE_CHECKLIST.md`

No earlier file was modified.
