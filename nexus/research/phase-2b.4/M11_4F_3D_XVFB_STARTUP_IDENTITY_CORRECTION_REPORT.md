# M11.4F.3D — Xvfb Startup Identity Race Correction

Date: 2026-12-14
Branch: `feat/phase-1-foundation`
Base commit: `0fba4c6a8c0bada562d24699f435f73a194a1cf1` (`fix(ci): verify Xvfb identity before cleanup`)
Scope: `.github/workflows/ci.yml`, `graphical-webkit` job, Xvfb startup/identity/cleanup section only.
Status: local correction complete; identity and cleanup criteria met. Not committed, because one real suite run failed once (section 7). Not pushed. No hosted run, merge, tag or release at the time of this gate.
Later status: the correction and this report were committed in `31f9554` and pushed in M11.4F.3H. Hosted verification of that commit is recorded in `M11_4F_3H_HOSTED_VERIFICATION_REPORT.md` (run `49506076958`). The original local failure in section 7 remains part of the record.

## 1. Root cause

Hosted run `49400951811` recorded this identity for the Xvfb it started:

```
Xvfb 6318 executable: /usr/bin/bash
cleanup: not signalling PID 6318: it is alive but is not the Xvfb this job started
cleanup: expected executable '/usr/bin/bash', current executable '/usr/bin/Xvfb'
Terminate orphan process: pid (6318) (Xvfb)
```

The job launched Xvfb asynchronously and read the executable of `$!` at once:

```bash
Xvfb :99 -screen 0 1280x800x24 -nolisten tcp > "$xvfb_log" 2>&1 &
xvfb_pid=$!

for _ in $(seq 1 40); do
  xvfb_exe="$(readlink "/proc/$xvfb_pid/exe" 2>/dev/null)" || xvfb_exe=""
  if [ -n "$xvfb_exe" ]; then break; fi
  sleep 0.05
done
```

`$!` is the PID of the forked child. Between `fork` and `execve` that child is
still the shell, so `/proc/<pid>/exe` resolves to `/usr/bin/bash`. The loop
accepted the first non-empty value, so it recorded the wrapper. The identity
check then compared `/usr/bin/bash` with the later `/usr/bin/Xvfb`, correctly
refused to signal, and the runner's orphan killer removed the process.

The defect is the acceptance condition, not the identity check. The check did
what it was written to do; the record it compared against was wrong.

## 2. Minimal correction

The capture now waits for the executable transition instead of accepting the
first readable value, and the expected path is resolved from the same command
the job launches.

New helpers in the step, all in `.github/workflows/ci.yml`:

| Function | Line | Purpose |
| --- | --- | --- |
| `resolve_xvfb_exe` | 543 | `command -v Xvfb`, then `readlink -f`, then an executable check. Prints the canonical path. |
| `establish_xvfb_identity` | 559 | Polls `/proc/<pid>/exe` until it equals that path. Bounded to 200 × 0.05 s (10 s). Checks liveness each pass. Prints the recorded path, or fails with a diagnostic. |
| `print_xvfb_version` | 587 | Prints the executable path and the version of the package that owns that exact path. |

Launch site (lines 689–707):

```bash
expected_xvfb="$(resolve_xvfb_exe)" || expected_xvfb=""
if [ -z "$expected_xvfb" ]; then
  echo "the Xvfb executable could not be resolved; ..." >&2
  exit 1
fi

Xvfb :99 -screen 0 1280x800x24 -nolisten tcp > "$xvfb_log" 2>&1 &
xvfb_pid=$!

if ! xvfb_exe="$(establish_xvfb_identity "$xvfb_pid" "$expected_xvfb")"; then
  xvfb_exe=""
  echo "the Xvfb executable identity could not be established; ..." >&2
  echo "--- Xvfb log ---" >&2
  cat "$xvfb_log" >&2 || true
  exit 1
fi
echo "Xvfb $xvfb_pid executable: $xvfb_exe"
print_xvfb_version "$expected_xvfb"
```

