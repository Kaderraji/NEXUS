# NEXUS M11.4F.3 Sequence Closure Report

Date: 2026-12-15
Scope: documentation closure for M11.4F.3D through M11.4F.3H. No source,
test, workflow, tag or PR change was made. No push or hosted run was made by
this closure gate.

## 1. Final state

| Item | Value |
| --- | --- |
| Branch | `feat/phase-1-foundation` |
| Implementation commit | `31f95546ecee3e6ca923bfae9c79f4716eafdad6` |
| Parent commit | `0fba4c6a8c0bada562d24699f435f73a194a1cf1` |
| Remote branch | `31f95546ecee3e6ca923bfae9c79f4716eafdad6` |
| PR #1 | open, base `main`, head `31f95546...`, not merged |
| Hosted run | `49506076958` (https://github.com/Kaderraji/NEXUS/actions/runs/49506076958) |
| Documentation closure | this report plus corrections to the four F.3 reports, committed locally only |

## 2. Chronological sequence

### M11.4F.3D: Xvfb startup identity correction

Original hosted run `49400951811` recorded the background shell PID before
the child completed `execve`:

```text
Xvfb 6318 executable: /usr/bin/bash
cleanup: not signalling PID 6318: it is alive but is not the Xvfb this job started
Terminate orphan process: pid (6318) (Xvfb)
```

The launch code accepted the first readable `/proc/<pid>/exe`. Between `fork`
and `execve` that value is the shell, not Xvfb. Cleanup then correctly refused
to signal a PID whose executable did not match its record.

Correction in `.github/workflows/ci.yml`:

- `resolve_xvfb_exe` resolves the expected executable before launch.
- `establish_xvfb_identity` polls until `/proc/<pid>/exe` equals the expected
  path, with liveness checks and a bounded 10 s deadline, and fails closed.
- `print_xvfb_version` reports the owning package version.
- Launch and cleanup behavior otherwise stayed as validated.

Local validation in F.3D:

- Static: YAML parse, `bash -n` on all 26 `run:` blocks, `git diff --check`,
  unchanged jobs/triggers/permissions/test invocation.
- Fault injection: 13 of 13 cases passed twice, covering delayed `execve`,
  immediate start, early exit, deadline expiry, PID disappearance, reused PID,
  unreadable exe, correct and wrong identity, graceful and forced stop, and
  exit-status preservation.
- Full-step integration and four real local suite runs. Run 1 had 36 passed
  and 1 failed; runs 2–4 passed 37 of 37.
- The run 1 failure was not hidden or relabelled: it is recorded as a failure
  and led to F.3E. No commit was made in F.3D.

### M11.4F.3E: download-test timing race investigation

The single failure in F.3D run 1 was
`g_applications_download_into_separate_directories`, at the wait for
`any_part_file(&directory_b)`. Read-only investigation found:

- The product download succeeded. The surviving fixture had both directories
  with exact 27-byte `report.txt` files and no temporary files.
- The `.part` file existed for at most about 3 ms in the failed fixture. A
  traced passing run measured about 7.2 ms.
- `pump_until` checks its predicate after draining GLib events and sleeps
  5 ms between checks, so it can miss a 3–7 ms `.part` window.
- The Xvfb change runs before the suite and shares no state with the test
  download path.

Five repeat full-suite runs with unchanged code passed 37 of 37 under load and
memory pressure. Classification: intermittent test-side timing race, not a
supported environmental flake. No code change or commit was made in F.3E.

### M11.4F.3F: deterministic download-test correction

Correction confined to `nexus/tests/webkit_graphical.rs`:

- Added the test-only `HeldDownload` fixture. It sends headers and half of the
  body, sets a sticky `started` flag, and holds the response open until the
  test calls `release`.
- The test waits for the sticky server-side start signal, closes runtime A
  while B's response is held, releases B, then waits for durable
  `DownloadSaved` or `DownloadFailed` events in B's own event sink.
- Added `saved_directories` and assertions for per-event directory attribution,
  exact 27-byte content, absence of `.part`/`.wkdownload`, and exact file
  lists.
- Existing timeouts remained safety bounds only; no timeout was increased and
  production download code was not changed.

Local validation in F.3F:

- Targeted test passed 10 of 10 under Xvfb.
- Full graphical suite through the unmodified workflow step passed twice:
  37 of 37 each time, exit 0, no Xvfb or WebKit process left.
- Controlled fault injection produced exit 1 in all five required cases:
  missing completion, wrong destination, wrong contents, missing final file,
  and leftover temporary artifact. Temporary edits were reverted; the final
  test file matched the pre-injection copy.

No commit was made in F.3F. F.3D and F.3F were then audited and committed
together in one local commit, `31f95546ecee3e6ca923bfae9c79f4716eafdad6`,
with the three reports F.3D, F.3E and F.3F. Local checks there re-ran the
targeted test, the full suite, YAML parse, `bash -n`, `git diff --check` and
process cleanup, all passing.

### M11.4F.3H: push and hosted verification

- Normal fast-forward push of `0fba4c6..31f9554`; no force, lease, tag push,
  merge or metadata change.
- Hosted run `49506076958` on exact head
  `31f95546ecee3e6ca923bfae9c79f4716eafdad6`, pull request event.
- All five jobs passed: `lint`, `unit`, `packaging`,
  `noble-compatibility`, `graphical-webkit`.
- `graphical-webkit` details:
  - Ubuntu 26.04.1, `ubuntu-26.04` image `20261129.15.1`, Rust/Cargo 1.93.1.
  - Xvfb identity `/usr/bin/Xvfb`, package `xvfb`, version
    `2:21.1.22-1ubuntu1.3`; screen `1280x800`.
  - `WEBKIT_DISABLE_DMABUF_RENDERER=1` set, no window manager or session bus
    added to this job.
  - Exact invocation `cargo test --locked --test webkit_graphical -- --ignored --test-threads=1`.
  - 37 started tests, `37 test(s) passed`, 37 of 37, suite exit 0, duration
    76 s. No skip and no failure.
  - `g_applications_download_into_separate_directories` passed and printed two
    distinct application directories.
  - No `cleanup:` error lines and no runner `Terminate orphan process` line for
    this job. The step ended about 0.8 s after the suite.
- Also in F.3H: corrected the F.3D shell-block count from 24 to 26, confirmed by
  source inspection. This was documentation-only and left uncommitted because
  only the single existing commit was authorized for push.

## 3. Root causes

### Xvfb identity race

The job launched Xvfb in the background and recorded `/proc/$!/exe` as soon as
it was non-empty. The forked child is still the shell until `execve` completes,
so `/usr/bin/bash` was recorded. The identity check was correct; its recorded
expected value was wrong. Cleanup then refused to signal the process, and the
runner removed it as an orphan. The fix waits for the exact expected
executable, with a bound and fail-closed behavior.

### Download-test timing race

The test waited on a transient `.part` file whose lifetime is only a few
milliseconds between destination selection and publication. The 5 ms polling
loop plus GLib main-context draining could miss that window even though the
download completed correctly. The fix replaced observation of a transient
filesystem state with an explicit held-response handshake and durable event
sinks, while keeping the in-flight close-A cancellation check.

## 4. Evidence summary

| Evidence | Source | Result |
| --- | --- | --- |
| Xvfb fault injection | F.3D | 13 of 13 twice |
| F.3D local full suite | F.3D | runs 2–4: 37/37; run 1: 36 pass, 1 fail (recorded) |
| F.3E repeat runs | F.3E | 5 of 5 at 37/37 |
| F.3F targeted test | F.3F | 10 of 10 |
| F.3F fault injection | F.3F | 5 of 5 detected (exit 1) |
| F.3F final full suite | F.3F | 2 of 2 at 37/37 |
| F.3G audit and revalidation | local | targeted 1/1; full suite 37/37 |
| F.3H hosted run | run `49506076958` | 5 of 5 jobs passed; WebKit 37/37 |

## 5. Limitations and remaining risks

1. Cleanup success has indirect evidence only. The cleanup function prints
   nothing on success, so the hosted log has no explicit success or signal
   line. Proof rests on step exit 0, the short interval between suite end and
   step end, the absence of `cleanup:` errors, and the absence of runner
   orphan termination for `graphical-webkit`. A future hardening could add an
   explicit success line, but that would be a workflow change and is not
   authorized here.
2. Hosted verification covers one run of the new head. There is no hosted
   repeat run for this exact commit, and no long-term flake-rate measurement.
3. Local validation covered repeated targeted and full-suite runs, but local
   timing windows differ from the hosted runner.
4. F.3F changed only `g_applications_download_into_separate_directories`.
   Other graphical tests that wait on `any_part_file` were not changed.
5. PID reuse cannot be forced directly; F.3D fault case 6 reproduces the
   observable condition, not the kernel event. The `SIGKILL` timeout path uses
   an instrumented test harness because a live process cannot refuse `SIGKILL`.
6. The version line depends on `dpkg-query`; on a non-Debian host it reports
   that no package owns the path and continues.
7. The noble-compatibility job still relies on runner orphan cleanup for its
   own Xvfb, dbus-daemon, openbox and tee processes. That job is unchanged and
   outside the `graphical-webkit` correction.
8. F.3D, F.3E and F.3F status statements describe their gate's state at the
   time. Later-status notes point to commit `31f9554` and hosted run
   `49506076958` without changing the original record.

## 6. Final technical verdict

- Implementation and test corrections: **PASS**.
  The Xvfb identity fix waits for the exact executable and fails closed. The
  download test now uses a held response and durable events while keeping the
  original isolation intent.
- Local regression validation: **PASS**.
  Targeted and full-suite local runs passed repeatedly; five fault injections
  were detected.
- Hosted execution: **PASS**.
  Hosted run `49506076958` on `31f95546ecee3e6ca923bfae9c79f4716eafdad6`
  passed all five jobs; `graphical-webkit` passed 37 of 37 tests with
  `/usr/bin/Xvfb` identity verified and no runner orphan-kill for that job.
- Direct cleanup-signal observability: **LIMITED**.
  Cleanup success is supported by indirect evidence, not an explicit
  success/signal log line.
- Governance/merge approval: **NOT AUTHORIZED**.
  PR #1 remains open and unmerged. No merge, tag, release, push or hosted run
  was authorized in this closure gate.
