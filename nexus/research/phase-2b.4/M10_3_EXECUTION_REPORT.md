# NEXUS M10.3 — GNOME Shell Integration and Ubuntu Release Readiness

Date: 2026-12-12
Phase: 2B.4 / M10.3
Verdict: **CONDITIONAL** (see section 16)

The package and its desktop resources are consistent and valid, the release
metadata review is complete, and the M10.2 navigation report is now explained by
a deterministic test. Real GNOME Shell behaviour — application grid, icon
rendering, launcher association, Wayland window identity — is **UNVERIFIED**
because no Ubuntu 24.04 GNOME session was available and the environment was
ordered to stay untouched.

No application source and no packaging file changed in this phase. The package
artifact is unchanged.

## 1. Initial Git state

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged files | 0 |
| Working-tree entries | 61 |
| `audit/` | 20 files, aggregate `sha256sum audit/* \| sha256sum` = `1f1dd66e6c451aa9c1820b78655cfa4c27bfa1d4d343affd983b91092fe6bf19` (unchanged all phase) |
| Baseline artifact | `nexus/target/deb/nexus-desktop_0.1.0-1_amd64.deb`, 977,346 bytes, SHA-256 `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` — matches the M10.2 record |

Files read before any change: `M10_2_EXECUTION_REPORT.md`,
`M10_1_DISTRIBUTION_READINESS.md`, `nexus/packaging/README.md`,
`nexus/packaging/build-deb.sh`, the three desktop resources, the WebKit
navigation and download code (`src/webkit.rs`), and the storage/schema used by the
download path.

## 2. GNOME environment and version

| Question | Answer |
|---|---|
| Real Ubuntu 24.04 GNOME desktop or VM available? | **No** |
| Host session | Ubuntu 26.04.1 LTS, GNOME Shell 50.1, Wayland (`XDG_SESSION_TYPE=wayland`), user's live desktop |
| Host used for this test? | **No** — installing on the primary system is forbidden |
| Virtual machine created? | **No** — cancelled by direction; nothing was installed |
| Host packages installed | **None** (verified: no QEMU package in `/var/lib/dpkg/info`, `/usr/bin/qemu-system-x86_64` absent) |
| Leftover VM or container | None — the test container was removed and `/mnt/data/nexus-m10-vm` deleted |

Consequence: every GNOME-dependent requirement in this phase is recorded as
UNVERIFIED. Container or virtual-X results are not used as substitutes in any
claim below.

## 3. Installation method and package identity

For the navigation investigation the unchanged M10.2 package was installed in a
disposable `ubuntu:24.04` container (removed afterwards), not on the host:

- `apt-get install -y /root/nexus-desktop_0.1.0-1_amd64.deb` → exit 0,
  `ii nexus-desktop 0.1.0-1`.
- Package identity unchanged: `nexus-desktop` `0.1.0-1` `amd64`, Same SHA-256 as
  M10.2.

## 4. Application-grid result

**UNVERIFIED.** No GNOME Shell ran, so NEXUS was never seen in the application
grid, and the display name as rendered by the shell was not observed. The
desktop entry that would supply it (`Name=NEXUS`) is valid (section 8).

## 5. Icon rendering result

Verified without a desktop session:

- The installed file is
  `/usr/share/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg`; the
  desktop entry's `Icon=io.github.kaderraji.Nexus` names the file's basename,
  the standard hicolor rule.
- `gtk4-update-icon-cache -f -t` on the staged install tree succeeds and builds
  a valid cache, so the directory is a well-formed icon theme.
- The SVG renders through the same loader GTK uses (GdkPixbuf/librsvg) at 16,
  24, 32, 48, 64, 128 and 256 px. Inspected at 128 px and 16 px: a browser window
  on a blue rounded square, still recognizable at 16 px.
- In M10.2 the GTK icon theme inside the installed container resolved the name to
  this exact installed SVG, with no fallback icon.

**UNVERIFIED:** how GNOME Shell draws the icon in the grid, dock and window
switcher, and whether the shell adds a shadow or mask as it does for other apps.

## 6. Launcher behaviour

Available evidence, from the installed container in M10.2 (not GNOME):

- `gio launch /usr/share/applications/io.github.kaderraji.Nexus.desktop` starts
  `/usr/bin/nexus` from a working directory outside the repository.
- A window titled `NEXUS` appears; `Terminal=false` in the entry and no terminal
  process was created.