Behaviour:

1. The expected executable is resolved before anything is launched, so a
   missing or non-executable `Xvfb` stops the step before a process exists.
2. The PID is retained immediately after launch, so the trap can still see it.
3. Identity is recorded only after `/proc/<pid>/exe` equals the expected path.
4. The poll is bounded (10 s) and checks `kill -0` on every pass.
5. If the process dies, the deadline passes, or the executable never matches,
   the step fails closed and `xvfb_exe` stays empty.
6. With `xvfb_exe` empty, `xvfb_identity` returns 2, so the trap sends no
   signal to an unverified PID.
7. The Xvfb log is printed on failure, and the original exit status is
   preserved by the existing `exit "$status"` in `cleanup`.

No identity check, liveness check, recheck before signal, bounded wait, second
check before `SIGKILL`, survivor scan or exit-status preservation was removed
or weakened. Process names are still not used as identity: the comparison is
the exact `/proc/<pid>/exe` path.

## 3. Version observability

Xvfb has no `-version` option. The real binary answers:

```
Unrecognized option: -version
use: X [:<display>] [option]
```

So the version is read from the package that owns the exact executable path
used for identity:

```
Xvfb executable: /usr/bin/Xvfb
Xvfb package: xvfb: /usr/bin/Xvfb
Xvfb version: 2:21.1.22-1ubuntu1.3 (package xvfb owns /usr/bin/Xvfb)
```

`dpkg-query -S "$expected"` maps the path to its package, and
`dpkg-query -W -f='${Version}'` reads that package's version. The command
therefore names the same path the identity check trusts. If no package owns the
path (for example a locally extracted tree), the step prints that and continues;
the probe never changes the suite status.

Local proof of the mapping, run on a package-owned binary:

```
Xvfb executable: /usr/bin/xdpyinfo
Xvfb package: x11-utils: /usr/bin/xdpyinfo
Xvfb version: 7.7+7build1 (package x11-utils owns /usr/bin/xdpyinfo)
```

## 4. Fault injection

The five functions were extracted verbatim from the YAML by a script that reads
the step body and slices each function by name. The driver sourced that file, so
the production code ran in every case; nothing was re-implemented. Fixtures were
a compiled stub named `Xvfb` and a second compiled binary named `replacement`,
both disposable. The survivor scan was stubbed out because it is out of scope
for this gate.

| # | Case | Expected | Actual | Signals | Survivor |
| --- | --- | --- | --- | --- | --- |
| 1 | delayed `execve`: child sleeps 0.6 s, then execs the stub | wait, then record the stub | early read `/usr/bin/bash`; recorded `/tmp/f3d/bin/Xvfb` after 626 ms; rc 0 | none | none |
| 2 | immediate start | record at once | recorded the stub after 22 ms; rc 0 | none | none |
| 3 | exits before identity | fail closed | rc 1, `Xvfb exited before its executable identity was established` | none | none |
| 4 | expected executable never appears | fail at deadline | rc 1, deadline message with `last observed '/usr/lib/cargo/bin/coreutils/sleep'`; process still alive | none | the unrelated `sleep` was left running |
| 5 | PID disappears during polling | fail closed, before deadline | rc 1 after 817 ms, `exited before ...` | none | none |
| 6 | PID holds another executable (reuse observable) | identity 2, no signal | identity 2, cleanup rc 7, replacement alive | none | replacement alive |
| 7 | `/proc/<pid>/exe` unreadable (zombie) | identity 2, no signal | identity 2, cleanup rc 7, `current executable 'unreadable'` | none | zombie left in place |
| 8 | correct identity | terminate Xvfb | rc 7 preserved, Xvfb gone | `SIGTERM` | none |
| 9 | mismatched identity | no signal | rc 7 preserved, replacement alive | none | replacement alive |
| 10a | graceful timeout: stub ignores `SIGTERM` | `SIGKILL` after a fresh check | rc 7 preserved, gone after 10.4 s | `SIGTERM`, then `SIGKILL` | none |
| 10b | identity changes on `SIGTERM` (stub execs `replacement`) | no `SIGKILL` after the fresh check | rc 7 preserved, replacement alive, exe `/tmp/f3d/replacement` | `SIGTERM` only | replacement alive |
| 11 | `SIGKILL` timeout | report survivor, fail | rc 1, `cleanup: Xvfb <pid> did not stop` | `SIGTERM`, `SIGKILL` attempted | process still alive |
| 12 | test command failed with status 5 | keep 5, clean up | rc 5 preserved, Xvfb gone | `SIGTERM` | none |

