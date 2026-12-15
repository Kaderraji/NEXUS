# NEXUS M11.4F.3H: Push and Hosted Verification Report

Date: 2026-12-15
Scope: fast-forward push of local commit
`31f95546ecee3e6ca923bfae9c79f4716eafdad6` to
`feat/phase-1-foundation`, hosted CI verification on PR #1, and one
documentation-only report correction.
No application source, test or workflow implementation was changed. No force
push, merge, tag, branch-protection or PR-metadata change, or release action
was done.

## 1. Pre-push baseline

| Item | Expected | Observed |
| --- | --- | --- |
| Branch | `feat/phase-1-foundation` | same |
| Local HEAD | `31f95546ecee3e6ca923bfae9c79f4716eafdad6` | same |
| Parent | `0fba4c6a8c0bada562d24699f435f73a194a1cf1` | same |
| Commits ahead of origin | 1 | 1 (`0 1`) |
| Staged changes | none | none |
| Tracked modifications | none | none |
| Commit files | 2 implementation files + 3 reports | same five files |
| Remote before push | `0fba4c6a8c0bada562d24699f435f73a194a1cf1` | same |
| PR #1 | open, base `main`, head `0fba4c6a...` | open, base `main`, head `0fba4c6a...`, not merged |
| Tags `v0.1.0-4`, `v0.1.0-5` | `316e2bfd...`, `facdb6d5...` | same |

## 2. Push

Normal fast-forward push, no force or lease:

```text
0fba4c6..31f9554  feat/phase-1-foundation -> feat/phase-1-foundation
```

After the push:

- Remote branch `refs/heads/feat/phase-1-foundation` is
  `31f95546ecee3e6ca923bfae9c79f4716eafdad6`.
- PR #1 head is `31f95546ecee3e6ca923bfae9c79f4716eafdad6`.
- PR #1 is still `OPEN`, base `main`, merged at `null`.
- Tags were not touched.

## 3. Hosted workflow run

- Run ID: `49506076958`
- URL: https://github.com/Kaderraji/NEXUS/actions/runs/49506076958
- Event: `pull_request`
- Head: `31f95546ecee3e6ca923bfae9c79f4716eafdad6`
- Result: `success`, completed 2026-12-15T09:21:03Z with no rerun.

| Job | Result | Started | Completed |
| --- | --- | --- | --- |
| `lint` | success | 09:17:36Z | 09:18:52Z |
| `unit` | success | 09:17:36Z | 09:19:28Z |
| `packaging` | success | 09:17:36Z | 09:18:16Z |
| `noble-compatibility` | success | 09:17:36Z | 09:21:02Z |
| `graphical-webkit` | success | 09:17:37Z | 09:19:44Z |

The first four jobs show the same passing suite summaries as before:
`unit` test results all `ok`; `packaging` suites 61, 44 and 55 passed;
`noble-compatibility` passed its release-tooling and package checks; `lint`
passed formatting, Clippy and script syntax checks. No regression is visible.

## 4. WebKit graphical job

### Runner and toolchain

- Runner image: `ubuntu-26.04`, image version `20261129.15.1`
- OS: Ubuntu `26.04.1` LTS
- Runner agent: `2.338.2`
- Rust: `rustc 1.93.1 (01f6ddf75 2026-02-11)`
- Cargo: `cargo 1.93.1 (083ac5135 2025-12-15)`
- The job installed the pinned `1.93.1` toolchain and the
  "Assert the pinned toolchain is in use" step printed both versions above.

### Xvfb startup

```text
Xvfb 5681 executable: /usr/bin/Xvfb
Xvfb executable: /usr/bin/Xvfb
Xvfb package: xvfb: /usr/bin/Xvfb
Xvfb version: 2:21.1.22-1ubuntu1.3 (package xvfb owns /usr/bin/Xvfb)
number of screens:    1
  dimensions:    1280x800 pixels (325x203 millimeters)
```

The recorded identity is the real `/usr/bin/Xvfb`, not `/usr/bin/bash`.

### Environment and invocation

- `export DISPLAY=:99`
- `export WEBKIT_DISABLE_DMABUF_RENDERER=1`
- `unset DBUS_SESSION_BUS_ADDRESS`
- The job did not install or start a window manager or desktop session bus.
  No `openbox`, `dbus-daemon` or session manager appears in the
  `graphical-webkit` log.
