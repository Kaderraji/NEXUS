# NEXUS M9 — Capability Foundation and Scope Gate

Date: 2026-12-12. Type: discovery and proposal. No implementation is authorized
by this document.

Baseline: `feat/phase-1-foundation` at `263a7e8cd44f26f1ae7a1367f7ea69d518321545`
with the uncommitted M0–M8.2 work and the M8.3 report. M8.3 verdict: PASS. The
four required documents were reconciled to that state before this investigation
(see `M9_EXECUTION_REPORT.md`).

Evidence labels: **VERIFIED** (source, a command or a test I ran),
**ASSUMED** (plausible but not demonstrated). Product decisions that were open
at first writing are now settled in D.6.

---

## A. Current-state findings

### A.1 Launch and observation surface

| Behaviour | Current state | Source |
|---|---|---|
| Open dispatch by engine | VERIFIED; `ui::launch` sends Chromium to the host and builds a WebKit window | `src/ui/launch.rs` |
| Chromium launch | VERIFIED; app-mode `--app=<url>` with a dedicated `--user-data-dir` | `src/chromium/mod.rs` `spawn` (`:1760` ff.) |
| Chromium window attribution | VERIFIED; `xwininfo`/`xprop`, `_NET_WM_PID`, `WM_CLASS`, `_NET_WM_WINDOW_TYPE_NORMAL`, verified main PID | `src/chromium/x11.rs` (`list_windows`, `app_windows_of`), `src/chromium/mod.rs` `window_evidence` |
| Chromium open while tracked | VERIFIED; returns early, refreshes the dashboard, does not focus or reopen a window | `src/chromium/mod.rs:832-843` |
| Adopted windowless runtime | VERIFIED; stays `Idle`, monitored, no spawn deadline | `src/chromium/mod.rs` `bind`, `phase_after_bind`, `startup_deadline_applies` |
| Chromium close/focus | VERIFIED absent; no `WM_DELETE_WINDOW` or `_NET_ACTIVE_WINDOW` code, no event sender, `xdotool`/`wmctrl` not installed | grep of `src/`; `command -v xdotool wmctrl` |
| WebKit load/close/retry | VERIFIED; coordinator-owned, generation-guarded | `src/ui/app_window.rs`, `src/webkit.rs` |

### A.2 WebKit downloads

- **VERIFIED:** the runtime already receives the download signal and cancels
  every download. `src/webkit.rs:297-305` connects
  `NetworkSession::connect_download_started`, extracts the request URI, calls
  `download.cancel()` and emits `WebEvent::DownloadBlocked { url }`.
- **VERIFIED:** the UI drops that event silently:
  `src/ui/app_window.rs:567` matches `DownloadBlocked` together with
  `NavigationBlocked` and does nothing. The user gets no message.
- **VERIFIED:** a downloads directory exists and is created at startup but is
  never used: `Paths::downloads_dir()` = `<data_dir>/downloads`
  (`src/config/settings.rs:52,86`).
- **VERIFIED:** the bindings expose the full download API on WebKitGTK 2.52.6:
  `Download::set_destination`, `destination`, `connect_finished`,
  `connect_failed`, `connect_created_destination` (`webkit6` 0.6.1,
  `src/auto/download.rs`; `connect_download_started` at
  `src/auto/network_session.rs:275`).
- **VERIFIED (M9 probe, 2026-12-12):** the signal fires in this environment
  for a `Content-Disposition: attachment` response, and WebKit accepts the
  destination set from the handler before data is written. See D.10 and the
  ignored test `download_started_fires_and_the_destination_is_accepted`.
- **VERIFIED:** the handler is attached to the per-application
  `NetworkSession`, so a download signal cannot cross an application boundary.

### A.3 WebKit permissions, popups, uploads

