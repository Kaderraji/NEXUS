# NEXUS M10.6 — WebKit Download Cancellation and Temporary-File Cleanup: Execution Report

Date: 2026-12-13
Gate: **PASS: DOWNLOAD LIFECYCLE RELIABILITY VERIFIED**

The `.part` file left by a cancelled download is fixed. The cause was found
with a file-operation trace. Ten complete WebKit graphical suites passed in a
row, and two Chromium suites passed. No cancelled download published a file.

## 1. Initial Git state

Recorded before any change.

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged changes | none |
| Porcelain entries | 68 |
| Unstaged tracked changes | 25 files, 9,913 insertions, 932 deletions |
| `audit/` aggregate | `1f1dd66e6c451aa9c1820b78655cfa4c27bfa1d4d343affd983b91092fe6bf19` |
| `0.1.0-1` artifact | 977,346 bytes, SHA-256 `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` |
| `0.1.0-2` artifact | 977,456 bytes, SHA-256 `c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc` |

The download flow was read in `nexus/src/webkit.rs` (module comment at the
`Downloads` section, `DownloadTracker`, `ActiveDownload`, `publish_download`,
`Drop for WebRuntime`). The M9 behaviour list, the M10.5 execution report and
the M10.5 release candidate report were read. Both artifacts and `audit/` keep
the hashes above at the end of the phase.

The two WebKit tests that failed in the M10.5 runs were:

- `e_closing_the_window_cancels_an_in_flight_download`
  (`.part file left after close: ["report.txt.part"]`)
- `e_shutdown_cancels_an_in_flight_download`
  (`.part file left after shutdown`)

## 2. Reproduction evidence

The defect was reproduced before any change, with the existing local test
server and the existing graphical test.

| Run | Result |
|---|---|
| `e_closing...` run 2 of 6 | failed, `.part file left after close` |
| `e_closing...` run 5 of 6 | failed, `.part file left after close` |
| 4 other runs | passed |

After the failed runs the process had ended, and
`data/downloads/<app-id>/report.txt.part` was still on disk. The leftover was
therefore real, not a check that ran too early.

A file-operation trace (`strace -f -e trace=file,desc`) of a failing run showed
this order for one download:

```
[ui] openat(.../report.txt.part, O_WRONLY|O_CREAT|O_EXCL) = 51
[ui] openat(.../report.txt.part.wkdownload, O_WRONLY|O_CREAT|O_EXCL) = 25
[ui] rename(.../.goutputstream-XXXX, .../report.txt.part) = 0
[ui] unlink(.../report.txt.part) = 0                     <- our cancel path
[ui] rename(.../report.txt.part.wkdownload, .../report.txt.part) = 0  <- file back
```

The download directory contained `report.txt.part` again after we removed it,
and the test then found it.

## 3. Exact root cause

Two defects, both in the cleanup path of `DownloadTracker`.

**Defect 1 — cleanup at request time.** `cancel_all` removed the `.part` file
and then dropped the entry from `active`. WebKit keeps its own
`<destination>.wkdownload` file while the transfer is active and renames that
file onto the destination when the download ends, including when it is
cancelled. Our unlink ran before that rename, so the rename put the file back.
Because the entry had already been dropped, the later `failed` signal had no
entry to clean, and the file stayed.

**Defect 2 — repeated cancel on one download object.** `cancel_all` is called by
`WebRuntime::terminate` and again by `Drop for WebRuntime`. It sent
`Download::cancel()` twice to the same WebKit object. With WebKitGTK 2.52.6
that aborts the UI process: a new graphical test that cancelled three times
produced SIGSEGV inside `libwebkitgtk-6.0.so.4` while the main context ran
(backtrace frames in `libwebkitgtk`, called from `pump_until`). The same test
passed 12 of 12 times before the fix only because the crash is timing
dependent, and it crashed 9 of 10 times when the test was run alone.

Both defects are in cleanup, not in the download policy. No policy changed.

## 4. Lifecycle analysis

