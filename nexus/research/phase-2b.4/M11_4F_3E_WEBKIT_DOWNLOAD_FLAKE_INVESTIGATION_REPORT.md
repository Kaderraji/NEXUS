# NEXUS M11.4F.3E: WebKit Download Test Flake Investigation

Date: 2026-12-15
Scope: read-only investigation of the single failed local WebKit graphical run
from M11.4F.3D validation, plus controlled local diagnostics and repeat runs.
No source, test or workflow file was modified. No commit was made at this gate.
Later status: the recommended test-side correction was implemented in
M11.4F.3F, committed as `31f9554`, and verified in hosted run `49506076958`
(M11.4F.3H).

## 1. Original failure

The failure came from local M11.4F.3D validation run 1, on 2026-12-14 at
22:53–22:54 UTC. The command was the unmodified workflow step body with the
exact suite invocation:

```text
cargo test --locked --test webkit_graphical -- --ignored --test-threads=1
```

Result (log `/tmp/f3d/real1.log`):

- 36 tests passed, 1 test `FAILED`; summary `1 test(s) failed`; exit status 1.
- Failed test: `g_applications_download_into_separate_directories`.
- Exact failure point:

```text
thread 'main' (4081346) panicked at tests/webkit_graphical.rs:2920:5:
assertion failed: pump_until(Duration::from_secs(20), || any_part_file(&directory_b))
```

This was the wait at lines 2920–2922, after
`runtime_b.load(&server.url("/slow/0")).unwrap()` at line 2918 and before
`drop(runtime_a)` at line 2923. The test waits up to 20 s for any `.part` or
`.wkdownload` file in application B's download directory. Assertion line 2912
had already passed: application A's `/attachment/0` download had completed.

The original failure is a failure. It is not counted as a pass.

## 2. Part A: Reconstruction of the failure

### 2.1 What creates the expected `.part` file

- Each application has its own download directory:
  `<data>/downloads/<app-id>/` (`src/config/settings.rs`, `app_downloads_dir`).
- `open_runtime` passes that directory to `WebRuntime::open`; the runtime builds
  a `DownloadTracker` (`src/webkit.rs` lines 563–585).
- When a download starts, `download-started` calls `DownloadTracker::start`,
  which connects `finished`, `failed` and `decide-destination`.
- The `.part` file is created in the `decide-destination` callback
  (`DownloadTracker::decide`, lines 647–686):
  `prepare_download_directory` creates the app download directory, then
  `reserve_download` (lines 459–486) creates an exclusive
  `<name>.part` file and calls `download.set_destination(<name>.part)`.
- On `finished`, `publish_download` (lines 500–528) hard-links the `.part` file
  to the final name and removes the `.part` file (and its `.wkdownload`
  companion). `DownloadSaved` is emitted after publication.

Thus the `.part` file exists only from the `decide-destination` callback until
the `finished` callback removes it during publication.

### 2.2 What happened in the failed run

The failed test panicked before `fs::remove_dir_all(&home.dir)`, so its fixture
directory survived and was inspected directly. It contains two applications,
matching `first` = `aa95aa4c-a6e0-4736-a830-b41cdf30e702` and `second` =
`a4485e8e-b36c-479b-8387-070e5c022c1d` (confirmed through the profile
`owner.json` files and download directory names).

```text
fixture: /tmp/nexus-2b2-download-isolation-2d53e9aa-6cb1-4b04-9fc6-187a80a61197
home dir created:                 22:53:41.358867724
app A dir created / report.txt:   22:53:42.182877450 / 22:53:42.183675764
app B dir created:                22:53:43.749895946
app B report.txt created:         22:53:43.750895958
app B dir mtime (part removed):   22:53:43.752895982
failing home DB closed/unwound:   22:54:02.194113725
```

Both directories contain exactly one `report.txt`, each 27 bytes, with the
expected bytes `nexus attachment payload 0\n`. No `.part` or `.wkdownload`
file remains. Application B's `report.txt` was published at
22:53:43.750895958.

Key facts:

- The test's second wait began after application A's save at 22:53:42.183. The
  20 s deadline therefore expired around 22:54:02.19, matching the home DB
  timestamp when the panicking test unwound.
- Application B's `/slow/0` directory was not created until
  22:53:43.749895946, about 1.57 s after the wait began. The server for
  `/slow/0` sends half the body, sleeps 1.5 s, then sends the rest
  (`respond_attachment`, `tests/webkit_graphical.rs` lines 331–360).
