# NEXUS M10.4 — Response Policy for Undisplayable Downloads

Date: 2026-12-12
Phase: 2B.4 / M10.4
Verdict: **PASS** for the change in scope; the release gate stays
**CONDITIONAL** for the reasons already recorded in `M10_3_RELEASE_READINESS.md`.

This phase applies the one correction that the M10.3 report proposed and left
unauthorised: a top-level response that the view cannot display and that carries
no download disposition now becomes a normal download instead of a frame load
error. No other behaviour changed.

## 1. Initial state

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged files | 0 |
| Working-tree entries | 63 |
| Baseline package | `nexus/target/deb/nexus-desktop_0.1.0-1_amd64.deb`, 977,346 bytes, SHA-256 `e29d5d25…f1a28a` |

The package was **not** rebuilt. It no longer matches the source and is kept only
as the M10.2 artifact of record.

## 2. Cause, as measured in M10.3

WebKit sends a `Response` policy decision for every top-level response. NEXUS
handled only `NavigationAction` and returned "not handled" for the rest. For a
response the view cannot render, WebKit's default is to cancel the load, which
reaches the application as `Frame load interrupted` and no file.

## 3. Change

`nexus/src/webkit.rs`, in the existing `connect_decide_policy` closure:

- A `Response` decision is inspected before the navigation-action early return.
- If `ResponsePolicyDecision::is_mime_type_supported()` is true, the closure
  returns `false` and the load proceeds unchanged.
- If it is false, and the response URI is an `http`/`https` URL that
  `navigation_is_permitted` already accepts, `decision.download()` is called and
  the decision is claimed.
- Any other URI (including `about`, `blob`, `data` and `file`) keeps the old
  behaviour.
- A new private helper `is_network_url` limits downloads to network responses.

The download then follows the existing capability without change: destination
`<data>/downloads/<app-id>/`, name sanitising, exclusive `.part` file,
hard-link publication, cancellation on window close and shutdown, and no
lifecycle write.

## 4. Tests

Added to the graphical suite `nexus/tests/webkit_graphical.rs` (now 29 entries,
2 new):

| Test | What it proves |
|---|---|
| `h_a_top_level_response_without_a_disposition_is_downloaded` | Loading `application/octet-stream` with no disposition saves exactly one file named `file` with the exact body, no `.part` left, and the only load-failure report is the known `interrupted` one |
| `h_a_displayable_response_still_loads_and_downloads_nothing` | `text/plain` still renders inline, creates no file and no `.part` |

The test server gained two routes: `/file` (`application/octet-stream`, no
disposition) and `/plain` (`text/plain`).

## 5. Results

Run on the Ubuntu 26.04 development host, `DISPLAY=:0`:

| Command | Result |
|---|---|
| `cargo check --locked --all-targets` | exit 0 |
| `cargo test --locked` | 230 passed, 0 failed |
| `make check` | exit 0; `fmt`/`clippy` SKIPPED (not installed), python and bash syntax OK |
| `cargo test --locked --test webkit_graphical -- --ignored --test-threads=1 h_a_` | 3 passed (the 2 new tests plus one pre-existing test matched by the filter) |
| the same runner with `a_successful b_sanitised c_collisions d_partial g_applications download_started` | 6 passed — every existing download test |

Observed output: `DOWNLOAD undispositioned saved=["file"]`,
`PLAIN loaded, no download`.

Graphical suites were run on the live XWayland display `:0`; the Chromium
graphical suite was not run because no Chromium code changed.

## 6. Known limits

1. A download still produces one `WARN web load failed … Frame load interrupted`
   log line, and while the runtime is `Active` the existing reload banner shows
   it. This is unchanged from the M9 attachment path: WebKit reports the
   cancelled navigation, the file is saved correctly, and the lifecycle table
   records nothing for `Active + LoadFailed`. Fixing the banner text needs a
   download-scoped suppression rule that is not part of this change.
2. The name of an undispositioned download comes from the URL's last path
   segment, as WebKit suggests it; sanitising is unchanged.
3. No Noble re-verification was repeated: no native API or dependency changed,
   and the M10.1/M10.2 Noble evidence still applies to this source.
4. The package artifact predates this source change. A rebuild belongs to the
   next packaging phase.

## 7. Final state

| Item | Value |
|---|---|
| Branch / HEAD | unchanged / `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged files | 0 |
| Working-tree entries | 63 before, 64 after (this report is the only new file) |
| Package | unchanged, not rebuilt |

Nothing was staged, committed, pushed, stashed, reset or rebased. No system
package was installed, no user database was opened, and no `.deb` was built or
installed.

## 8. Gate

**PASS** for this change: the correction is implemented, covered by two new
graphical tests, and the existing download, lifecycle and headless suites still
pass.

The project's release gate remains **CONDITIONAL** per
`M10_3_RELEASE_READINESS.md`: no GNOME Shell verification, unresolved maintainer
identity, unsigned package and no repository.
