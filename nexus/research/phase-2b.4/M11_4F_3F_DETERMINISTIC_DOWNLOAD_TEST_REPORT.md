# NEXUS M11.4F.3F: Deterministic WebKit Download Test

Date: 2026-12-15
Scope: test-side correction of
`g_applications_download_into_separate_directories` in
`nexus/tests/webkit_graphical.rs`, validation and controlled fault injection.
No production download code, timeout, workflow, skip or quarantine was changed.
No commit, push, hosted CI run, merge, tag or publication was made at this gate.
Later status: the test change was committed in `31f9554`; hosted verification
is recorded in `M11_4F_3H_HOSTED_VERIFICATION_REPORT.md` (run `49506076958`).

## 1. Root cause

The original test started application B's `/slow/0` download and then waited
for `any_part_file(&directory_b)`, which polls for a transient `.part` or
`.wkdownload` file.

- `DownloadTracker::decide` creates the exclusive `.part` file in the
  `decide-destination` callback.
- `DownloadTracker::finished` publishes the final file and removes the `.part`
  file and its `.wkdownload` companion during publication.
- In the M11.4F.3E failed fixture, the `.part` window was at most about 3 ms.
  In the traced passing run it was about 7.2 ms.
- `pump_until` checks its predicate after draining GLib main-context events and
  sleeps 5 ms between checks. A window of 3–7 ms can fall between checks, or
  both callbacks can run in one drain before the predicate is evaluated.

The product download completed correctly in the correct directory with the
expected bytes; the test missed the transient filesystem state and timed out.

## 2. Part A: synchronization inspection

### Available events and state

- `WebEvent::DownloadSaved { file_name, directory }`
  (`nexus/src/webkit.rs` lines 132–135) is emitted after `publish_download`
  succeeds, from `DownloadTracker::finished` (lines 742–745).
- `WebEvent::DownloadFailed { message }` is emitted for failure and refusal.
- Each test runtime has its own `Events` sink (`open_runtime`,
  `nexus/tests/webkit_graphical.rs` lines 446–485). Events are appended to
  `Events::seen` (`RefCell<Vec<WebEvent>>`) and are never removed, so a wait
  on the stored event vector cannot miss an event that arrived before the
  predicate was evaluated.
- `DownloadSaved` carries the final `file_name` and the runtime's download
  `directory`, which gives direct per-application destination correlation.
- There is no `DownloadStarted` event. Waiting only for `DownloadSaved` before
  closing application A would prove completion after closing A, but would no
  longer close A while B's download is in flight.

### Options evaluated

1. **Durable `DownloadSaved`/`DownloadFailed` event**
   - Cannot be missed and identifies the application through its own event sink
     and its saved directory.
   - It arrives only at completion, so it must be combined with a way to know
     that B's download is still in flight when A is closed.
2. **Hold the HTTP response open**
   - A controlled test server can keep B's response open, give the test a
     durable "request started" signal, and release the response only after A is
     closed.
   - This preserves the in-flight cancellation check without observing a
     transient `.part` file.

### Chosen design

Use both mechanisms together:

- Add a test-only `HeldDownload` fixture (`nexus/tests/webkit_graphical.rs`
  lines 204–306). It sends the response headers and first half of the
  attachment body, sets a sticky `AtomicBool` `started` flag, and waits on a
  `Condvar` until the test calls `release`. It then sends the second half.
- In the test, wait for the durable `started` flag. Assert that B has not yet
  produced `DownloadSaved`. Close runtime A, release the held response, then
  wait for a durable `DownloadSaved` or `DownloadFailed` in B's event sink.
- The correctness mechanism is the explicit server-side handshake and sticky
  event state, not a timing sleep or a polling interval for a transient file.
- The existing timeouts remain in place only as safety bounds. No timeout was
  increased.

## 3. Changes to the test

File changed: `nexus/tests/webkit_graphical.rs` only
(`181 insertions(+), 13 deletions(-)`).

- Added `HeldDownload` and `respond_held_attachment` test fixtures.
- Added `saved_directories` helper to read the directory from each
  `DownloadSaved` event.
- Updated `g_applications_download_into_separate_directories`:
  - Waits for A's durable success/failure event and rejects A failure.
  - Uses `HeldDownload` for B and waits for the durable started signal.
  - Closes A while B's response is still held open, then releases B.
  - Waits for B's durable success/failure event and rejects B failure.
  - Asserts A and B saved into distinct application directories, each ending
    in its own application ID.
  - Asserts each `DownloadSaved` event reports the matching application
    directory.
  - Asserts each final `report.txt` has the exact 27 expected bytes.
  - Asserts no `.part` or `.wkdownload` file remains and no unexpected file
    exists in either directory.

