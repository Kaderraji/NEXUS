# NEXUS M9 — WebKit Download Capability: Execution Report

Date: 2026-12-12
Contract: `M9_CAPABILITY_PROPOSAL.md`, sections D.3, D.5, D.6 and H.
Verdict: **PASS**.

## 1. Scope and implementation summary

C1 is implemented: one restricted download capability for the embedded WebKit
runtime.

- A download is saved only from the current `WebView`.
- It is written only inside `<data>/downloads/<stable-application-id>/`.
- The server filename is untrusted text and never becomes a path.
- An existing file is never replaced.
- Downloads are cancelled when their window closes or NEXUS shuts down.
- Files are never opened or executed automatically.
- Chromium is unchanged.
- No schema, migration, dependency, system package or coordinator change.

The first unexpected finding changed the implementation: WebKitGTK emits
`finished` for a response whose connection ends before the declared
`Content-Length`. A truncated body would otherwise be published as a complete
download. The capability now compares the saved size with the declared size
before publication.

## 2. Files changed and rationale

| File | Change | Why |
|---|---|---|
| `nexus/src/webkit.rs` | `DownloadTracker`, sanitisation, `.part` reservation, size check, hard-link publication, cancellation on drop/terminate, `DownloadSaved`/`DownloadFailed` replace `DownloadBlocked` | the capability itself |
| `nexus/src/ui/app_window.rs` | show both download events in the existing banner; no coordinator call | user feedback, no lifecycle change |
| `nexus/src/config/settings.rs` | `Paths::app_downloads_dir(app_id)` | keeps `<data>/downloads/<app-id>` in the existing platform/data-directory abstraction |
| `nexus/tests/webkit_graphical.rs` | numbered attachment, slow and broken routes; tests A–G and a symlink test; 27 entries (25 selected) | required evidence |
| `docs/STATUS.md`, `nexus/docs/ARCHITECTURE.md`, `nexus/docs/LIFECYCLE.md` | describe the implemented behavior and its limits | documentation |
| `nexus/research/phase-2b.4/M9_CAPABILITY_PROPOSAL.md` | new section H (implementation record, deviations, gate) | contract record |

The proposal expected no `settings.rs` change. The small path helper is required
by instruction 2.2: the stable application id is joined to the data directory in
one place, and `src/webkit.rs` receives a finished directory, not an identifier.

## 3. Download flow and ownership model

```text
NetworkSession.download-started
  → DownloadTracker.start: keep the Download, connect finished/failed/decide-destination
Download.decide-destination(suggested name)
  → sanitise name
  → create <downloads>/<app-id>/ (0700, symlink refused)
  → reserve <name>.part with create_new
  → set_allow_overwrite(true); set_destination(<name>.part)
Download.finished
  → declared Content-Length must equal the saved size
  → hard-link <name>.part to the first free <name>
  → remove <name>.part
  → WebEvent::DownloadSaved { file_name, directory }
Download.failed, cancellation, early end
  → remove <name>.part
  → WebEvent::DownloadFailed { message } (unless the runtime is closed)
```

`WebRuntime` owns one `DownloadTracker`. `WebRuntime::drop` and `terminate`
cancel the tracker. The window close path (`app_window::shutdown`) and the
shutdown path (`connect_shutdown → windows.close_all`) both drop the runtime, so
both cancel downloads. Callbacks hold the tracker, not the runtime, and check a
`closed` flag after that point.

No download event calls `observe`, `commit_plan`, `accept_for`, a token, a
generation, the registry or a repository. A download has no lifecycle meaning.

## 4. Filename sanitisation and collision strategy

Sanitisation (one component, at most 180 UTF-8 bytes):

1. Keep only the text after the last `/` or `\`.
2. Replace control characters and `< > : " | ? *` with `_`.
3. Trim leading and trailing whitespace and dots.
4. If the result is empty, `.` or `..`, use `download`.
5. If it is longer than 180 bytes, split off a short alphanumeric extension
   (up to 16 bytes), cut the stem on a UTF-8 boundary, keep `stem.ext`.
6. Trim again after cutting; an empty stem becomes `download`.

