# M11.4F.3 — WebKit Graphical CI Implementation Report

Date: 2026-12-14
Gate: M11.4F.3
Scope: one new workflow job and local validation.
Report status: committed in `75d400d` on `feat/phase-1-foundation`, corrected
in the M11.4F.3B follow-up commit. The implementation commit is local only and
has not been pushed. Hosted execution has not happened.

## 1. Outcome

`graphical-webkit` is implemented in `.github/workflows/ci.yml` and validated
locally with the real suite and with injected faults. It passes the 37 WebKit
graphical tests twice through the exact step script, and it fails correctly on a
wrong test count, a missing `--ignored`, a test failure, and a surviving
process.

- Diff: `+219 / -4` in one file. The 4 removed lines are the stale header
  comment; no job body was removed.
- The four existing jobs are byte-identical after parsing. Triggers,
  permissions, concurrency and global environment are identical.
- No source, test, Cargo, release-tooling, report or other workflow file was
  changed.

## 2. Workflow change summary

New job `graphical-webkit`, `runs-on: ubuntu-26.04`, `timeout-minutes: 20`,
independent (no `needs`), inheriting the workflow's read-only
`permissions: contents: read`.

Five steps:

1. `Check out source` — the existing pinned
   `actions/checkout@d23441a48e516b6c34aea4fa41551a30e30af803`, with
   `persist-credentials: false`.
2. `Install GTK, libadwaita, WebKitGTK and headless-display packages`.
3. `Install Rust 1.93.1` via `rustup`, then print its version.
4. `Assert the pinned toolchain is in use` — fails unless `rustc --version`
   starts with `rustc 1.93.1`.
5. `Run the WebKit graphical suite under Xvfb` — the display, the suite, the
   count gates and the cleanup.

One comment correction in the file header: it said "Three independent jobs …
There is no graphical job, no Noble job". It now describes the actual job set.
This is a comment only and changes no job.

## 3. Exact dependencies

Installed with `apt-get install -y --no-install-recommends`:

| Package | Why |
| --- | --- |
| `libgtk-4-dev` | GTK 4 headers and the runtime library the suite links |
| `libadwaita-1-dev` | `adw::init()` and the widgets the suite builds |
| `libwebkitgtk-6.0-dev` | WebKitGTK 6 runtime and headers |
| `libsqlite3-dev` | `rusqlite` links the system SQLite |
| `libx11-dev` | links the suite's test-only Xlib calls |
| `pkg-config` | the `-sys` crates locate the libraries |
| `x11-utils` | `xdpyinfo` proves the display is ready |
| `fonts-dejavu-core` | avoids fontconfig noise; not asserted by any test |

Not installed, on purpose:

- `xvfb` — already present on the runner image (manifest lists
  `xvfb 2:21.1.22-1ubuntu1.3`).
- `openbox`, `wmctrl`, `xdotool`, `dbus-x11` — no test needs a window manager,
  EWMH, or a session bus.
- Google Chrome and Brave — the WebKit suite uses neither.
- `build-essential` — the Rust toolchain does not need it here; the existing
  `unit` job also builds without it.

Rust: 1.93.1 via `rustup toolchain install 1.93.1 --profile minimal`, the same
pin as `nexus/rust-toolchain.toml` and the other jobs.

## 4. Xvfb startup and readiness

```text
Xvfb :99 -screen 0 1280x800x24 -nolisten tcp
```

- Fixed resolution 1280x800x24, the resolution used in both successful
  rehearsals.
- `-nolisten tcp` disables TCP listening.
- Readiness is proven by `xdpyinfo` succeeding, polled up to 60 times at 0.5 s.
  The step also fails early if Xvfb dies before readiness, and prints the Xvfb
  log in that case.
- On success the step prints the `dimensions` and `number of screens` lines, so
  the log shows 1280x800.
- `DISPLAY=:99` is exported for the step only. Nothing else in the job uses it.
- No Openbox, no session bus, no portal, no DBus session: `DBUS_SESSION_BUS_ADDRESS`
  is unset explicitly.
- `WEBKIT_DISABLE_DMABUF_RENDERER=1` is exported, as the suite's own header and
  the M11.4F.2 rehearsal require.

## 5. Test invocation and count enforcement

```text
cargo test --locked --test webkit_graphical -- --ignored --test-threads=1
```

The output is `tee`'d to `$RUNNER_TEMP/webkit-graphical.log`, and the step uses
`${PIPESTATUS[0]}` so the suite's own exit status is the one that counts.

Five independent gates, in this order:

