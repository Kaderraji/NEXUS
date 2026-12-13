# NEXUS M10.5 — Packaging Corrections and Release Candidate: Execution Report

Date: 2026-12-12
Gate: **CONDITIONAL**

The candidate is built and verified. One bounded verification requirement stays
open: the WebKit graphical suite has a flaky cancellation test, and the flake
leaves a real `.part` file behind. The cause is older than this phase.

## 1. Initial Git state

Recorded before any change.

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged changes | none |
| Unstaged tracked changes | 25 files, 9,913 insertions, 932 deletions |
| Untracked entries | 41 (mostly reports, `nexus/data/`, `nexus/packaging/`, three `src/` files) |
| Porcelain entries | 66 |
| Existing artifact | `nexus/target/deb/nexus-desktop_0.1.0-1_amd64.deb` |
| Artifact size | 977,346 bytes |
| Artifact SHA-256 | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` |
| `audit/` aggregate | `1f1dd66e6c451aa9c1820b78655cfa4c27bfa1d4d343affd983b91092fe6bf19` |

The full `git diff` was inspected. The M10.4 audit, the M10.4 checklist and the
M10.3 report were read. `audit/` was not touched. No user work was changed.

## 2. Findings from the WebKit diff review

The working tree holds the whole M9/M10 download implementation (uncommitted).
This phase reviewed only the part that the M10.4 audit called the "M10.4
change".

What changed:

- `connect_decide_policy` now handles `PolicyDecisionType::Response`.
- If the response MIME type is not displayable, the URI is `http` or `https`,
  and the navigation policy allows it, the handler calls `decision.download()`.
- A helper `is_network_url` was added.
- Two graphical tests were added:
  `h_a_top_level_response_without_a_disposition_is_downloaded` and
  `h_a_displayable_response_still_loads_and_downloads_nothing`.

Why it changed: WebKit cancels a top-level response it cannot display. A plain
link to a file served without `Content-Disposition` ended in a frame load error
instead of a saved file. The M10.3 investigation recorded this limitation.

Does it change the M9 policy: no. The response is turned into a download, and
the download then uses the existing path only: per-application directory, name
sanitising, exclusive name reservation, `.part` file, hard-link publication,
no overwrite, cancel on close and on shutdown. It opens nothing, executes
nothing, and leaves `about`, `blob` and `data` URIs alone.

New failure modes: none found from this change. The one graphical failure in
this phase appears with and without the change (section 12).

Decision: **include the change.** It is necessary, bounded, and covered by two
tests that pass.

## 3. Decision record

| Question | Answer |
|---|---|
| Necessary? | Yes. Without it, a plain file link fails. |
| Bounded? | Yes. One response branch, one helper, two tests. |
| Preserves M9? | Yes. It reuses the download path and adds no destination. |
| Enough coverage? | Yes for the change itself; both new tests pass. |
| Included in the candidate? | Yes. |

## 4. Debian metadata corrections

Changed in `nexus/packaging/build-deb.sh`:

- `Maintainer: NEXUS contributors <nexus@invalid>` became
  `Maintainer: Kader Raji <kaderraji9@gmail.com>` in both control heredocs.
- `Homepage: https://github.com/Kaderraji/NEXUS` was added to both control
  heredocs.
- The changelog trailer now uses `Kader Raji <kaderraji9@gmail.com>`.
- The default version became `0.1.0-2`.

Changed in `nexus/data/desktop/io.github.kaderraji.Nexus.metainfo.xml`:

- Added `<url type="homepage">https://github.com/Kaderraji/NEXUS</url>`.

Changed in `nexus/packaging/README.md`:

- Documents the fixed identity, the checksum rules, the new version, and the
  removal of the old warnings.

Validator results:

| Command | Result |
|---|---|
| `appstreamcli validate --no-net` on the repository file | exit 0, "Validation was successful: pedantic: 1" |
| `appstreamcli validate --no-net` on the packaged file | exit 0, same output |
| `desktop-file-validate` on the repository and packaged entry | exit 0, no output |

The `url-homepage-missing` warning is gone. No other application metadata was
changed.

## 5. `md5sums` correction and independent validation

The old script ran `find . -type f` from the staging root, so the manifest
listed `DEBIAN/control` and `DEBIAN/md5sums`.

The new script does this:

1. Stages the payload first.
2. Runs `find . -type f ! -path './DEBIAN/*'` from the staging root.
3. Sorts with `LC_ALL=C sort -z`, so the order is fixed.
4. Writes the manifest into `DEBIAN/md5sums` only after the list is made.
5. Stops if the manifest is empty or contains a `DEBIAN/` line.
6. Runs `md5sum -c --quiet DEBIAN/md5sums` from the staging root and stops on
   any mismatch.

Standalone test of the logic, before any build, on a two-file staging tree:

| Check | Result |
|---|---|
| Manifest listed only payload files | 2 lines: `usr/bin/nexus`, `usr/share/doc/copyright` |
| `md5sum -c` from the root | `CHECK OK` |
| Two runs give the same manifest | yes, both `ecbc5a18…` |
| No `DEBIAN/` line, no self reference | yes |