- A second `/usr/bin/nexus` exits 0 and forwards activation to the running
  instance; the window count stays 1.

**UNVERIFIED:** launching from the grid, the shell's own launch feedback, and
whether the shell opens a terminal (it must not).

## 7. Window association and `StartupWMClass`

Facts:

1. The desktop entry has `StartupNotify=true` and **no** `StartupWMClass`.
2. Measured X11 window class (Xvfb containers, M10.2): `WM_CLASS` =
   `("nexus", "nexus")`, window name `NEXUS`.
3. The source sets the GApplication ID `io.github.kaderraji.Nexus`
   (`src/application.rs:225`) and never calls `g_set_prgname` or
   `gdk_set_program_class`, so the process name stays `nexus`.
4. GTK sets the Wayland `xdg_surface` app-id from the GApplication ID when one
   exists (GTK change 71256a0f, and the GNOME guidance that the app-id should
   equal the `.desktop` basename). On Wayland the id is therefore
   `io.github.kaderraji.Nexus`, which matches the desktop file id exactly.
5. GNOME Shell matches an X11 window by `WM_CLASS`/`StartupWMClass` against the
   desktop id (`src/shell-window-tracker.c`). `nexus` does not equal
   `io.github.kaderraji.Nexus`, so under an **X11 or XWayland** session the
   association could fail and produce a second, generic launcher entry.

Decision: **no `StartupWMClass` was added.** The value `nexus` is measured, not
guessed, but the phase rule is to add it only when observed GNOME behaviour
requires it, and no GNOME session was available. Adding it is unnecessary on
Wayland and useful only on X11.

The single experiment that settles it: on a real GNOME session, open the
application twice on Wayland (expect one entry, window attached) and once on an
X11 session (check whether the window is attached to the NEXUS entry). If the
X11 window is unattached, add `StartupWMClass=nexus`.

## 8. Desktop resource validation

| Check | Result |
|---|---|
| `desktop-file-validate io.github.kaderraji.Nexus.desktop` | exit 0, no output |
| `appstreamcli validate --no-net io.github.kaderraji.Nexus.metainfo.xml` | exit 3: `W: url-homepage-missing` only (warnings, no errors) |
| Application ID in desktop file name, icon file name, metainfo `<id>` and `<launchable>` | identical: `io.github.kaderraji.Nexus` |
| `Icon=` name vs installed icon basename | match |
| `Exec=nexus` vs installed binary | `/usr/bin/nexus`, in `PATH` |
| `Categories` | `Utility;` only — one main category |
| Desktop files installed | exactly one, so no duplicate launcher entry from the package |
| Other files named `*kaderraji*` on the installed system | exactly the three resources (applications, icons, metainfo) |
| Repository-relative paths in any resource | none |
| `Terminal` | `false` |
| `provides`/`launchable` in metainfo | `<binary>nexus</binary>`, `io.github.kaderraji.Nexus.desktop` |

The AppStream warning exists because the project has no declared homepage, not
because of a syntax problem.

## 9. Release metadata review

**Verified and safe to publish**

| Field | Value | Evidence |
|---|---|---|
| Package name | `nexus-desktop` | `nexus/packaging/build-deb.sh` |
| Version | `0.1.0-1` | build input, `deb` control |
| Architecture | `amd64` | build input |
| License | MIT | `nexus/LICENSE`, `license = "MIT"` in `nexus/Cargo.toml`, `project_license`/`metadata_license` in metainfo |
| Copyright holder | `NEXUS contributors` | `nexus/LICENSE` |
| Developer id | `io.github.kaderraji` | matches the git remote `https://github.com/Kaderraji/NEXUS` and the app ID |
| Description | accurate to current behaviour | compared with `src/` |
| Dependencies | generated by `dpkg-shlibdeps` | M10.2 section 4 |

**Missing but optional**

| Field | State |
|---|---|
| Homepage | Evidence exists — the git remote `https://github.com/Kaderraji/NEXUS` — but publishing it is the owner's decision, and a private or renamed repository would make it a dead link. Not added. |
| AppStream screenshots | None; would require a running desktop session. |
| Symbolic icon | None; the header bar uses the window title only. |

**Required before public distribution, not supplied by the repository**