Every reserved path and published path is checked by `inside_directory`, which
requires exactly one component below the application directory.

Collision: the final name is reserved by creating `<name>.part` with
`create_new`. A taken `.part` name, or an existing final file, moves to
`name (1)`, `name (2)` and so on. Suffixed names are re-truncated so the total
stays within 180 bytes. Concurrent reservations cannot both win because creation
is exclusive.

## 5. Temporary-file and publication behavior

- Transfer goes to `<final-name>.part`.
- `create_new` makes the reservation exclusive. WebKit is then allowed to
  overwrite exactly that empty file (`set_allow_overwrite(true)`); without it,
  WebKit fails with "File exists".
- Before publication the saved size is compared with the server's declared
  `Content-Length`. A mismatch removes `.part` and reports an incomplete
  download. This is required: WebKit reports `finished` for a connection that
  ends early. Observed with `/broken`: 13 of 27 bytes arrived, `finished` fired.
- Publication is `fs::hard_link(part, final)`. `link(2)` fails with `EEXIST`
  instead of replacing a file, so a completed file is never overwritten, even
  under a concurrent writer. `.part` is removed only after the link succeeds.
- A failed or cancelled transfer removes `.part`.
- A crash can leave `.part`. It is never published and never presented as a
  completed download; a later download with the same name skips that `.part`
  name.
- Publication is atomic on a local filesystem that supports hard links
  (ext4 and tmpfs were used). No fallback is attempted: if linking fails, the
  download is reported as failed and `.part` is removed. No crash-safe claim is
  made for filesystems without hard links.

## 6. Cancellation and shutdown behavior

- `WebRuntime::drop` cancels every active download and removes its `.part` file
  before the view is terminated.
- Window close (`app_window::shutdown` → runtime drop) and NEXUS shutdown
  (`close_all` → window close → runtime drop) take the same path.
- `cancel()` is asynchronous; NEXUS does not wait for the engine's callback and
  does not block the main loop. `.part` removal is synchronous.
- After cancellation the tracker is closed, so a late `finished`/`failed`
  callback emits no event and touches no UI. The UI also applies its existing
  generation and token guard to download events.

Measured close times with a 1.5 s slow transfer in flight:
window close 11–24 ms, `close_all` 8–21 ms. The row reached `Unloaded` in both.

## 7. Failure reporting

`WebEvent::DownloadSaved { file_name, directory }` and
`WebEvent::DownloadFailed { message }` are shown in the window's existing
`adw::Banner`. The banner button label is removed for these messages, so no
"Reload" action is offered for a download. A load failure restores the label.

Observed messages:

- `cannot prepare the download directory: Permission denied (os error 13)`
- `cannot prepare the download directory: … is a symlink`
- `the download is incomplete: 13 of 27 bytes arrived`
- engine failure text from `Download::failed`.

No silent failure path remains: every exit from an active download either emits
one result event, emits nothing because the runtime is closed, or is ignored
because the entry was already reported.

## 8. Test matrix and actual results

The suite is `nexus/tests/webkit_graphical.rs` (GTK main context, sequential).
All download tests use the local HTTP server and a real `WebView`; none calls a
helper only.

| Test | Contract | Result |
|---|---|---|
| `a_successful_download_saves_exact_bytes_in_the_application_directory` | A | PASS. `.part` present during the slow transfer, no final file; then `report.txt` with the exact body; only that file; directory mode `0700` |
| `b_sanitised_filenames_stay_inside_the_application_directory` | B | PASS. 12 real downloads; every saved name safe, inside the application directory, exact bytes, one file per case |
| `c_collisions_never_overwrite_and_concurrent_names_stay_distinct` | C | PASS. `report.txt` + `report (1).txt`; two concurrent downloads (`/slow/12`, `/slow/13` in iframes) gave `same.txt` and `same (1).txt`, both bodies correct |
| `d_partial_files_are_never_presented_as_completed_downloads` | D | PASS. Broken transfer reported incomplete, no file; a stale `report.txt.part` was never published and the next download saved `report (1).txt` |
| `e_closing_the_window_cancels_an_in_flight_download` | E | PASS. Close in 11–24 ms, `.part` removed, no final file, `Unloaded` |
| `e_shutdown_cancels_an_in_flight_download` | E | PASS. `close_all` in 8–21 ms, `.part` removed, `Unloaded` |
| `f_a_filesystem_failure_is_reported_and_changes_no_lifecycle_state` | F | PASS. Read-only downloads root: banner message, no file, state/history/token generation unchanged |
| `f_a_symlinked_application_download_directory_is_refused` | security | PASS. Refused with "is a symlink"; nothing written to the link target |
| `g_applications_download_into_separate_directories` | G | PASS. Same name in two applications, two directories; dropping one runtime did not cancel the other's slow download |
| `download_started_fires_and_the_destination_is_accepted` | M9 gate (probe) | PASS, still green |