- Exact command:
  `cargo test --locked --test webkit_graphical -- --ignored --test-threads=1`

### Test results

- 37 started test lines (`^test `) appear in the suite log.
- Summary: `37 test(s) passed`.
- `suite exit status: 0, suite duration: 76s`.
- `WebKit graphical suite: 37 of 37 passed in 76s`.
- No skip line and no `FAILED` line.
- No test was skipped or left unexecuted.

### Download test

`test g_applications_download_into_separate_directories` appeared in the
hosted run at 09:19:37Z and printed:

```text
DOWNLOAD isolation a=/tmp/nexus-2b2-download-isolation-.../data/downloads/4a405d2d-... b=/tmp/nexus-2b2-download-isolation-.../data/downloads/263b465d-...
ok
```

The two paths are different application directories, and the test passed.

### Cleanup evidence

- Step end: 09:19:40.947Z printed the final suite summary. The job's
  `Complete job` step started at 09:19:41.748Z and the run succeeded, so the
  step including its `EXIT` trap ended cleanly.
- The step exit status is 0 only after `cleanup` verifies that its recorded
  Xvfb PID is gone. `cleanup` fails the step with exit 1 if the Xvfb identity
  check still finds the job's Xvfb after `SIGTERM`/`SIGKILL`, or if any
  job-started process survives.
- The suite ended at 09:19:40.947Z and the step finished at about
  09:19:41.74Z, about 0.8 s later. A surviving Xvfb would have hit the 10 s
  stop wait and failed the step. This short interval is consistent with the
  cleanup `SIGTERM` to the verified `/usr/bin/Xvfb` stopping it at once.
- No `cleanup:` error lines appear (`not signalling`, `did not stop`,
  `survived`).
- The runner log has no `Terminate orphan process` line for
  `graphical-webkit`. The only line is the standard
  `Cleaning up orphan processes` marker, so the runner orphan killer did not
  have to remove Xvfb, WebKit or a NEXUS process.
- `noble-compatibility` does show runner orphan cleanup for its own
  `Xvfb`, `dbus-daemon`, `openbox` and `tee`. That job is unchanged and is
  outside the `graphical-webkit` scope.

Limitation: on success, `cleanup` prints no explicit "stopped Xvfb" line, so
the hosted proof of the signal is the exit status, the short step end delay
and the absence of runner orphan termination. The job did not provide a raw
kill log line.

## 5. F.3D report correction

Confirmed by source inspection: `.github/workflows/ci.yml` has 26 `run:`
blocks across its five jobs, and all 26 pass `bash -n`. The F.3D report's
table said "24 blocks". That number was corrected to "26 blocks" in
`M11_4F_3D_XVFB_STARTUP_IDENTITY_CORRECTION_REPORT.md`.

This was documentation-only. It did not change the workflow, tests or any
validated implementation. At this gate the correction was left uncommitted,
because only the one existing local commit was authorized to be pushed. It is
committed in the M11.4F.3I documentation closure commit; no push of that
commit was made.

## 6. Remaining limitations

1. `cleanup` has no success message that names the signal or the stopped PID;
   the hosted run proves termination through exit status, timing and the
   absence of runner orphan cleanup.
2. The run covers a single hosted execution of the new head. This is the
   first hosted run with the new Xvfb identity and download-test changes.
3. The downloaded raw logs used for this report are local copies under
   `/tmp/f3h/`; GitHub retains the original run logs.

## 7. Final verdict

The push was a normal fast-forward of one commit. All five hosted jobs on PR
#1 passed for head `31f95546ecee3e6ca923bfae9c79f4716eafdad6`. The
`graphical-webkit` job ran all 37 tests with no skips or failures, recorded
the real `/usr/bin/Xvfb` identity, verified and stopped its own Xvfb, and
left no surviving job process and no runner orphan-kill intervention. The
download test passed.

Local commit documentation correction: `M11_4F_3D_XVFB_STARTUP_IDENTITY_CORRECTION_REPORT.md`
changed from 24 to 26 shell blocks; uncommitted at F.3H time, committed in the
M11.4F.3I documentation closure commit without a push.