| Field | Why it is missing |
|---|---|
| Maintainer name and email | Only a placeholder exists: `NEXUS contributors <nexus@invalid>`. The only commit author identity is a GitHub noreply address (`Derkafirst <126201599+Kaderraji@users.noreply.github.com>`), which is not a distribution contact and must not be presented as one. **The owner must supply the maintainer name and email.** |
| Homepage decision | As above: include or omit. |
| Signing key and repository | Out of scope for this phase. |

No placeholder is presented anywhere as a verified identity: the placeholder is
visibly unusable (`@invalid`), the developer block names the same id as the app
ID, and nothing claims an unpublished homepage.

## 10. Main-frame download/navigation investigation

Environment: disposable `ubuntu:24.04` container, the installed 0.1.0-1 package,
`Xvfb :99`, one local deterministic HTTP server (`python3`, port 8099), one
application per case, fresh data directory each time.

### HTTP responses and observed behaviour

| # | Route | Response | Seen in the server log | Result in NEXUS |
|---|---|---|---|---|
| 1 | `/` | `200 text/html` | `type=text/html disposition=None` | renders, runtime started, no error |
| 2 | link to `/attachment` | `200 application/octet-stream` + `Content-Disposition: attachment; filename=local-sample.bin` | `type=application/octet-stream disposition=attachment; filename=local-sample.bin` | downloaded to `downloads/<app-id>/local-sample.bin` (1300 bytes); a `WARN web load failed … Frame load interrupted` is also logged |
| 3 | link to `/bin` | `200 application/octet-stream`, no disposition | `type=application/octet-stream disposition=None` | `WARN web load failed … Frame load interrupted`; **no file** in `downloads/` |
| 4 | application URL = `/bin` (main frame) | same as 3 | same | same as 3 |
| 5 | `/plain` | `200 text/plain`, no disposition | `type=text/plain disposition=None` | renders inline, no failure |

Ordinary HTML navigation and inline text are unaffected. The failure is limited
to a top-level response with a MIME type the view cannot display and without a
download disposition.

### Why it happens (measured, not inferred)

A 20-line GTK4/WebKitGTK probe was compiled against the system WebKitGTK 2.52.6.
It connects `decide-policy`, prints the decision type, and returns `FALSE`
("not handled"), exactly like NEXUS, which handles only
`PolicyDecisionType::NavigationAction` (`src/webkit.rs:938`).

```text
### /            DECIDE navigation-action handled=0
                 DECIDE response uri=http://127.0.0.1:8099/ mime=text/html mime_supported=1 handled=0
### /bin         DECIDE navigation-action handled=0
                 DECIDE response uri=http://127.0.0.1:8099/bin mime=application/octet-stream mime_supported=0 handled=0
                 LOAD_FAILED uri=http://127.0.0.1:8099/bin error=Frame load interrupted
### /attachment   DECIDE navigation-action handled=0
                 DECIDE response uri=…/attachment mime=application/octet-stream mime_supported=0 handled=0
                 LOAD_FAILED … error=Frame load interrupted
                 DOWNLOAD_STARTED destination=(none yet)
### /plain        DECIDE navigation-action handled=0
                 DECIDE response uri=…/plain mime=text/plain mime_supported=1 handled=0
```

Interpretation:

- WebKit sends a `response` policy decision for every top-level response. NEXUS
  returns "not handled" for that type.
- For an unsupported MIME type the default action is to cancel the load, which
  is reported as `Frame load interrupted`. No download is created.
- When the response carries `Content-Disposition: attachment`, WebKit itself
  turns the navigation into a download, so the download capability runs.

This matches the documented WebKitGTK contract: for a `response` decision the
appropriate answers are `use()`, `ignore()` or `download()`
(`webkitgtk.org` `PolicyDecisionType`), and deciding whether to download a
resource is the stated common use of `WebKitResponsePolicyDecision`. The
behaviour is expected WebKit behaviour when the application ignores that
decision; it is not a WebKit defect and not a crash.

### Assessment

- Not a security problem: nothing is written outside the application's download
  directory; the existing download restrictions still apply.
- It is a usability gap against the M9 download capability: a plain link to a
  file that the server serves without a disposition shows an error state instead
  of saving the file. The application stays alive and the row shows `Error` with
  Retry.

### Smallest correction (proposed, not applied)

In the existing `decide_policy` closure, handle the `Response` type before the
`NavigationAction` early return:

