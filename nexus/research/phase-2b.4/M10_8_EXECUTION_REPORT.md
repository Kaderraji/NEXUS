# NEXUS M10.8 — Download Navigation Outcome and Dashboard State: Execution Report

Date: 2026-12-13
Gate: **PASS: DOWNLOAD OUTCOME CONSISTENCY VERIFIED**

An application whose start address returns a downloadable response no longer ends
in `Error`. The download that replaced its navigation now reports the launch
outcome. A genuine navigation failure still ends in `Error`, and a failed or
cancelled transfer is never reported as a success.

## 1. Initial Git state

Recorded before any change.

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged changes | none |
| Porcelain entries | 72 |
| Tracked files with unstaged changes | 25 |
| Untracked entries | 47, including `audit/`, `nexus/data/`, `nexus/packaging/` and the phase reports |
| `audit/` aggregate (`sha256sum audit/* \| sha256sum`) | `1f1dd66e6c451aa9c1820b78655cfa4c27bfa1d4d343affd983b91092fe6bf19` |

### 1.1 Historical package artifacts

Opened read-only before and after the phase. None was built, modified or moved.

| Artifact | Size | SHA-256 (start = end) |
|---|---|---|
| `nexus/target/deb/nexus-desktop_0.1.0-1_amd64.deb` | 977,346 | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` |
| `nexus/target/deb/nexus-desktop_0.1.0-2_amd64.deb` | 977,456 | `c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc` |
| `nexus/target/deb/nexus-desktop_0.1.0-3_amd64.deb` | 975,636 | `aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062` |

Nothing was staged, committed, pushed, stashed, reset or rebased. `audit/` was
not read beyond its aggregate and was not modified.

## 2. Existing behaviour reproduction

The M10.7 finding was one sentence in the release report: an application whose
start address is a download shows `Error`. It was reproduced here as a window
test before any source change (a temporary throw-away test, now removed), with
the server route `/attachment/0` (a `200` with `Content-Disposition: attachment`
and a body of `report.txt`).

Result before the change:

```
PROBE launch state=Error history=["launching", "error"]
PROBE after download state=Error files=["report.txt.part", "report.txt.part.wkdownload"]
                       banner=("The page could not be loaded", hidden)