- The `.part` file could exist only between directory/part creation at
  22:53:43.7499 and completion/removal by 22:53:43.7529: a window of at most
  about 3 ms. The final file was created 1.0 ms after the directory was created.
- `pump_until` checks the predicate after draining ready GLib main-context
  events, then sleeps 5 ms between checks (`pump_until`, lines 364–376). A
  `.part` window of at most about 3 ms can fall entirely between two predicate
  checks, or both callbacks can run in one context drain before the predicate
  is evaluated.

### 2.3 Answers to the Part A questions

- **Was the download initiated?** Yes. The test called
  `runtime_b.load("/slow/0")`; application B's download directory and final
  `report.txt` were created, with the exact expected 27 bytes.
- **Was a download signal or callback observed?** The failed run did not log
  events, so no direct callback list exists. The filesystem proof (exclusive
  `.part` reservation followed by publication into the final file) shows that
  `decide-destination` and `finished` both ran. The test only prints its
  `DOWNLOAD isolation` line after its assertions, which it did not reach.
- **Was the file absent, delayed, renamed or cleaned up?** It was not absent
  from the product's point of view: it was created, renamed/published to
  `report.txt`, and the `.part` was cleaned up normally. It was absent only at
  the test's polling instants.
- **Did the test wait for file creation or a later state?** It timed out
  waiting for the initial `.part` file creation check at line 2920, before the
  later wait for `saved_files(&events_b)` and before the isolation assertions.
- **Could another test or process have interfered?** No. The harness runs tests
  serially on one thread (`--test-threads=1`), and this test had its own Home,
  server and UUIDs. The only other runtime in the test was runtime A, whose
  download had already finished at 22:53:42.183. No leftover processes were
  found after the suite; Xvfb does not write to the fixture.
- **CPU, memory, process and I/O evidence available from the failed run:**
  `real1.log` contains no CPU or memory samples. The earlier note that run 1
  took 345 s because the machine was "heavily loaded" was incorrect: that
  345 s includes the 4 m 36 s compile of the test binary. The actual test phase
  was about 69 s, comparable to runs 2–4 (47–75 s) and the five repeat runs
  below (49–70 s). Kernel journal for 22:45–22:56 UTC contains no OOM kill and
  no disk-full message. No host-contention evidence exists.

## 3. Part B: Interaction with the Xvfb changes

The M11.4F.3D workflow change touches only the startup/identity/cleanup section
of `.github/workflows/ci.yml`:

- `resolve_xvfb_exe`, `establish_xvfb_identity` and `print_xvfb_version` run
  before `cargo test`. `establish_xvfb_identity` polls `/proc/<pid>/exe` in the
  step shell and prints the recorded path. `print_xvfb_version` calls
  `dpkg-query` to print version information. Neither writes anything used by
  the test suite and neither registers signals or alters runtime state.
- `cleanup` is registered with an `EXIT` trap and runs after the suite process
  has exited. It only inspects and signals the recorded Xvfb PID and its own
  process group. It does not signal the test binary or WebKit children.
- The suite inherits the display (`DISPLAY=:99`), `WEBKIT_DISABLE_DMABUF_RENDERER=1`
  and an unset `DBUS_SESSION_BUS_ADDRESS`, as before. No download directory,
  WebKit network session, download tracker or test process lifecycle is shared
  with Xvfb startup or cleanup.

In the failed run the display was ready (`number of screens: 1`,
`dimensions: 1280x800 pixels`), the recorded identity was
`/tmp/xvfbroot/root/usr/bin/Xvfb`, and cleanup left no Xvfb process. The failure
occurred entirely inside the running test process; the `.part` file existed for
at most about 3 ms because of the test's `pump_until`/caller design, not because
of Xvfb identity capture or cleanup. The new code cannot plausibly delay or
disrupt the download test.

## 4. Part C: Controlled repeatability

Five complete serial runs used the unmodified workflow step body, the same
extracted real Xvfb (`2:21.1.22-1ubuntu1.3`) first on `PATH`, the same
environment, and the exact invocation
`cargo test --locked --test webkit_graphical -- --ignored --test-threads=1`.
No test timeout or test code was changed. A host monitor sampled load and memory
once per second during each run.

Host: 8 CPUs, 10.9 GiB visible RAM, 6143 MiB swap.