Ownership after the fix:

| Step | Owner | What happens |
|---|---|---|
| `download-started` | `DownloadTracker` | The `Download` is kept in `active` with id and an empty target. |
| `decide-destination` | `DownloadTracker` | The name is sanitised, a `.part` file is reserved with `O_EXCL`, the target is stored, `set_destination` is called. |
| transfer | WebKit | WebKit writes `<destination>.wkdownload` and moves it onto the destination when the download ends. |
| `finished` | entry removed | Length is checked, the file is published with an exclusive hard link, the `.part` file is removed, `DownloadSaved` is sent. |
| `failed` | entry removed | The `.part` file and its `.wkdownload` companion are removed, then `DownloadFailed` is sent, or nothing if the tracker is closed. |
| window close / shutdown | `Drop for WebRuntime` | `cancel_all` asks each download to cancel once, then the web process is stopped once. Entries stay owned until `finished` or `failed`. |
| cancellation completion | `failed` (or `finished`) | This callback is the completion point. It removes the partial files, because only now has WebKit let go of the path. |

`closed` is set when cancellation starts. A callback that arrives after that
point still cleans up, but sends no event to a window that is gone.

The race was in signal ordering: the unlink happened before the engine's final
rename. The correction moves the unlink to the engine's own end report, so the
order is now: engine ends, engine renames, tracker deletes, nothing remains.

Cancellation stays non-blocking. No sleep, no polling loop and no delay was
added. The GTK main thread only sends cancel requests and does file work in the
signal that reports the end.

## 5. Implementation changes

`nexus/src/webkit.rs`:

- New `remove_partial(path)`: removes the `.part` file and its
  `<path>.wkdownload` companion, and returns whether both are gone.
- New `remove_file_logged(path)`: a missing file counts as success; any other
  error is logged with `tracing::error!`. The silent `let _ =` calls are gone.
- `cancel_all` now sets `closed`, sends `cancel()` once per download and keeps
  the entries. The entries are removed by `finished` or `failed`.
- `ActiveDownload` gained `cancel_requested: Cell<bool>`, so a repeated cancel
  never reaches WebKit twice.
- `publish_download`, the abandoned-destination path, the incomplete-length path
  and the publication-error path use `remove_partial`.
- `WebRuntime` gained `terminated: Cell<bool>` and
  `terminate_web_process_once()`; `terminate` and `Drop` use it, so the web
  process is stopped at most once.
- New public `WebRuntime::cancel_downloads()`: cancels every active download
  without stopping the web process. Used by the graphical tests.
- Module and type comments now state the new order and why the file is not
  removed at request time.

`nexus/src/ui/app_window.rs`:

- A load failure whose message is `Frame load interrupted` no longer replaces
  the banner. WebKit reports that message for the navigation it cancels when a
  download starts, so it covered a `Download failed:` message with a page
  error. The lifecycle observation for the load failure is unchanged; only the
  banner is skipped.

No Chromium file was touched. No database, policy or packaging file was
touched. No package was built.

## 6. Regression test design

| Test | Scenario | Assertion |
|---|---|---|
| `e_closing_the_window_cancels_an_in_flight_download` | Window closes during a transfer that cannot finish | Close returns in under 5 s; the suite pumps up to 20 s; then the download directory is empty and the state is `Unloaded` |
| `e_shutdown_cancels_an_in_flight_download` | NEXUS shuts down during the same transfer | Same, through `close_all` |
| `e_cancellation_racing_with_completion_never_publishes_a_partial_file` | Five runs: cancel at once, and cancel after completion wins | No `.part` or `.wkdownload` is left; every published file has the exact bytes |
| `e_repeated_cancellation_is_safe` | Cancel twice, then the runtime drop cancels again | No panic, no second publication, empty directory |
| `d_a_failed_transfer_removes_its_partial_file` | Server sends half the declared body | Failure is reported as incomplete; no final file; no `.part` after cleanup |
| `d_stale_partial_files_are_never_published` | A stale `.part` file from an imagined crash | The stale file is not published and is not changed; the download takes the next free name and saves exact bytes |