Observed names for B (`suggested` → `saved`):

```text
report.txt → report.txt
../../escape.txt → escape.txt
..\..\win.txt → win.txt
"" → 3            (WebKit substitutes the URL segment)
"." → 4           (WebKit substitutes)
".." → 5          (WebKit substitutes)
bad\x01name.txt → bad_name.txt
a<b>c:d"e|f?g*h.txt → a_b_c_d_e_f_g_h.txt
"  ...name...  " → name
документ.txt → документ.txt
<200 x + .txt> → 180 bytes, ends .txt
archive.tar.gz → archive.tar.gz
```

WebKit sanitises the empty, `.` and `..` suggestions itself, so the `download`
fallback is covered by unit tests, not by those three end-to-end cases.

Unit tests added in `src/webkit.rs`: path/separator removal, control and invalid
characters, trimming, fallback, 180-byte cut with multibyte text, extension
preservation, suffix length, exclusive reservation, publication without
overwrite, and path containment.

## 9. Full regression results

| Command | Result |
|---|---|
| `cargo test --locked` | exit 0; **220 passed** (159 lib + 61 integration) |
| `cargo test --release --locked` | exit 0; **219 passed** (158 lib + 61 integration) |
| `cargo check --locked --all-targets` | exit 0 |
| `cargo build --locked` | exit 0 |
| `make check` (rustfmt/clippy absent, as documented) | exit 0; fmt/clippy SKIPPED, python and bash syntax OK, harness build/test OK |
| WebKitGTK graphical (`--ignored --test-threads=1`) | **25 passed**, 0 failed (27 entries, 2 are internal phases) |
| Chromium graphical (`--ignored --test-threads=1`) | **27/27 passed** on the second and third full runs |

The first Chromium full run had one failure in
`a_second_launch_does_not_create_a_second_instance`. That test passed alone and
in two later full runs. M9 does not touch Chromium; the failure is recorded as a
flake, not as resolved.

`make check` with rustfmt and clippy on `PATH` stops at `app-fmt` because of the
pre-existing formatting debt (documented L3), for example
`tests/webkit_graphical.rs:234, 1085, 1171, 1324, 1357, 1364` and
`src/ui/app_window.rs:259, 382, 541, 620, 687`. These lines are not part of M9.
Clippy with `-D warnings` fails only on the pre-existing
`src/core/app_registry.rs:785`. M9 adds no formatting or clippy difference and
no new warning.

## 10. Security and correctness review