```

The download still completed and the file was published, so the state was false.

## 3. Exact root cause

The WebKit adapter sent one observation for the interrupted navigation and none
for the download that caused the interruption.

The coordinator has no `Launching + LoadFailed` exception:

`nexus/src/core/coordinator.rs`, `decide_observed`, `Launching | Recovering`:

```rust
Observation::LoadFailed { .. } => {
    recorded(vec![step(AppState::Error, "the page failed to load")])
}
```

The `Active` arm records nothing for a load failure, which is why the defect
showed only for applications that never reached a page: the launch state was
still `Launching` when the interruption arrived.

`nexus/src/ui/app_window.rs` sent the observation for every load failure. Since
M10.6 it only hid the banner for the message `Frame load interrupted`; the
lifecycle decision still ran and still recorded `Error`.

`WebEvent::DownloadSaved` and `WebEvent::DownloadFailed` changed the banner and
nothing else, so nothing could turn the launch into a completed one.

## 4. Event-ordering evidence

Same test, logging at `INFO`, one run, milliseconds as printed:

| Time | Producer | Event |
|---|---|---|
| 16.418374 | registry | plan committed, `install → launching` |
| 16.497480 | webkit | runtime started |
| 16.753244 | webkit | `response downloaded` — the response policy called `decision.download()` |
| 16.756709 | webkit | `web load failed ... Frame load interrupted` |
| 16.756987 | registry | plan committed, `launching → error` |
| 16.757624 | webkit | `download destination chosen` |
| 16.789254 | webkit | `download saved path=.../report.txt` |

Facts that follow from the order:

- The interruption follows the policy decision by about 3.5 ms. At that moment
  the runtime already knows it converted this navigation into a download.
- The `WebKitDownload` object did not exist yet when the failure was reported
  (`download started` came 0.9 ms later). A test for "is a download active" at
  that instant would answer no, so the decision cannot be made that way.
- The saved file arrives about 33 ms after the interruption. The outcome is only
  known then, which is why the launch must be settled by the download.

Other questions from the specification:

| Question | Answer |
|---|---|
| Does WebKit emit the failure before download completion? | Yes, always, by 30 ms or more. |
| Can a download be associated with the originating runtime? | Yes. The policy handler, the download tracker and the load-failure handler are built in the same `build_view`, and every event is delivered through the runtime's own callback, which already checks the generation and the token. |
| Does the load-failure handler change the state directly? | No. It sends `Observation::LoadFailed` to `coordinator::decide`; only the decision table writes state. |
| Does the dashboard derive `Error` from a separate failure record? | No. The dashboard reads the persisted lifecycle state; there is one record per application. |
| Can a genuine failure race with download completion? | Not for one navigation: a navigation either loads or is downloaded. Two separate operations (page loaded, then a user download) can both fail without interacting, and the `Active` arm ignores both. |
| Can existing tokens distinguish stale signals? | Yes. `RuntimeToken { app_id, generation }` plus the token check in `Coordinator::observe` and `accept_for` already refuse a retired or replaced runtime. |

## 5. Product semantics decision

| Outcome | State after this phase | Recorded reason |
|---|---|---|
| Successful direct download | `Active` | `the launch saved a download` |
| Genuine navigation failure | `Error` | `the page failed to load` |
| Failed direct download | `Error` | `the launch download failed` |
| Cancelled direct download (window closed) | `Error` | `the window closed before the launch completed` |
| Ordinary page navigation | `Active` | `the page finished loading` |
| Runtime crash | unchanged (`Error` through `RuntimeEnded`) | unchanged |

No new lifecycle state was added. The existing `Launching → Active` and
`Launching → Error` edges express every case, and the table records the reason,
so the operator can tell a download outcome from a page failure.

The download is never trusted because it started. Only `DownloadSaved` — which
the tracker emits after the file is published at its final name — counts as
success. `DownloadFailed` counts as failure. A cancelled transfer emits neither,
because the window's close ends the runtime first.

## 6. Implementation changes

Three files. No dependency, no schema change, no packaging change, no new state.

### 6.1 `nexus/src/core/coordinator.rs`

New WebKit-only observation (line 151):

```rust
DownloadOutcome { saved: bool },
```

`observation_is_supported` lists it for `Engine::WebKit` only, so Chromium code
paths cannot produce it and the existing wrong-engine test refuses it.

`decide_observed`, `Launching | Recovering` (line 823):

```rust
Observation::DownloadOutcome { saved } => {
    if *saved {
        recorded(vec![step(AppState::Active, "the launch saved a download")])
    } else {
        recorded(vec![step(AppState::Error, "the launch download failed")])
    }
}
```

The `Active` and `Idle` arms record nothing for it (lines 876 and 903): a
download result never restates the state of a running runtime. The terminal
states already record nothing. `Launching + LoadFailed` is unchanged.

### 6.2 `nexus/src/webkit.rs`

`WebEvent::LoadFailed` carries one new field:

```rust
LoadFailed {
    url: String,
    message: String,
    interrupted_by_download: bool,
},
```

`build_view` holds `let download_took_over = Rc::new(Cell::new(false));`
(line 968). The response policy sets it in the same handler that calls
`decision.download()` (line 1075). `connect_load_failed` reads and clears it with
`replace(false)` (line 1004) and logs the flag with the failure.

No sleep, no timer, no polling. The flag is a local fact of one navigation on
one view, and it is consumed by the first load failure.

### 6.3 `nexus/src/ui/app_window.rs`

Load failure (line 511):

```rust
if interrupted_by_download {
    tracing::info!(..., "the load was interrupted by a download; the download reports the outcome");
    return;
}
```

The spinner is still stopped, and the M10.6 banner rule still keeps the
`Frame load interrupted` text out of the banner. The observation is not sent, so
the decision table cannot record a page failure for a download.

`DownloadSaved` and `DownloadFailed` keep their banner behaviour and now also
call the existing `observe` helper with `Observation::DownloadOutcome { saved }`.
Nothing else changed in that adapter.

The association with the right runtime needs no new code: the policy handler and
the load-failure handler are built per view, and `handle_event` runs only when
its generation and token pass `callback_is_current`. `observe` repeats the token
check inside the coordinator.

## 7. Regression test design

Seven new tests in `nexus/tests/webkit_graphical.rs`, section I. Each one uses a
real `adw::ApplicationWindow` from `build_window`, the real coordinator and the
real SQLite registry, and asserts both the persisted lifecycle record (state and
the stored reason) and, where a user would see it, the banner widget. All waits
are `pump_until` with a bounded timeout; no test sleeps and no timeout was
raised.

| # | Test | Asserts |
|---|---|---|
| 1 | `i_a_successful_direct_download_does_not_create_an_error_state` | exact bytes of `report.txt`; no `.part`/`.wkdownload`; final state `Active`; no `error` step anywhere in the history; the reason contains `saved a download`; the banner is revealed and says `Saved report.txt ...` |
| 2 | `i_a_genuine_navigation_failure_is_still_reported` | `http://nexus.invalid/` gives state `Error` with reason `the page failed to load`; no download directory exists |
| 3 | `i_a_failed_direct_download_is_not_a_successful_launch` | `/broken/0` gives state `Error` with reason `the launch download failed`; no `active` step; no file published; no partial file left; banner says `Download failed:` |
| 4 | `i_a_cancelled_direct_download_is_not_a_success` | `/stream/0` reaches a partial file; closing the window leaves no file and no partial file; no `active` step; state is not `Active` |
| 5 | `i_ordinary_page_navigation_keeps_the_existing_lifecycle` | state `Active`, history `launching, active`, reason `the page finished loading`, no download directory |
| 6 | `i_a_stale_download_outcome_cannot_change_a_newer_launch` | first launch completes a download (generation 1), the window closes and reopens (generation 2); a `DownloadOutcome { saved: false }` sent with the old token is refused and the state and history are unchanged |
| 7 | `i_a_completion_racing_a_cancellation_is_deterministic` | three attempts; window closed as soon as the transfer starts; each attempt leaves either no file or the exact bytes only, never a partial file; a published file never has an `error` step and a cancelled one never has an `active` step |