Support changes in the test file:

- `any_part_file` now counts `.wkdownload` as well as `.part`, because cleanup
  is only complete when neither file is left.
- The test server has a new `/stream/<n>` route. It declares
  `600 * 4096` bytes more than it sends and keeps writing 4 KiB every 25 ms, so
  a cancellation test always has a transfer in flight. `/slow/<n>` is
  unchanged for the tests that use it.
- `NEXUS_TEST_TRACE=1` with `RUST_LOG` enables tracing in the test process.
  Without the variable the suite is as quiet as before.

The tests do not pass on the cancel request. They pass on the resulting
filesystem state, after a bounded pump. No assertion was weakened and no
timeout was increased.

## 7. Targeted test results

Run alone on the host display, after the fix.

| Test | Runs | Passed |
|---|---|---|
| `e_closing_the_window_cancels_an_in_flight_download` | 10 | 10 |
| `e_shutdown_cancels_an_in_flight_download` | 10 | 10 |
| `d_a_failed_transfer_removes_its_partial_file` | 10 | 10 |
| `e_repeated_cancellation_is_safe` | 10 | 10 |
| `e_cancellation_racing_with_completion_never_publishes_a_partial_file` | 4 runs x 5 attempts | 4 |
| All `e_`-matching tests together (close, shutdown, race, repeated, filesystem failure, symlink refusal) | 10 | 10 |

The race test produced both outcomes and both were correct:
`names=["report.txt"]` for a completed attempt, `names=[]` for a cancelled one.

Before the fixes the same tests produced: 2 failures in 6 close runs,
3 failures in 10 full runs, and 9 SIGSEGV crashes in 10 repeated-cancel runs.

## 8. Ten-run WebKit stability table

Complete graphical suite, `--ignored --test-threads=1`, final code.

| Run | Exit | Tests passed | Failed | Stray `.part` |
|---|---|---|---|---|
| 1 | 0 | 30 | 0 | 0 |
| 2 | 0 | 30 | 0 | 0 |
| 3 | 0 | 30 | 0 | 0 |
| 4 | 0 | 30 | 0 | 0 |
| 5 | 0 | 30 | 0 | 0 |
| 6 | 0 | 30 | 0 | 0 |
| 7 | 0 | 30 | 0 | 0 |
| 8 | 0 | 30 | 0 | 0 |
| 9 | 0 | 30 | 0 | 0 |
| 10 | 0 | 30 | 0 | 0 |

Ten consecutive runs, thirty tests each, no failure. Every cancellation test
also asserted an empty download directory after cleanup.

Recorded, not hidden: an earlier series of ten runs was made before the
`/stream` route and the banner change. Runs 1 to 3 and 7 to 8 passed; runs 4 to
6 failed `e_shutdown...` with `the slow download did not write a .part file`;
run 9 ended after 13 tests with a GTK critical message on
`deleting_an_application...`; run 10 could not initialise GTK at all and every
test failed. Run 10's log shows `Failed to initialize GTK`, and a single test
right afterwards passed, so the display was healthy again: those two runs are a
display/environment fault, not a download fault. The three `e_shutdown`
failures came from a real test-design gap, described next.

Why `e_shutdown` failed then: the download of the 27-byte `/slow` body can be
completed by WebKit in the same batch that converts the response into a
download, before the test's pump observes a `.part` file. The trace-enabled log
shows `download destination chosen` and `download saved` 2 ms apart, with the
navigation already interrupted. The test then saw a published `report.txt` and
no `.part`. The `/stream` route removes this gap: its body is declared larger
than the bytes it sends, so the transfer stays in flight.

## 9. Chromium regression results

Full `chromium_graphical` suite, `--ignored --test-threads=1`, two runs:

| Run | Result |
|---|---|
| 1 | all tests passed |
| 2 | all tests passed |