| Gate | Check | Why it is needed |
| --- | --- | --- |
| exit status | suite status must be 0 | a real failure must fail the job |
| skip line | output must not contain `graphical tests skipped` | the harness prints this and exits 0 when `--ignored` is absent or ineffective |
| failure marker | output must not contain `FAILED` | the harness catches panics and continues, so a failure can coexist with a later line |
| count | exactly 37 lines start with `test ` | a filtered or truncated run cannot pass |
| summary | the exact line `37 test(s) passed` must exist (`grep -Fqx`) | the binary prints the selected count, so this proves 37 tests ran and none failed |

`--test-threads=1` is kept: the suite initialises GTK on the main thread and is
serial by design.

The suite is not modified. No test is skipped, filtered or weakened, and no
source file was touched to make the job pass.

## 6. Cleanup design

A single `trap cleanup EXIT` is installed before Xvfb starts, so cleanup runs on
success, on a failed gate, on a suite failure, and on an unexpected shell error
under `set -euo pipefail`.

Cleanup does three things, in order:

1. Stop Xvfb by PID: `kill`, then poll up to 40 × 0.25 s, then `kill -9`, then
   verify with `kill -0`. If it still lives, the step fails and prints the Xvfb
   log.
2. Look for processes this job started. Before Xvfb starts, the step records a
   baseline of matching PIDs. After the run it looks only at PIDs that are not
   in that baseline.
   - The kernel name (`/proc/<pid>/comm`, 15-character prefix) is the cheap
     first filter: `webkit_graphic*`, `WebKitWebProc*`, `WebKitNetwork*`.
   - A `webkit_graphic*` process must also resolve, through `/proc/<pid>/exe` or
     its command line, to `webkit_graphical` or to this suite's fixture path
     `/tmp/nexus-2b2-*`. That is the identity check, not a name check alone.
   - A WebKit child is recognised by its kernel name and by being newer than the
     baseline.
3. Wait a bounded 10 × 0.5 s for those processes to leave, then fail if any
   remain, printing the PID, the kernel name and the resolved executable.

The cleanup never kills a process it did not start. A survivor is reported and
fails the job; it is not terminated. On a hosted runner there is nothing
unrelated with these names, and the baseline makes the check deterministic even
if there were.

### 6.1 Xvfb identity (M11.4F.3B)

A PID is not an identity, so the step no longer trusts the number alone. When
Xvfb starts, the step records the executable behind the PID from
`/proc/<pid>/exe`. Before every signal it resolves that path again and compares
the two:

- equal: the PID is this job's Xvfb, so `kill` is sent, then a bounded 10 s
  wait, then `kill -9` only after a second identity check, then another bounded
  wait;
- the PID is gone: cleanup reports that and continues;
- the executable differs or cannot be read: cleanup prints the expected and the
  current executable and sends no signal.

A PID reused by another process, and a PID whose `/proc/<pid>/exe` cannot be
read because the process exited between checks, are therefore never signalled.
The identity mismatch is a diagnostic, not a failure: the original exit status
is still the one the step returns, and the survivor check still runs. If the
executable cannot be recorded when Xvfb starts, the step stops at once instead
of running without cleanup protection.

The original exit status is preserved through `exit "$status"`, so a test
failure stays a test failure and is not masked by a successful cleanup.

## 7. Local validation evidence

Environment: Ubuntu 26.04.1 host, no packages installed. Xvfb is the extracted
`2:21.1.22-1ubuntu1.3` build from M11.4F.2, put first on `PATH` to imitate the
runner image, which has the same package preinstalled.

### 7.1 Static checks

| Check | Result |
| --- | --- |
| `yaml.safe_load` parses the workflow | pass |
| Job list | `lint`, `unit`, `packaging`, `noble-compatibility`, `graphical-webkit` |
| `on`, `permissions`, `concurrency`, `env` identical to `HEAD` | pass (compared as parsed objects) |
| Four existing jobs identical to `HEAD` | pass, all four |
| Only one job added, none removed | pass |
| `bash -n` on every `run:` block of the new job | pass, 4 blocks |
| `${{ secrets.* }}` present | none |
| `uses:` in the new job | only the pinned `actions/checkout` SHA |
| Upload, release or publish step | none |

### 7.2 Fault injection through the real step script

The step script was extracted from the YAML and run unchanged, with a stub
`cargo` and `RUNNER_TEMP` set, so the gates and the trap were exercised as
written.

| Case | Simulated output | Expected | Actual |
| --- | --- | --- | --- |
| valid | 37 `test … ok` lines, `37 test(s) passed`, status 0 | pass | exit 0, printed `37 of 37 passed` |
| wrong count | 36 lines, `36 test(s) passed`, status 0 | fail | exit 1, `expected 37 WebKit graphical tests to start, saw 36` |
| test failure | 36 ok + 1 `FAILED`, `1 test(s) failed`, status 1 | fail | exit 1, `the WebKit graphical suite exited with 1` |
| skipped | `graphical tests skipped`, status 0 | fail | exit 1, `the suite printed its skip line; --ignored did not take effect` |
| survivor | 37 ok plus a live `webkit_graphical` stub | fail | exit 1, `processes started by this job survived:` with the PID and path |