The original test intent remains: both applications download independently,
each saves into its own directory, closing A does not cancel B, both final
files are correct, and no temporary artifacts remain.

No production file was modified. The pre-existing uncommitted
`.github/workflows/ci.yml` change from M11.4F.3D was not touched by this work.
At this gate neither the test nor the workflow was committed; both were later
committed together in `31f9554`.

## 4. Part C: regression validation

### Targeted test

Command used the exact test binary and exact test name:

```text
target/debug/deps/webkit_graphical-fb8c7143544b74cc \
  --ignored --test-threads=1 --exact \
  g_applications_download_into_separate_directories
```

Run 10 times under Xvfb with `DISPLAY=:99`,
`WEBKIT_DISABLE_DMABUF_RENDERER=1` and
`DBUS_SESSION_BUS_ADDRESS` unset.

Result: 10/10 passed. Every run had exit status 0 and printed
`1 test(s) passed`. Repeated directory isolation lines were printed by each
run.

### Full graphical suite

Exact invocation, run through the unmodified workflow step body on the real
extracted Xvfb:

```text
cargo test --locked --test webkit_graphical -- --ignored --test-threads=1
```

Final validation on the restored source passed twice:

| Run | Exit status | Result | Suite time | Wall time | Xvfb cleanup |
| --- | --- | --- | --- | --- | --- |
| 1 | 0 | 37 of 37 passed | 48 s | 57 s | `REAL no Xvfb process left` |
| 2 | 0 | 37 of 37 passed | 46 s | 54 s | `REAL no Xvfb process left` |

Both runs printed the real Xvfb executable identity and had no skipped or
failed tests.

### Process cleanup

- Each full-suite run printed `REAL no Xvfb process left`.
- A final process check found no `Xvfb`, `WebKitWebProcess`,
  `WebKitNetworkProcess` or `webkit_graphical` process.
- The targeted runner stopped its Xvfb in its exit trap.
- No test process survived a passing or failing fault-injection run.

## 5. Part D: regression sensitivity

Controlled temporary fault injections were applied to the test file and
reverted after each run. No production code was modified. Each fault was run
with the same targeted test invocation. The final test file was then compared
with the saved pre-injection copy and matched exactly.

| Injected fault | Observed result | Evidence |
| --- | --- | --- |
| Missing download completion: held response closed without the second half | Exit 1; test failed | Panic at `application B's download failed`; `DownloadFailed` was recorded instead of `DownloadSaved` |
| Wrong application destination: B runtime given A's download directory | Exit 1; test failed | B's file became `report (1).txt` because A's directory already held `report.txt`; the saved-name assertion failed (`left: ["report (1).txt"]`, `right: ["report.txt"]`) |
| Incorrect final contents: B response body changed to payload 1 | Exit 1; test failed | Exact byte comparison failed; left payload ended in `49` (`'1'`), right expected ended in `48` (`'0'`) |
| Missing final file: B's published `report.txt` removed before verification | Exit 1; test failed | `fs::read(...).unwrap()` failed with `No such file or directory` |
| Leftover temporary artifact: `report.txt.part` left in B's directory | Exit 1; test failed | `a temporary download artifact remains ... ["report.txt", "report.txt.part"]` |

The target test therefore still detects failed completion, wrong destination
or attribution, wrong bytes, missing output and leftover temporary files.

## 6. Remaining limitations

- The wait loops still use the test harness's `pump_until` helper. The helper
  checks sticky in-memory state or durable event vectors, not transient
  filesystem files, so a signal cannot be missed between checks.
- `HeldDownload` uses a 30 s safety timeout while waiting for release, and the
  test keeps its existing 30 s completion bound as a safety bound. Neither is
  the correctness mechanism; the normal path uses the explicit release signal.
- The fault-injection runs were test-side simulations, not production faults.
  Temporary edits were fully reverted, and final validation ran on the restored
  code.
- This change is limited to `g_applications_download_into_separate_directories`.
  Other graphical tests that wait on `any_part_file` were not changed.
- At this gate validation was local only. No hosted CI run, commit, push,
  merge, tag or publication was performed here. Hosted verification is recorded
  in M11.4F.3H: run `49506076958` on commit `31f9554` passed 37 of 37 tests.

## 7. Evidence files

- `/tmp/f3f/targeted_1.log` through `targeted_10.log` — 10 targeted passes.
- `/tmp/f3f/full_final_1.log`, `full_final_2.log` — final full-suite passes.
- `/tmp/f3f/fault_missing_completion.log` through
  `fault_leftover_artifact.log` — fault-injection failures.
- `/tmp/f3f/webkit_graphical.rs.final` — pre-injection copy used for the
  equality check after fault runs.