Chromium source was not changed. Its tests create their own browser processes,
and the suite kills stray processes whose command line names its temp path; the
runs were started from a script so that shell command line was not matched.

## 10. Existing M9 behaviour regression

All checks below pass in the final ten-run series.

| M9 behaviour | Covered by |
|---|---|
| Controlled WebKit downloads only | `download_started_fires_and_the_destination_is_accepted` |
| Filename sanitising, path components, control characters, empty name, length limit | `b_sanitised_filenames_stay_inside_the_application_directory` |
| Collision suffixes, exclusive creation, no overwrite | `c_collisions_never_overwrite_and_concurrent_names_stay_distinct` |
| Successful publication, exact bytes, no `.part` left | `a_successful_download_saves_exact_bytes_in_the_application_directory` |
| Incomplete response rejection, failure cleanup | `d_a_failed_transfer_removes_its_partial_file` |
| Crash leftovers are never published | `d_stale_partial_files_are_never_published` |
| Per-application directory isolation | `g_applications_download_into_separate_directories` |
| Filesystem failure is reported, lifecycle unchanged | `f_a_filesystem_failure_is_reported_and_changes_no_lifecycle_state` |
| Symlinked download directory is refused | `f_a_symlinked_application_download_directory_is_refused` |
| Window-close cancellation | `e_closing_the_window_cancels_an_in_flight_download` |
| Shutdown cancellation | `e_shutdown_cancels_an_in_flight_download` |
| Response without disposition is downloaded, displayable response is not | `h_a_top_level_response_without_a_disposition_is_downloaded`, `h_a_displayable_response_still_loads_and_downloads_nothing` |
| Chromium unchanged | no diff in Chromium files; two full Chromium suites pass |

Regression commands:

| Command | Result |
|---|---|
| `cargo check --locked --all-targets` | pass |
| `cargo build --locked` | pass |
| `cargo test --locked` | pass, 230 tests, 0 failed |
| `cargo test --release --locked` | pass, 229 tests, 0 failed |
| `make check` (repo root) | exit 0; `fmt: SKIPPED`, `clippy: SKIPPED`, lint OK |
| `cargo fmt --check` | **could not run**: `error: no such command: fmt`; `rustfmt` is not installed on this host |

## 11. Remaining limitations

- The interrupted-load banner is recognised by its text
  (`Frame load interrupted`). The text is stable in WebKitGTK 2.52.6 but it is
  not an error code.
- `remove_partial` also removes `<destination>.wkdownload`. That file name is a
  WebKit implementation detail. If WebKit changes it, a leftover file can come
  back and only the tests would notice.
- A hard crash of the NEXUS process or of the web process still leaves
  `.part` and `.wkdownload` files. They are never published, and the next
  download takes a free name. This phase does not add a startup sweep.
- `WebRuntime::terminate()` is now safe to call more than once, but no passing
  test exercises it directly: the repeated-cancellation test uses the new
  `cancel_downloads()`. Terminating the web process during a transfer is
  covered only through `Drop`.
- The WebKit suite needs a real display. It runs on the host display `:0`;
  containers were not used in this phase.
- `cargo fmt --check` could not be run because `rustfmt` is not installed.
  No formatting change was made, so no formatting debt was added or cleaned.

## 12. Final Git state

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged changes | none |
| Porcelain entries | 70 (68 before the phase, plus the two new reports) |
| `audit/` aggregate | `1f1dd66e6c451aa9c1820b78655cfa4c27bfa1d4d343affd983b91092fe6bf19` (unchanged) |
| `0.1.0-1` SHA-256 | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` (unchanged) |
| `0.1.0-2` SHA-256 | `c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc` (unchanged) |
| Changed files | `nexus/src/webkit.rs` (SHA-256 `c434a48c...`), `nexus/src/ui/app_window.rs` (`bb91d024...`), `nexus/tests/webkit_graphical.rs` (`a5681cac...`) |

Nothing was staged, committed, pushed, stashed, reset or rebased. No package
was rebuilt. No file outside the three sources and the two reports was changed.