The observer registry grew from 32 to 39 entries: 37 run in the suite and two are
the existing child-process tests.

## 8. Persisted lifecycle-state results

Reasons as stored in the `lifecycle_events` table, read back through the
registry after each test.

```
1 success   [("launching","open requested"), ("active","the launch saved a download")]
2 genuine   [("launching","open requested"), ("error","the page failed to load")]
3 failed    [("launching","open requested"), ("error","the launch download failed")]
4 cancelled [("launching","open requested"), ("error","the window closed before the launch completed")]
5 page      [("launching","open requested"), ("active","the page finished loading")]
6 stale     refused: generation 1 -> 2, state and history unchanged
7 race      attempt 0,1,2: no file left, state not Active; a published file keeps no error step
```

Scenario 4 is the one case where the state is `Error` for a cancelled transfer.
It is the pre-existing rule for a window closed during a launch, not a
navigation failure, and it records its own reason. See §14.

## 9. Dashboard-visible results

The dashboard renders the lifecycle state of §8; it holds no separate error
record. The same tests assert the window-visible part directly:

- Success: banner revealed, title `Saved report.txt to <download directory>`; the
  state the dashboard reads is `Active`.
- Failed download: banner revealed, title starts with `Download failed:`; state
  `Error` with the download reason.
- Interrupted load: no `The page could not be loaded` banner is revealed, and the
  lifecycle gets no `page failed to load` step.
- Genuine failure: the existing page-failure path is unchanged.

I did not capture a desktop screenshot in this phase. The fixed behaviour is in
the working tree and not in `0.1.0-3`, and building a new package is out of scope
for M10.8. The state and banner assertions above are from the real GTK window
tree, not from a mock.

## 10. M9/M10.6 regression results

The download contract tests are unchanged and pass in every one of the ten runs:

| Contract item | Test |
|---|---|
| Filename sanitisation, control characters, empty name, length, path components | `b_sanitised_filenames_stay_inside_the_application_directory` |
| Collisions, exclusive creation, no overwrite | `c_collisions_never_overwrite_and_concurrent_names_stay_distinct` |
| Successful completion publication | `a_successful_download_saves_exact_bytes_in_the_application_directory` |
| Incomplete response rejection and `.part` cleanup | `d_a_failed_transfer_removes_its_partial_file` |
| Stale partial files are never published | `d_stale_partial_files_are_never_published` |
| Window-close cancellation | `e_closing_the_window_cancels_an_in_flight_download` |
| Orderly shutdown cancellation | `e_shutdown_cancels_an_in_flight_download` |
| Cancellation/completion race | `e_cancellation_racing_with_completion_never_publishes_a_partial_file` |
| Repeated cancellation | `e_repeated_cancellation_is_safe` |
| Banner on save and on failure | `download_started_fires_and_the_destination_is_accepted`, `f_*` |
| Per-application directory isolation | `g_applications_download_into_separate_directories` |
| `.wkdownload` and `.part` removal | checked by every `any_part_file` assertion |