In the built package the manifest has 6 lines. `md5sum -c` from the extracted
package root reports `OK` for all 6. The control archive holds only `control`
(907 bytes) and `md5sums` (487 bytes).

## 6. Source-state provenance

The candidate is built from the working tree, not from HEAD. No commit was
made, and none is needed.

| Item | Value |
|---|---|
| Git HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Tracked modifications | 25 files, unchanged by this phase |
| Untracked source | `nexus/data/desktop/`, `nexus/data/icons/`, `nexus/packaging/`, `nexus/src/chromium/owner.rs`, `nexus/src/core/coordinator.rs`, `nexus/src/core/instance_lock.rs` |
| Packaging changes this phase | `packaging/build-deb.sh`, `packaging/README.md` |
| Metadata change this phase | `data/desktop/io.github.kaderraji.Nexus.metainfo.xml` |

Key files at build time:

```text
Cargo.lock                                        6ca082a2fb5d4b666f1dcbdd6776d285810c1c9bd7755263df819448a249cb3b
src/webkit.rs                                     762c0ed4610991fd56a4cd8128a39394130e4b2ce416b2bad86a20df1f4e40f1
tests/webkit_graphical.rs                         5db2bdc3fe3a4ecabf8fcd12518ce43e76f6d83fe9442f7e56de34887366948c
packaging/build-deb.sh                            e41e591002c73f5610f5b5652174bf0cabc33ea30f8e95189d9835fb57890f40
data/desktop/io.github.kaderraji.Nexus.metainfo.xml 3a7599988056285177ae64febd33057a8e8b26c3fa8ab3d07a81521d67163120
```

Limitation: the candidate is tied to these hashes, not to a commit. A rebuild
from the same tree is expected to give the same binary, but the `.deb` bytes
also depend on timestamps, so bit-identical output is not claimed.

## 7. Build environment

| Item | Value |
|---|---|
| System | Ubuntu 24.04.5 LTS (Noble), container |
| Source mount | repository mounted read-only at `/src` |
| rustc | 1.93.1 (01f6ddf75 2026-02-11) |
| cargo | 1.93.1 (083ac5135 2025-12-15) |
| GTK | 4.14.5 |
| libadwaita | 1.5.0 |
| WebKitGTK 6.0 | 2.52.6 |
| SQLite | 3.45.1 |
| Build command | `cargo build --release --locked`, then `cargo build --locked`, then `packaging/build-deb.sh` |

The build wrote only outside the repository. `build-deb.sh` printed its own
`md5sum -c` result without error.

## 8. Candidate artifact identity

| Item | Value |
|---|---|
| Path | `nexus/target/deb/nexus-desktop_0.1.0-2_amd64.deb` |
| Size | 977,456 bytes |
| Package version | `0.1.0-2` |
| Built | 2026-12-12 17:24 UTC |
| Historical artifact | `nexus/target/deb/nexus-desktop_0.1.0-1_amd64.deb` kept, unchanged |

## 9. SHA-256

```text
c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc  nexus-desktop_0.1.0-2_amd64.deb
e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a  nexus-desktop_0.1.0-1_amd64.deb (unchanged)
```

## 10. Package integrity results

| Check | Result |
|---|---|
| Package name | `nexus-desktop` |
| Version | `0.1.0-2` |
| Architecture | `amd64` |
| Maintainer | `Kader Raji <kaderraji9@gmail.com>` |
| Homepage | `https://github.com/Kaderraji/NEXUS` |
| Section / Priority | `web` / `optional` |
| Installed-Size | 2,752 KiB |
| `Depends` | same 8 libraries as `0.1.0-1`, from `dpkg-shlibdeps` on Noble |
| `Recommends` | `x11-utils` |
| Payload files | 6, all `root:root`; binary `0755`, data `0644` |
| Maintainer scripts | none |
| `conffiles` | none |
| Files under `$HOME` | none |
| Development or temporary files | none in the payload |
| Desktop entry, icon, metainfo, copyright | byte-identical to the repository files |
| `md5sums` | 6 lines, all `OK`, no `DEBIAN/` line |
| Binary | stripped PIE, 2,751,640 bytes, 11 `DT_NEEDED` entries, highest symbol `GLIBC_2.39`, `ldd` 0 "not found" |
| M10.4 change in the binary | present (`response downloaded` found in the strings) |

The packaged binary differs from the `0.1.0-1` binary as expected:

```text
112fa1806bb55fae208c8dc1b8e3c9460bd458e2b6c5e4d7b504b9c47e1cb9da  0.1.0-1  /usr/bin/nexus
db61fab5bb8bd4d49dd30a50ea57cd851b56c71ca6316dbf7df8e9a662d64712  0.1.0-2  /usr/bin/nexus
```

## 11. Noble installation results

Isolated Noble container. Nothing was installed on the host.