```rust
if decision_type == webkit6::PolicyDecisionType::Response {
    if let Some(response) = decision.downcast_ref::<webkit6::ResponsePolicyDecision>() {
        if response.is_mime_type_supported() {
            return false; // normal load, nothing to decide
        }
        decision.download(); // unsupported type becomes a normal download
        return true;
    }
    return false;
}
```

Regression tests that would go with it: a GUI test asserting an
`application/octet-stream` link with no disposition writes one file into
`downloads/<app-id>/`; the existing attachment test still passes unchanged;
`text/html` and `text/plain` still load and never create a download; a download
is still refused/cancelled when the destination directory is not writable.

This is a download-policy expansion and needs separate authorization. It was not
implemented, and the package was not rebuilt.

## 11. Code and packaging changes

**None.** No file in `nexus/src/`, `nexus/data/`, `nexus/packaging/` or
`nexus/Cargo.toml` was modified in this phase. The only files written are the two
reports named in section 15.

Because nothing changed, no rebuild was justified, and the M10.2 artifact is
preserved unchanged as the historical baseline.

## 12. Regression test results

Run on the Ubuntu 26.04 development host against the unchanged source:

| Command | Result |
|---|---|
| `cargo check --locked --all-targets` | exit 0 |
| `cargo build --locked` | exit 0 |
| `cargo test --locked` | 230 passed, 0 failed (159 lib, 8 chromium, 27 database, 8 registry, 5 profile, 15 lifecycle, 8 webkit) |
| `cargo test --release --locked` | 229 passed, 0 failed (158 lib + the same 71 integration tests) |
| `make check` | exit 0; `fmt: SKIPPED (rustfmt is not installed)`, `clippy: SKIPPED`, `lint: python and bash syntax OK` |

Graphical suites (25 WebKitGTK, 27 Chromium) were **not** run in this phase: they
open real windows on the user's active desktop session, and no application
source changed. Their last full run is recorded in `M10_1_EXECUTION_REPORT.md`.

Cleanup: the test container was removed; no stray NEXUS, Xvfb or browser process
was left running.

## 13. Package artifact

No new artifact.

| Item | Value |
|---|---|
| Path | `nexus/target/deb/nexus-desktop_0.1.0-1_amd64.deb` |
| SHA-256 | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` |
| Size | 977,346 bytes |
| Status | unchanged M10.2 baseline, re-verified in this phase |

## 14. Remaining release blockers

| Blocker | Kind | Owner |
|---|---|---|
| No real GNOME Shell verification (grid, icon rendering, launcher, association, Wayland identity) | evidence gap | needs a 24.04 GNOME session |
| Maintainer name and email are a placeholder | metadata | project owner |
| Homepage decision (`https://github.com/Kaderraji/NEXUS` is available evidence) | metadata | project owner |
| Package unsigned, no repository | distribution | out of scope so far |
| Plain link without a disposition ends in an error instead of a download | product behaviour | needs authorization for the small fix |
| 26.04: install and launch verified, no GNOME test, no 26.04 build | evidence gap | later |

None of these blocks a *review* of the package; all of them block a public
release.

## 15. Final Git state

| Item | Value |
|---|---|
| Branch / HEAD | `feat/phase-1-foundation` / `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (unchanged) |
| Staged files | 0 |
| Working-tree entries | 61 before, 63 after; the two new report files are the only additions this phase |
| `audit/` | untouched, 20 files, aggregate hash unchanged |

New untracked files: `nexus/research/phase-2b.4/M10_3_EXECUTION_REPORT.md`,
`nexus/research/phase-2b.4/M10_3_RELEASE_READINESS.md`.

Nothing was staged, committed, pushed, stashed, reset or rebased. No system
package was installed on the host, and no host configuration was changed.

## 16. Gate verdict

**CONDITIONAL.**

Verified in this phase: desktop entry, icon and AppStream metadata are valid and
mutually consistent; the icon renders correctly across sizes and resolves from
the installed hicolor theme; the release metadata is separated into verified,
optional and required items with no invented identity; the M10.2 navigation
report is now explained by a deterministic reproduction and a documented WebKit
contract; and the unchanged package still passes 230 debug and 229 release tests
plus `make check`.

Not verified: every GNOME Shell behaviour, because no Ubuntu 24.04 GNOME session
was available and the environment had to stay untouched.

The gate is not BLOCKED: nothing found prevents a first release review. The gaps
are evidentiary and metadata, not defects in the package.