No stray `.part` or `.wkdownload` file remained after any run (`stray_part=0` in
all ten).

## 11. Ten-run WebKit stability table

`cargo test --locked --test webkit_graphical -- --ignored --test-threads=1 --nocapture`,
`DISPLAY=:0`, each run after removing `/tmp/nexus-2b2-*`.

| Run | Exit | Result | Stray partial files |
|---|---|---|---|
| 1 | 0 | 37 test(s) passed | 0 |
| 2 | 0 | 37 test(s) passed | 0 |
| 3 | 0 | 37 test(s) passed | 0 |
| 4 | 0 | 37 test(s) passed | 0 |
| 5 | 0 | 37 test(s) passed | 0 |
| 6 | 0 | 37 test(s) passed | 0 |
| 7 | 0 | 37 test(s) passed | 0 |
| 8 | 0 | 37 test(s) passed | 0 |
| 9 | 0 | 37 test(s) passed | 0 |
| 10 | 0 | 37 test(s) passed | 0 |

Logs: `/tmp/m108/logs/webkit-<n>.log`, summary in
`/tmp/m108/logs/stability.txt`.

## 12. Chromium regression results

| Run | Exit | Result |
|---|---|---|
| 1 | 0 | `chromium_graphical: all tests passed` |
| 2 | 0 | `chromium_graphical: all tests passed` |

Chromium code was not touched. `Observation::DownloadOutcome` is refused for
`Engine::Chromium` by `observation_is_supported`, which the coordinator unit test
`decide_observed_is_total_for_wrong_engine_observations` checks for every state.

## 13. Build and test results

| Command | Result |
|---|---|
| `cargo check --locked --all-targets` | exit 0 |
| `cargo build --locked` | exit 0 |
| `cargo test --locked` | exit 0, 230 tests passed |
| `cargo test --release --locked` | exit 0, 229 tests passed |
| `make check` | exit 0; `fmt: SKIPPED (rustfmt is not installed)`, `clippy: SKIPPED (clippy is not installed)`, `lint: python and bash syntax OK` |
| `cargo fmt --check` | **not run**: rustfmt is not installed on this host |
| Targeted WebKit graphical tests | `i_` selection: 7 passed |
| WebKit graphical suite | see §11 |
| Chromium graphical suite | see §12 |

The release run has one test fewer than the debug run; the difference is the
debug-only measurement test (`measure_runtime_memory_and_launch_cost`) that the
suite skips in release. It is the same difference M10.7 recorded (230/229).

Nothing is claimed about formatting or lints. No unrelated formatting or lint
debt was cleaned.

## 14. Remaining limitations

1. **Cancelled direct download ends in `Error`.** Closing the window while the
   download is still running retires the runtime before the download reports
   anything, so the launch takes the existing `WindowClosed → Error` edge with the
   reason `the window closed before the launch completed`. The state is not a
   success and not a page failure; the reason says what happened, but the state
   alone cannot tell cancellation from a closed window on any other launch. A
   separate state or a post-close observation would be a lifecycle change, which
   this phase forbids.
2. **Only policy-started downloads flag the interruption.** The flag is set where
   this runtime calls `decision.download()`. A download that WebKit starts on its
   own from a link click leaves the flag clear, but the application is `Active` by
   then, and the `Active` arm ignores a load failure, so the state is the same. The
   case cannot arise during a launch: a launch navigation with a downloadable
   response goes through the response policy, as the trace in §4 shows.
3. **The failure is only visible while `Launching`.** A download that fails after
   a page loaded changes the banner and nothing else. That is deliberate and
   unchanged from M9/M10.6.
4. **No screenshot.** See §9.
5. **rustfmt and clippy are absent** on this host.

## 15. Final Git state

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (unchanged) |
| Staged changes | none |
| Porcelain entries | 74 (72 at the start, plus the two new reports) |
| Tracked files with unstaged changes | 25 (`nexus/src/core/coordinator.rs`, `nexus/src/webkit.rs`, `nexus/src/ui/app_window.rs` and `nexus/tests/webkit_graphical.rs` carry the M10.8 work) |
| `audit/` aggregate | `1f1dd66e6c451aa9c1820b78655cfa4c27bfa1d4d343affd983b91092fe6bf19` (unchanged) |
| `0.1.0-3` artifact | 975,636 bytes, `aed13743…6f2062` (unchanged) |

Nothing was staged, committed or pushed. No package was built or modified. No
other phase was started.