| Run (2026-12-15) | Suite duration | Step wall time | Exit | Tests | Max 1-min load | Min available mem | Max swap used | Cleanup |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1, 05:52:47 | 70 s | 79 s | 0 | 37 of 37 passed | 2.80 | 3137 MiB | 6089 MiB | no Xvfb, no test/WebKit child |
| 2, 05:54:06 | 61 s | 70 s | 0 | 37 of 37 passed | 4.31 | 3434 MiB | 6143 MiB | no Xvfb, no test/WebKit child |
| 3, 05:55:16 | 49 s | 57 s | 0 | 37 of 37 passed | 3.31 | 3602 MiB | 6131 MiB | no Xvfb, no test/WebKit child |
| 4, 05:56:13 | 49 s | 56 s | 0 | 37 of 37 passed | 3.85 | 3651 MiB | 6143 MiB | no Xvfb, no test/WebKit child |
| 5, 05:57:09 | 58 s | 66 s | 0 | 37 of 37 passed | 4.39 | 3613 MiB | 6143 MiB | no Xvfb, no test/WebKit child |

Each run printed `37 test(s) passed`, `WebKit graphical suite: 37 of 37 passed`,
`suite exit status: 0`, `REAL step_rc=0`, `REAL no Xvfb process left`, and the
expected Xvfb display and identity lines. No run printed `FAILED` or the skip line. The workflow step also verified the count and
absence of `FAILED`. Every run's tests are counted as 37; no failure or skip
was discarded or relabelled.

Host conditions showed real memory pressure (swap nearly full, available memory
about 3.1–3.7 GiB, 1-minute load 2.8–4.4), and all five runs still passed. That
argues against host contention as the explanation for the original failure.

### 4.1 Traced single-test diagnostic

A separate diagnostic ran only `g_applications_download_into_separate_directories`
under Xvfb with `NEXUS_TEST_TRACE=1` and `RUST_LOG=nexus=info` on the existing
test binary. It passed. Relevant trace timestamps:

```text
06:00:41.157885Z  download saved (application A)
06:00:42.719105Z  application B download destination chosen
                  .../downloads/7befbfaa-.../report.txt.part
06:00:42.726293Z  application B download saved
                  .../downloads/7befbfaa-.../report.txt
```

Application B's `decide-destination` fired 1.56 s after application A's save,
after the `/slow/0` 1.5 s server sleep, and publication followed 7.2 ms later.
Thus the `.part` file's lifetime was about 7 ms even in a passing traced run;
the test's 5 ms polling interval plus main-context draining can miss that
window. This matches the failed fixture's at-most-3 ms window.

## 5. Part D: Decision

**Classification: INTERMITTENT DEFECT (test-side timing race).**

This is not **ENVIRONMENTAL FLAKE SUPPORTED**: the five repeat runs passed, but
the direct evidence does not tie the failure to host contention or an unrelated
transient condition. The failed fixture shows the product download completed
correctly in the right directory with the exact bytes, and the `.part` file
existed for at most about 3 ms before publication. The test waits on a
transient intermediate file with a 5 ms polling loop; under the observed
timing it can miss the `.part` file and wait the full 20 s even though the
download succeeds. The traced diagnostic measured a 7.2 ms window between
destination selection and save.

The Xvfb startup/cleanup change is not involved: it runs outside the test
process's download path and shared no state with it. The original failed run is
not a pass. The five passing repeats do not erase the documented test timing
race.

## 6. Stop condition and recommended next step

Per the gate stop condition, no commit was made and the M11.4F.3D changes
remained uncommitted in the worktree at this gate. No source, test, workflow,
timeout, skip, quarantine or download implementation change was made here.
No push, hosted CI, merge, tag or publication was performed here. M11.4F.3F
later applied the test-side correction, and M11.4F.3H pushed commit `31f9554`
and verified hosted run `49506076958`.

Recommended next step, with separate authorization: fix the test-side
observation rather than weakening it. For example, make the test wait for a
durable completion state (`DownloadSaved`/`DownloadFailed`) or hold the server
response open in a controlled way so the `.part` state cannot be shorter than
the observation path. Then rerun the full suite and decide separately whether
the M11.4F.3D changes and local validation gate can be accepted.

## 7. Evidence files

- `/tmp/f3d/real1.log` — original failed run log.
- `/tmp/nexus-2b2-download-isolation-2d53e9aa-6cb1-4b04-9fc6-187a80a61197/`
  — surviving failed fixture with file timestamps and both final `report.txt`
  files.
- `/tmp/f3e/loop.log`, `run1.log`–`run5.log`, `metrics_1.log`–`metrics_5.log`
  — five repeat runs, summaries, loads and cleanup checks.
- `/tmp/f3e/diag_g.log` — traced single-test diagnostic.