In all five cases Xvfb was started, and in all five Xvfb was gone afterwards
(`pgrep -a Xvfb` empty). The survivor case proves the identity probe works: an
earlier version matched the full name and missed it, because the kernel
truncates `comm` to 15 characters. That bug was found by this fault injection
and fixed before the real runs.

### 7.3 Real suite through the job script

| Run | Command | Count | Exit | Duration |
| --- | --- | --- | --- | --- |
| 1 | extracted step script, real `cargo`, `DISPLAY=:99` | 37 of 37 | 0 | 50 s |
| 2 | same | 37 of 37 | 0 | 71 s |

Both runs printed `number of screens: 1`, `dimensions: 1280x800 pixels`, and
`WebKit graphical suite: 37 of 37 passed`. Both left no Xvfb process. The
duration is capped by the suite's own waits; the second run was 21 s slower
with no failure, which is normal variance in page-load timing on this machine.

The earlier M11.4F.2 rehearsal measured 46.25 s and 47.23 s with the same
environment and command, so four consecutive passing runs now exist.

### 7.4 Xvfb identity fault injection (M11.4F.3B)

The cleanup block was extracted from the final step script and sourced by a
driver script, so the real `xvfb_identity` and `cleanup` code ran in every case.
Fixtures were disposable processes only: the extracted `Xvfb` binary on `:98`,
and two small compiled programs named `xvfb-reused` and `webkit_graphical`.

| Case | Setup | Expected | Actual |
| --- | --- | --- | --- |
| match | recorded exe equals `/proc/<pid>/exe` | may signal | exit 7 kept, Xvfb gone |
| gone | process killed before cleanup | no error | exit 1 kept, `PID … is already gone` |
| reused | PID now runs `xvfb-reused` | no signal, diagnostic | exit 4 kept, diagnostic, replacement alive |
| unreadable | zombie child: `kill -0` succeeds, exe unreadable | no signal, diagnostic | exit 5 kept, `current executable 'unreadable'` |
| failed test | suite status 2 before cleanup | status kept | exit 2, Xvfb stopped |
| mismatch + survivor | reused PID plus a live `webkit_graphical` | other cleanup still runs | exit 1, both `not signalling` and `survived` printed |

The replacement process was still running after cleanup in both the reuse and
the mismatch case, which is the proof that no signal reached it. The zombie in
the unreadable case was likewise left in place.

The four count gates were re-run through the complete, unchanged step script
with a stub `cargo`: 37 pass gives exit 0; 36 tests, one `FAILED`, and the skip
line each give exit 1. One real suite run through the same script gave 37 of 37
in 57 s, recorded `Xvfb <pid> executable: /tmp/xvfbroot/root/usr/bin/Xvfb`,
and left no Xvfb process.

## 8. Remaining hosted-runner uncertainties

1. No hosted run has happened. Everything above is local.
2. The GTK, libadwaita and WebKitGTK versions on the runner are whatever the
   Ubuntu archive serves on the day. The rehearsal used GTK 4.22.4,
   libadwaita 1.9.1 and WebKitGTK 2.52.6 on the same OS version, but not the
   same package versions the runner will install.
3. WebKit's sandbox under the runner's AppArmor policy is untested. If it
   fails, the usual symptom is a web-process crash at the first load.
4. The 20 s page-load budget on a loaded runner is untested. The local runs had
   margin, but the previous gate measured a 26 s stall when a portal-equipped
   session bus was present. The job starts no bus.
5. Rust 1.93.1 is installed by `rustup` at run time; the runner image currently
   ships a newer default toolchain, and the step asserts the pin before testing.
6. First hosted run cost is unmeasured: one compile of the test binaries plus
   the suite's 50 to 90 s.

## 9. Explicit statement on hosted execution

Hosted execution has **not** occurred. The workflow change is in the local
commit `75d400d` on `feat/phase-1-foundation`, with the identity correction in
the M11.4F.3B follow-up commit. Neither commit has been pushed, so GitHub has
never run the `graphical-webkit` job and it is not a required status check.

## 10. Files touched

| File | Change |
| --- | --- |
| `.github/workflows/ci.yml` | new `graphical-webkit` job, header comment corrected, `+219 / -4` in `75d400d`; Xvfb identity check added in the M11.4F.3B follow-up |
| `nexus/research/phase-2b.4/M11_4F_3_WEBKIT_GRAPHICAL_CI_IMPLEMENTATION_REPORT.md` | this report, new in `75d400d`, corrected in the M11.4F.3B follow-up |

Nothing else. Existing untracked reports are preserved.