| Step | Result |
|---|---|
| APT dependency resolution | `apt-get install` of the local file succeeded for both versions |
| Installation of `0.1.0-1` | `installed=0.1.0-1` |
| First launch | ran until the 15 s timeout (exit 124), so it stayed up |
| Data created | `nexus.db` with WAL, `nexus.owner.lock`, `downloads/`, `icons/`, `logs/`, `profiles/` |
| Database | `PRAGMA user_version` = 3; tables `applications`, `app_preferences`, `lifecycle_events`, `profiles`, `sqlite_sequence` |
| Upgrade to `0.1.0-2` | `Unpacking … over (0.1.0-1)`, `installed=0.1.0-2` |
| Launch of the candidate | exit 124 after 15 s |
| Candidate start log | `NEXUS starting version="0.1.0"`, `primary NEXUS instance acquired`, `database ownership acquired`, `database ready schema_version=3` |
| Desktop entry and icon installed | present before removal, gone after removal |
| Chromium absent | NEXUS started without Chrome or Brave |
| WebKit rendering | **not verified in the container**; the container blocks the WebKit sandbox (`bwrap: Creating new namespace failed`). Rendering is covered by the host graphical suite, which uses a real `WebView` |

The session was Xvfb, not GNOME Shell. No GNOME Shell claim is made.

## 12. Upgrade and user-data preservation results

Disposable container with a test user. Four user files were recorded with
`sha256sum`: the database, the owner lock file, the log, and one file placed by
hand in a downloads directory (`report.txt`, `1bfbf8c0…`).

| Step | Files | Result |
|---|---|---|
| Before | 4 | baseline |
| After upgrade to `0.1.0-2` | 4 | all four hashes identical |
| After launch of the candidate | 4 | identical except `logs/nexus.log`, which the launch appended to |
| After remove | 4 | identical; binary, desktop entry and package record gone |
| After reinstall | 4 | identical |
| After purge | 4 | identical; binary gone |

The database hash stayed `d25d0fd9…` through every step. The hand-placed
download file stayed byte-identical, and its content was printed at the end.
No step overwrote, moved or deleted user data.

## 13. Regression results

Run on the host, from the real working tree, after `cargo clean -p nexus`.

| Command | Result |
|---|---|
| `cargo check --locked --all-targets` | exit 0 |
| `cargo build --locked` | exit 0 |
| `cargo test --locked` | exit 0, 159 lib tests plus the integration suites |
| `cargo test --release --locked` | exit 0 |
| `make check` | exit 0; fmt and clippy SKIPPED (not installed) |
| Chromium graphical (`--ignored --test-threads=1`) | 27 of 27 passed, exit 0 |
| WebKit graphical (`--ignored --test-threads=1`) | 26 of 27 passed, exit 1, both full runs |

The WebKit failure is one test and it is not stable:

- First full run: `e_closing_the_window_cancels_an_in_flight_download`,
  `.part file left after close: ["report.txt.part"]`.
- Second full run: `e_shutdown_cancels_an_in_flight_download`,
  `.part file left after shutdown`.
- The new tests `h_a_…` passed in both full runs.

Investigation:

1. The close test alone failed 5 times in 10 runs.
2. A probe that waits one second of main-loop turns after `close()` still found
   the `.part` file in 5 of 10 runs. The file stays on disk; this is not only a
   test-timing artifact.
3. A copy of the tree with the M10.4 response branch removed still failed 2
   times in 10 runs. The change is not the cause. The defect is older than this
   phase.
4. A container cannot run the graphical tests (the WebKit sandbox needs
   namespaces), so the comparison was done on the host.
5. One intermediate run used a stale test binary; `cargo clean -p nexus` was
   run, the binary was checked, and the table above uses the real source.

Consequence: the leftover `.part` file is a real, bounded defect of the
download cancellation path. It leaves a temporary file in the application's own
download directory. It does not overwrite, publish or expose anything.

## 14. Remaining limitations

Not resolved by this phase, and not claimed:

- Real GNOME Shell integration (grid, dock, window association, launch
  feedback).
- Native Wayland application identity.
- Ubuntu 26.04 native build and APT upgrade path.
- Package signing, APT repository, automatic updates.
- Windows support.
- Reproducible, bit-identical rebuild.
- RAM claims: no memory claim is made.

Open defects:

1. Download cancellation leaves a `.part` file behind in some runs, on window
   close and on shutdown.
2. The unsupported-MIME limitation from M10.3 is now handled for `http` and
   `https` links by the included change.

## 15. Final Git state

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (unchanged) |
| Staged changes | none |
| Porcelain entries | 68 (66 before this phase, plus the two new reports) |
| `audit/` aggregate | `1f1dd66e6c451aa9c1820b78655cfa4c27bfa1d4d343affd983b91092fe6bf19` (unchanged) |
| Artifacts | `0.1.0-1` unchanged; `0.1.0-2` added |

No stage, commit, push, stash, reset or rebase was done. Nothing was published.

## Gate

**CONDITIONAL.**

- Defect A (metadata) is corrected and verified.
- Defect B (`md5sums`) is corrected and verified.
- Defect C (source and artifact) is reconciled; the change is included and
  verified present in the binary.
- Package integrity is verified.
- Noble installation, upgrade, removal, reinstallation and purge preserve user
  data.
- One bounded requirement stays open: the WebKit graphical suite is not stable,
  because the cancellation path leaves a `.part` file behind in about half the
  runs. This defect is pre-existing and does not come from the included change.