Result: 13 of 13 pass, twice (before and after the version-helper change).

Case 1 is the direct reproduction of the hosted defect: the first read is
`/usr/bin/bash`, and the new code waits and records the real executable.

Case 11 cannot occur against a live process, because `SIGKILL` cannot be
refused. The shell builtin `kill` was shadowed in the driver for that case only
to drop `-9` and prove the timeout path reports and fails. This is harness
instrumentation, not a change to the workflow.

Case 6 cannot force kernel PID reuse deterministically. It reproduces the
observable condition the check sees: the PID is alive and its executable is not
the recorded one.

## 5. Full-step integration

The complete, unmodified step body was extracted from the YAML and run with stub
`Xvfb`, `xdpyinfo` and `cargo`, so the launch, identity, gates and trap ran as
written.

| Mode | Expected | Actual |
| --- | --- | --- |
| 37 tests, `37 test(s) passed`, status 0 | pass | rc 0, `37 of 37 passed`, no Xvfb left |
| 36 tests, `36 test(s) passed` | fail | rc 1, `expected 37 WebKit graphical tests to start, saw 36` |
| 36 ok + 1 `FAILED`, status 1 | fail | rc 1, `the WebKit graphical suite exited with 1` |
| skip line, status 0 | fail | rc 1, `the suite printed its skip line; --ignored did not take effect` |
| cargo status 5, no output | fail | rc 1, `the WebKit graphical suite exited with 5` |

In every mode the identity line named the stub executable and no Xvfb process
was left behind. The step maps a suite failure to exit 1 by design; case 12
above proves `cleanup` itself preserves an arbitrary status.

## 6. Static and structural checks

| Check | Result |
| --- | --- |
| `yaml.safe_load` parses the workflow | pass |
| `bash -n` on every `run:` block, all five jobs | pass, 26 blocks |
| `git diff --check` | pass |
| Job list | `lint`, `unit`, `packaging`, `noble-compatibility`, `graphical-webkit` |
| `on`, `permissions`, `concurrency`, `env` | identical to `HEAD` |
| Four existing jobs | identical to `HEAD` |
| `graphical-webkit` `runs-on`, `timeout-minutes`, step names | unchanged |
| Test invocation | unchanged: `cargo test --locked --test webkit_graphical -- --ignored --test-threads=1` |
| `uses:` in the job | only the pinned `actions/checkout` SHA |
| `secrets.*` references | none |
| Diff | `+84 / -11`, one file |

## 7. Real WebKit validation

Environment: Ubuntu 26.04.1 host, 8 CPUs, 10 GiB RAM. Xvfb is the extracted
`2:21.1.22-1ubuntu1.3` build used in M11.4F.2 and M11.4F.3, first on `PATH` to
imitate the runner image. The step body ran unchanged, with the real `cargo`
and the real suite.

| Run | Count | Exit | Duration | Identity recorded | Xvfb left |
| --- | --- | --- | --- | --- | --- |
| 1 | 36 ok, 1 `FAILED` | 1 | 345 s | `/tmp/xvfbroot/root/usr/bin/Xvfb` | none |
| 2 | 37 of 37 | 0 | 67 s | same | none |
| 3 | 37 of 37 | 0 | 47 s | same | none |
| 4 | 37 of 37 | 0 | 75 s | same | none |