- **VERIFIED:** every permission request is denied by policy
  (`src/webkit.rs:457-463`, `request.deny()`); the policy decision callbacks
  refuse downloads, popups, file choosers and navigation outside
  `http`/`https` (plus WebKit's `about`/`blob`/`data`).
- **VERIFIED:** there is no permission UI, no storage for a grant, and no
  per-site model.

### A.4 Profiles

- **VERIFIED:** one `0700` profile per application, `owner.json` `0600`, engine
  subtrees created on first launch (`src/profiles.rs`,
  `ChromiumProfile::prepare` at `src/chromium/profile.rs:67`,
  `ProfileStorage::prepare` at `src/webkit.rs:147`).
- **VERIFIED:** deleting an application removes rows and history but keeps the
  profile directory; no profile deletion, backup or migration exists.
- **VERIFIED:** an engine change allocates a new profile and leaves the old one.
- **OPEN (M8.3-L6):** the engine subdirectory inside a profile is not
  symlink-checked.

### A.5 What the documents already list as candidates

- `nexus/docs/ARCHITECTURE.md`, "Deliberate omissions": no window close/focus,
  no permission UI, no download support, no profile deletion/backup/migration.
- `nexus/docs/LIFECYCLE.md`, "Not implemented": no close or focus action for an
  external Chromium window; no download or permission decision UI.
- `docs/STATUS.md`, "Next steps": reopening an `Idle` window, closing/focusing a
  Chromium window, WebKit download/permission/popup hardening, profile work.

These are investigation candidates, not requirements.

---

## B. Candidate evaluation

Scoring: value and feasibility are qualitative; "architecture" is the impact on
the accepted coordinator, ownership and lifecycle contract.

| Candidate | User value | Feasibility on this host | Architecture impact | Security/privacy | Testability | Size |
|---|---|---|---|---|---|---|
| **C1 WebKit download to disk** | medium-high: the common "save this file" action currently does nothing | high: API present, directory present, one session signal; signal delivery unverified | low: `WebKit` adapter + window event; no coordinator or schema change; downloads are not lifecycle | **changes the product policy** from "refuse all" to "write network content"; needs filename/destination/overwrite rules | high: local HTTP server can serve an attachment; `pump_until` on the finished signal; file bytes are assertable | small (2 source files + test) |
| **C2 Chromium window close/focus** | medium-high: an `Idle` browser cannot be brought back; NEXUS cannot close a window it launched | **blocked**: needs X11 client-message sending; `xdotool`/`wmctrl` absent, no Xlib/XCB crate; a subprocess helper would need a new system package or dependency | low-medium: a new external action path; must verify the exact window and never touch another browser's window | medium: sending `WM_DELETE_WINDOW` to the wrong window closes a user's browser; focus can steal input | medium: X11 active-window checks are WM-dependent; the host runs GNOME but tests also run without a WM | medium-large with a new helper |
| **C3 WebKit permission UI** | medium: sites cannot use geolocation/camera/microphone | high technically, but every grant is a policy change | medium: needs a request object bound to a live generation, a prompt lifecycle and a grant store | high: per-site permissions must persist safely and never grant by default | medium: a local page can request a permission, but a real modal decision needs a UI driver | medium |
| **C4 Profile handling (delete/backup)** | medium: disk space and user control | high technically | low: profile store only | **destructive**: deleting a profile destroys cookies/storage; backup has format questions | medium: deletion is easy to test, but the product contract (when, confirm, what is kept) is missing | medium |
| **C5 Visible "download refused" notice** | low-medium: replaces silence with a true message | high: one event already exists; no API risk | very low: one match arm | none (no policy change) | high | trivial (1 file + test) |

### B.1 Rejected or deferred

- **C2** is not viable in this phase. It needs either a new system package
  (`xdotool`/`wmctrl`), a new dependency (`x11rb`), or a hand-written X11
  protocol client, and it is destructive by nature. §5 of the phase rules makes
  that a stop condition. It also needs a product decision about which window
  may be closed. **Deferred, dependency- and policy-gated.**
- **C3** is a security-policy change with persistence. The prompt forbids
  inventing the policy; it also needs a grant model that does not exist.
  **Deferred.**
- **C4** is destructive and the retention rule ("never delete implicitly") is an
  accepted contract. Changing it needs an explicit product decision.
  **Deferred.**
- **Idle-window reopen** (not in the candidate list, investigated because Open
  does nothing on `Idle`): needs a control channel into the running browser. The
  only available lever is a second browser invocation, which Chrome's singleton
  forwards to the existing process; whether that creates a window when none
  exists is unverified and is not a contract NEXUS can rely on. **Not viable
  without a control channel; do not build on it.**

### B.2 Cross-cutting notes

- No candidate needs a new dependency, a schema change or a coordinator change.
  C1 and C5 are the only ones with a small source footprint.
- Downloads must not become lifecycle facts: a completed, failed or cancelled
  download must not write a row, allocate a token or move `Active`/`Idle`.
- The web content is untrusted. Any file write must resolve inside one fixed
  directory and must not accept a path from the server.

---

## C. Recommended first capability

**C1 — WebKit downloads to the existing downloads directory**, with the
smallest honest contract: save to a fixed NEXUS-owned directory, show a
non-blocking result, never open the file automatically. C5 (the visible refusal)
is the fallback if the download policy is not approved; it is not a substitute
capability.

Why C1 over the others:

- It is the only candidate that is both substantial and implementable without a
  new dependency, a schema change, a coordinator change or a system package.
- The API, the per-session signal and the destination directory already exist.
  The current behaviour is a silent no-op, which is a real user-visible gap.
- Its architectural impact is confined to the WebKit adapter and the window
  event handler. It does not touch the existing accepted runtime architecture.
- It is deterministically testable with the existing harness: the local server
  can send an attachment and the test can wait for the download's `finished`
  signal, without sleeping for a fixed time.

Why it could not start then: allowing network content to write files reverses a
documented security decision ("downloads are refused by policy"). The destination
model, filename rules, overwrite policy and cancellation semantics are product
and security requirements that this phase must not invent. The phase rules also
make a security-policy change a stop condition. The signal delivery itself was
unverified (`ASSUMED`, A.2).

**Gate at first writing: BLOCKED — REQUIREMENTS OR EVIDENCE MISSING.** The owner
has since answered D.6, and a probe has observed `download_started` and an
accepted destination (D.10). The gate is now `READY FOR IMPLEMENTATION REVIEW`
(section G).

---

## D. Proposed behavior contract (C1)

The owner settled the open items on 2026-12-12 (D.6). Nothing here is an
implemented default.

### D.1 User-visible behavior

- A download started by the current WebKit page is saved under the NEXUS data
  directory and the window shows a non-blocking result (banner or status row)
  with the saved file name.
- The file is never opened automatically. The user opens it from the file
  manager.
- A refused or failed download shows a true message; it never pretends to have
  saved a file.
- Chromium applications are unaffected: their downloads are handled by the
  external browser, and NEXUS does not observe or claim them.

### D.2 Preconditions

- The application is a WebKit runtime with a live view and a current token.
- The download belongs to that application's `NetworkSession`.
- The runtime's profile and data directory are writable.

### D.3 Success behavior (settled by the owner, 2026-12-12)

- The destination is `<data_dir>/downloads/<stable-application-id>/`. The
  identifier is the internal NEXUS application id, never the name, title or URL.
- The directory is created with owner-only permissions, resolved and validated
  before any write. A destination that escapes it is refused.
- The server name is a suggestion only. Path components and both separators are
  removed; control and invalid characters become `_`; empty, `.` and `..` are
  replaced; leading/trailing whitespace and dots are trimmed; the fallback name
  is `download`. The final name is at most 180 UTF-8 bytes, cut only on a
  character boundary, and keeps a usable extension where practical.
- A collision never overwrites. The suffix is ` (1)`, ` (2)` before the
  extension, tested with exclusive creation, so a check-then-write race cannot
  overwrite.
- The runtime's lifecycle state and token do not change. No `commit_plan` call
  and no lifecycle event.
- The result is reported on the main context.

### D.4 Failure behavior

- A write error, a missing directory, or a failed download shows a message with
  the reason; the lifecycle state is unchanged.
- A destination outside the application download directory is refused before
  any write.
- A download that WebKit cannot start is reported once, not per retry.

### D.5 Cancellation and shutdown (settled)

- Closing the WebKit window cancels the downloads that the window started.
- NEXUS shutdown cancels all outstanding WebKit downloads.
- No download continues in the background after its owning window closes.
- Content is written to a `.part` file and the final name is published only on
  success. A crash can leave a `.part` file, which is never shown as complete.
- Cancellation must not block window close or shutdown without limit.
- Cancellation writes no lifecycle event, allocates or retires no token, and
  does not change `Active`, `Idle`, `Unloading` or `Unloaded`.

### D.6 Owner decisions (resolved 2026-12-12)

| Item | Decision |
|---|---|
| 1. Allow downloads | YES, restricted to the current WebKit application |
| 2. Destination | Per application: `<data>/downloads/<app-id>/` |
| 3. Filename rules | As in D.3: sanitise, 180 bytes, ` (n)` suffix |
| 4. Overwrite | Never. No overwrite prompt in this phase |
| 5. Auto-open | Never. Unchanged from D.5 of this proposal |
| 6. Close and exit | Cancel. `.part` file removed on orderly cancellation |
| 7. Size limit | None in this phase. Filesystem errors reported safely |
| 8. Chromium | Unchanged, no affordance |

The decisions approve the policy. They do not waive the technical gate below,
and they do not authorize implementation.

### D.7 State ownership

The `WebRuntime` owns the session and the download handlers. The window owns the
message. The coordinator, the registry and the ownership lock are not involved;
a download is not a lifecycle fact. No new persisted state.

### D.8 Backend-specific behavior

- WebKit only. `NetworkSession::connect_download_started` is per application.
- Chromium: no change; the external browser's own download UI applies.

### D.9 Explicit non-goals

- No download manager, queue, history or resume.
- No Chromium download observation.
- No permission, popup or upload support.
- No profile deletion, backup or migration.
- No lifecycle state or schema change.
- No automatic file opening or execution.

---

## E. Test and falsification plan

All tests belong to `tests/webkit_graphical.rs` (main-thread harness, `--ignored`).
Synchronisation uses `pump_until` on an observable condition, never a fixed
sleep.

1. **Signal and save (falsifies the feasibility assumption).** DONE at probe
   level: see D.10 and `download_started_fires_and_the_destination_is_accepted`.
   The implementation test keeps the `/attachment` route and asserts the saved
   path, the bytes and the `.part` → final transition.
2. **Lifecycle isolation.** After the download completes, assert the row's state
   and token are unchanged, the history length is unchanged, and no coordinator
   generation was allocated. This protects the "downloads are not lifecycle"
   rule.
3. **Path safety.** Serve a name such as `../../escape.txt` and an empty name;
   assert the resolved path stays inside the downloads directory (or the
   download is refused) and no file is written outside it.
4. **Failure.** Point the destination at an unwritable directory (a test-only
   data dir with mode `0500`); assert an error message and an unchanged
   lifecycle state.
5. **Cancellation.** Start a download from a server that streams slowly; close
   the window while it is in flight; assert the decided behaviour (cancelled,
   no partial file, or completed) and that the close still records
   `Unloading → Unloaded` through the coordinator.
6. **Per-application isolation.** Two WebKit applications with two sessions:
   a download in A produces no event and no file attributed to B.
7. **Regression set.** The full headless suites, the WebKit graphical suite and
   the Chromium graphical suite. The existing invariants must stay green:
   single-instance ownership, runtime identity/uncertainty, coordinator-only
   writes, commit-before-acceptance, receipt/token validity, stale-callback
   rejection, close/shutdown behaviour, engine isolation.

Falsification criteria: if the signal does not fire, if `set_destination` cannot
be applied before data arrives, or if cancelling on close leaves a lifecycle row
unwritten, the contract must be revised or the candidate rejected.

### D.10 Falsification evidence (2026-12-12)

A read-only probe test now answers the two gate questions. It builds its own
ephemeral `NetworkSession`, connects the same signal the runtime connects, and
loads a `Content-Disposition: attachment` response. It does not call
`WebRuntime::open`, whose handler cancels the download.

Command:

```text
DISPLAY=:0 TMPDIR=$PWD/target/test-tmp WEBKIT_DISABLE_DMABUF_RENDERER=1 \
  cargo test --locked --test webkit_graphical -- --ignored --test-threads=1 \
  --nocapture download_started_fires_and_the_destination_is_accepted
```

Observed output:

```text
PROBE started_url="http://127.0.0.1:40021/attachment" destination_before=None
destination_after=Some(".../nexus-2b2-download-probe-.../probe.bin")
existed_at_start=false finished=true failure=None
1 test(s) passed
```

Results:

1. `download_started` fires for an attachment response. **VERIFIED.**
2. `set_destination` is accepted from the handler. `destination()` returns the
   given path and the file does not exist at that moment, so no data is written
   before the choice is made. **VERIFIED.**
3. The download reaches `finished` with no `failed` signal, and the saved file
   holds exactly the served bytes. **VERIFIED.**
4. `destination_before` was `None`: WebKit does not choose a path for us.
   **VERIFIED** on one run.

---

## F. Implementation boundary

Expected changes if C1 is approved:

| File | Change |
|---|---|
| `src/webkit.rs` | replace the cancel-and-report handler with destination selection, sanitisation and result events; keep the handler per session |
| `src/ui/app_window.rs` | show the result/failure message; no lifecycle call |
| `src/config/settings.rs` | none expected: `downloads_dir()` and its creation already exist |
| `tests/webkit_graphical.rs` | `/download` route and tests E1–E6 |

- No schema or migration change.
- No new dependency.
- No system package.
- No coordinator, registry, receipt or lock change.
- No change to Chromium.

If the contract needs a per-application destination, that is still a path
computation in `ProfileStorage`, not a schema change.

**Separate approval required:** the owner has settled the security policy (D.6)
and the technical gate has passed (D.10). Implementation still needs its own
explicit authorization.

---

## G. Gate decision

*Historical. Superseded by section H, where C1 was implemented and tested.*

**READY FOR IMPLEMENTATION REVIEW.**

The D.6 decisions are settled (D.6). The technical gate passed: the signal fires
and the destination is accepted before data is written (D.10).

Conditions that stay open:

- The implementation tests in E remain to be written; the probe is not the
  implementation test.
- Cancellation on close and shutdown needs a real test before the capability is
  called done.
- The open Low and Informational findings from M8.3 stay open and are not
  changed by this capability.

This gate authorizes review, not implementation. C2, C3, C4 and the Idle-reopen
idea stay deferred for the reasons in B.1.

---

## H. Implementation record (2026-12-12)

C1 is implemented. This section records what differs from the expected boundary
in F. The behavior in D.3, D.5 and D.6 is unchanged.

### H.1 Code

| File | Change |
|---|---|
| `src/webkit.rs` | `DownloadTracker` per runtime; destination chosen in `decide-destination`; sanitisation; `.part` reservation; size check; hard-link publication; cancel on drop/terminate; `DownloadSaved`/`DownloadFailed` events replace `DownloadBlocked` |
| `src/ui/app_window.rs` | shows both download events in the existing banner; hides the banner button for them; no coordinator call |
| `src/config/settings.rs` | `Paths::app_downloads_dir(app_id)`: `<data>/downloads/<app-id>` stays in the path abstraction |
| `tests/webkit_graphical.rs` | numbered attachment, slow and broken routes; tests A–G plus a symlink test; 27 cases (25 selected) |

No schema, dependency, coordinator, registry, Chromium or lock change.

### H.2 Deviations from the expected implementation

1. The server name is not available in `download_started`. It arrives in
   `decide-destination`, so the destination is chosen there, not in
   `download_started`. D.10's probe already showed WebKit accepts
   `set_destination` before data is written.
2. `set_allow_overwrite(true)` is needed: the capability creates the `.part`
   file itself with `create_new` to reserve the name, and WebKit refuses to
   write to an existing file. This allows exactly that empty `.part` file.
   Final files are still never replaced, because publication is an exclusive
   hard link.
3. WebKitGTK emits `finished` when a connection ends before the declared
   `Content-Length`. Without a check, a truncated body would be published. The
   capability compares the saved size with the declared length before
   publication and reports an incomplete download (D.4). Verified by the
   `/broken` route: 13 of 27 bytes, no final file.
4. WebKit itself substitutes the last URL segment when the suggested name is
   empty, `.` or `..`. The `download` fallback therefore cannot be reached
   through those three cases here; it is covered by unit tests.

### H.3 Evidence

- Full WebKitGTK graphical suite: 25 tests passed, including the probe and 9
  new tests. Observed names include `../../escape.txt` → `escape.txt`,
  `..\..\win.txt` → `win.txt`, control and invalid characters → `_`, a
  204-byte name → 180 bytes with `.txt`, and `документ.txt` unchanged.
- Two concurrent downloads of `same.txt` produced `same.txt` and
  `same (1).txt` with the two different bodies; nothing was overwritten.
- A stale `report.txt.part` was never published; the next download saved
  `report (1).txt`.
- Window close and `close_all` (the shutdown path) removed the `.part` file in
  11–24 ms and left `Unloaded`.
- A read-only downloads root and a symlinked application directory both
  produced a banner message and no file. Lifecycle state, history and token
  generation were unchanged by a failed download.
- Two applications saved the same name in their own directories; dropping one
  runtime did not cancel the other's download.

### H.4 Gate

**PASS — IMPLEMENTED AND TESTED.** The conditions in G are met for this scope.
Known limits are recorded in the execution report (hard-link filesystems,
chunked bodies without a declared size, stale `.part` files are not swept).
C2, C3, C4 and the Idle-reopen idea stay deferred.