- **Path traversal.** The separator is removed before anything else; no name can
  contain `/` or `\`. `inside_directory` repeats the check on both the `.part`
  and final path. Tests `../../escape.txt` and `..\..\win.txt` saved `escape.txt`
  and `win.txt` inside the application directory.
- **Symlink escape.** A symlinked application directory is refused with
  `symlink_metadata`; verified end to end. The check is not atomic against
  another process of the same user changing the directory between the check and
  the write. That actor is outside the capability's trust boundary and is
  documented, not silently accepted. NEXUS never opens the final path for
  writing, so a symlink placed at a final name only causes `EEXIST` and the next
  suffix is used.
- **UTF-8 truncation.** Cuts walk back to a character boundary; multibyte and
  204-byte ASCII cases are tested.
- **Exclusive creation.** `create_new` is the reservation itself, not a prior
  check. Two concurrent downloads were tested and produced distinct files.
- **Atomic publication.** `hard_link` cannot replace an existing file and is
  atomic on the tested local filesystems. It is not claimed for filesystems
  without hard links.
- **Allow overwrite.** `set_allow_overwrite(true)` is scoped to the empty `.part`
  file this code just created. It cannot reach a completed file because the
  final path is never given to WebKit.
- **Cleanup.** Cancellation, failure and a short body all remove `.part`. A
  stale `.part` is never published. A crash can leave it; it is not swept.
- **Late callbacks.** Closed tracker suppresses events; the window's generation
  and token guard also applies. No panic was observed when callbacks arrived
  after close.
- **Isolation.** Directory per stable id; same name in two applications stayed
  separate; one runtime's drop did not cancel the other's download.
- **Lifecycle invariance.** Download events never reach `observe`. Test F checks
  state, history and token generation before and after a download failure.

## 11. Known limitations and deviations

1. **Truncated transfers needed a fix.** WebKitGTK 2.52.6 reports `finished` for
   a connection that ends before `Content-Length`. The saved size is compared
   with the declared size before publication. A response without a declared size
   (chunked) cannot be checked; a truncated chunked body would be published as
   finished. This is the one remaining completeness gap.
2. **Publication needs hard links.** On a filesystem without them the download
   fails with a message and `.part` is removed. No copy fallback is used,
   because a copy would not be atomic.
3. **`decide-destination` is the naming signal.** The server name is not
   available in `download-started`. This differs from the proposal's expected
   place, not from its contract.
4. **`set_allow_overwrite(true)`** is required for the reserved `.part` file.
   Final files remain protected by the exclusive link.
5. **WebKit substitutes names.** Empty, `.` and `..` suggestions are replaced by
   the URL segment before NEXUS sees them. The `download` fallback is unit
   tested.
6. **Stale `.part` files are not swept** at startup or after a crash. They are
   never published or presented as complete.
7. **No size limit and no free-space pre-check**, by D.6.
8. **Symlink check is not atomic** against the same user (see section 10).

No product decision in D.3, D.5 or D.6 was changed.

## 12. Documentation updates

- `docs/STATUS.md`: M9 implementation entry, current test counts, next steps.
- `nexus/docs/ARCHITECTURE.md`: new "WebKit downloads" section; omissions text
  corrected (download manager, history, resume, auto-open are absent; a
  restricted download exists).
- `nexus/docs/LIFECYCLE.md`: downloads are not lifecycle events; close and
  shutdown cancel them.
- `M9_CAPABILITY_PROPOSAL.md`: section H records the implementation, the four
  deviations, the evidence and the new gate; G is marked historical.

## 13. Final Git/worktree state

- `HEAD` before and after: `263a7e8cd44f26f1ae7a1367f7ea69d518321545`.
- `git diff --cached`: empty (nothing staged).
- `git status --porcelain`: 46 entries, all pre-existing M0–M9 work plus the M9
  files; no commit, push, stash, reset or rebase was made.
- `target/` remains untracked as before.
- All existing user changes were preserved.

## 14. Gate verdict

**PASS.**

The approved contract is implemented and the required evidence is green: real
downloads save exact bytes in the application directory, names cannot escape,
collisions never overwrite, `.part` files are not presented as complete,
cancellation works on close and shutdown without blocking, failures are
reported, and lifecycle state is unchanged.

The verdict is bounded by section 11: hard-link filesystems only, no
completeness check for chunked bodies, and stale `.part` files are not swept.
Those are documented limits, not missing contract behavior.

---

## Appendix A — earlier M9 documentation phase (superseded record)

Before implementation, M9 reconciled the documentation with the M0–M8.3 work and
decided the capability gate. That phase produced the corrections listed in
`M9_CAPABILITY_PROPOSAL.md` A.2/D.10 and the probe
`download_started_fires_and_the_destination_is_accepted`. It changed only
documentation and the test file, made no capability change, and left the
BLOCKED gate in place until the owner settled D.6 and the probe passed. It is
superseded by sections 1–14 above; the probe remains in the graphical suite and
still passes.