All four runs printed `number of screens: 1` and
`dimensions: 1280x800 pixels (325x203 millimeters)`, recorded the real Xvfb
executable, and ended with `REAL no Xvfb process left`. No run printed
`not signalling`, `did not stop` or `survived`.

Run 1 failed one test:

```
test g_applications_download_into_separate_directories ...
thread 'main' panicked at tests/webkit_graphical.rs:2920:5:
assertion failed: pump_until(Duration::from_secs(20), || any_part_file(&directory_b))
```

This is the suite's own 20 s download budget, not the Xvfb path. Run 1 took
345 s, but 4 m 36 s of that was compilation of the test binary; the test phase
itself was about 69 s, comparable to runs 2–4. M11.4F.3E traced the failure to
a test-side timing race: the `.part` file lives only milliseconds after the
slow response completes, and the test's 5 ms poll missed it. It is recorded as
a failure, not as a pass; see
`nexus/research/phase-2b.4/M11_4F_3E_WEBKIT_DOWNLOAD_FLAKE_INVESTIGATION_REPORT.md`.

## 8. Process cleanup evidence

- Identity is recorded only after the executable transition, so the recorded
  path is the real Xvfb in every run.
- `cleanup` signalled only the recorded PID, and the PID was gone afterwards.
- No `webkit_graphical`, `WebKitWebProcess` or `Xvfb` process remained after any
  run (`pgrep -a` empty).
- No unrelated process was signalled in any fault-injection case; the
  replacement, the zombie and the unrelated `sleep` were all left running.

## 9. Changed files

| File | Change |
| --- | --- |
| `.github/workflows/ci.yml` | `+84 / -11`: three helpers added, launch site replaced, one diagnostic string made explicit when no identity was recorded |
| `nexus/research/phase-2b.4/M11_4F_3D_XVFB_STARTUP_IDENTITY_CORRECTION_REPORT.md` | this report |

No application source, runtime behaviour, test suite, trigger, permission,
branch-protection setting, tag or release artifact was changed. Existing
untracked reports were left in place.

## 10. Remaining limitations

1. At this gate the correction was validated locally only. No hosted run had
   happened, so the race was not yet observed fixed on the runner that produced
   it. M11.4F.3H later ran the same correction on hosted run `49506076958`
   (commit `31f9554`) and it passed; that is separate hosted evidence.
2. The 10 s startup deadline is a judgement value. A runner that needs longer
   than 10 s to `execve` Xvfb would now fail closed instead of running
   unprotected. That is the intended trade.
3. PID reuse cannot be forced in a test; case 6 reproduces the condition the
   check observes, not the kernel event.
4. The `SIGKILL` timeout path cannot occur against a live process; case 11 uses
   a shadowed `kill` builtin to exercise the reporting path.
5. Run 1 failed the suite's 20 s `.part` wait. M11.4F.3E shows this is a
   test-side polling race (the `.part` file exists for only a few
   milliseconds), not load and not the Xvfb path. At this gate the test was
   unchanged; M11.4F.3F later corrected the test-side observation.
6. The version line depends on `dpkg-query`. On a non-Debian host it prints that
   no package owns the path and continues; it does not fail the job.

## 11. Commit decision

Part H allows a commit only if every acceptance criterion passes. Real run 1
failed one test, so this gate does not commit. The correction and this report
stay in the worktree for a separate decision.

The failed test is a test-side timing race in the suite's `.part` wait, not the
startup identity path: no identity, signal or cleanup code runs during that
test, and it passed in runs 2, 3 and 4 and in hosted run `49400951811`.
M11.4F.3E found the genuine test-side timing issue and did not commit this
gate's changes. To proceed, authorize a separate test-side correction and
revalidation.
