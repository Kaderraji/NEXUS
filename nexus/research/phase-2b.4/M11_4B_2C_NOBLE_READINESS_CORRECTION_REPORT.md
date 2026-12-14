# M11.4B.2C — Noble GUI Readiness and Shutdown Verification Correction

Date: 2026-12-14
Gate: M11.4B.2C
Scope: `.github/workflows/ci.yml`, job `noble-compatibility`, last step only.
Status: correction implemented and rehearsed locally; not committed, not pushed,
hosted CI not re-run.

## 1. Summary

The hosted run `49329365426` reached the last Noble step with a built, packaged,
installed and started application. The step then failed at `wmctrl -l` with
`Cannot get client list properties. (_NET_CLIENT_LIST or _WIN_CLIENT_LIST)`.

The corrected step:

1. waits (bounded) for the X server to accept connections before Openbox starts;
2. starts Openbox with its output copied into the Actions step log;
3. waits (bounded, 30 s) for real EWMH readiness on `:99`, checking the Openbox
   process and the root-window properties with `xprop`;
4. fails with diagnostics if readiness is not reached, and never continues to
   the shutdown checks;
5. keeps the launch, database-readiness, window-close, exit-code and
   surviving-process checks unchanged.

Local rehearsal of the full step on Ubuntu 24.04.5 passed three times out of
three. Four failure modes were injected and each failed within its bound with
actionable output.

## 2. Root-cause diagnosis

### 2.1 What the hosted log shows

From the failing step of run `49329365426`:

```text
1280 800
<timestamp>  INFO nexus::application: NEXUS starting
<timestamp>  INFO nexus::application: database ready schema_version=3
Cannot get client list properties.
(_NET_CLIENT_LIST or _WIN_CLIENT_LIST)
```

Step exit code 1. Nothing else was printed. The first line of the message ends
with a space; it is trimmed in the quotes above and below to keep the diff
clean.

### 2.2 Facts established from the workflow text

| Question | Answer |
| --- | --- |
| How is Xvfb started? | `Xvfb :99 -screen 0 1280x800x24`, output to `$RUNNER_TEMP/xvfb.log` |
| Which DISPLAY is used? | `export DISPLAY=:99` once, before every tool |
| How is Openbox installed and started? | `apt-get install openbox`; `openbox > "$RUNNER_TEMP/openbox.log" 2>&1 &` |
| Is Openbox supervised? | No. Its PID was not kept, its output was not shown, and it was never checked |
| Does Openbox publish EWMH properties? | Yes. Openbox 3.6.1 sets `_NET_SUPPORTING_WM_CHECK`, `_NET_CLIENT_LIST` and lists `_NET_CLIENT_LIST` in `_NET_SUPPORTED` |
| Do `wmctrl` and `xprop` use the same display? | Yes, both inherit `DISPLAY=:99` |
| Does the old script wait for Xvfb? | No. It started Xvfb and Openbox back to back, then used `sleep 3` |
| Does the old script wait for Openbox readiness? | No. It only waited for the application's database line |
| Where did Openbox output go? | Only to `$RUNNER_TEMP/openbox.log`, which is never uploaded or printed |

### 2.3 Controlled experiments on Ubuntu 24.04.5

All experiments ran in a disposable `ubuntu:24.04` container with Openbox
3.6.1, Xvfb, `wmctrl`, `xprop` and `xdotool`.

**Experiment 1 — Openbox started before the X server accepts connections.**
This is the only code path in the old step that can start Openbox before the X
server is listening, because the two are started back to back with no check.

```text
openbox exit=1
Openbox-Message: Failed to open the display from the DISPLAY environment variable.
...
Cannot get client list properties.
(_NET_CLIENT_LIST or _WIN_CLIENT_LIST)
wmctrl exit=1
_NET_SUPPORTING_WM_CHECK:  no such atom on any window.
```

This is byte-for-byte the error text that the hosted run printed.

**Experiment 2 — wrong DISPLAY.** With Openbox running on `:99`, `wmctrl -l`
with `DISPLAY=:96` prints:

```text
Cannot open display.
wmctrl exit=1
```

Different text. The hosted run did not see this, so the wrong-display
hypothesis is excluded.

**Experiment 3 — EWMH availability.** Openbox 3.6.1 on the same Noble image
publishes the required properties within the first second:

```text
_NET_SUPPORTING_WM_CHECK(WINDOW): window id # 0x20011f
_NET_CLIENT_LIST(WINDOW): window id #
_NET_SUPPORTED(ATOM) = _NET_SUPPORTING_WM_CHECK, ..., _NET_CLIENT_LIST, ...
_NET_WM_NAME(UTF8_STRING) = "Openbox"
```

So the window manager itself supports this step. No other window manager is
installed by the job.

**Experiment 4 — `xprop` exit status.** `xprop` exits 0 even when a property is
absent:

```text
_NET_SUPPORTING_WM_CHECK:  no such atom on any window.
exit=0
```

A readiness check therefore cannot rely on the exit code. The corrected step
checks the output text.

### 2.4 Conclusion

The evidence is consistent with one cause and inconsistent with the others:

| Candidate | Verdict |
| --- | --- |
| 1. Openbox never started or exited at startup | **Most likely.** Matches the exact error text and the absence of any EWMH property. `xdotool` proved the X server was up afterwards, so an Openbox that could not connect at start-up would leave exactly this state |
| 2. Openbox running but not initialised | Possible in principle but not after `sleep 3`; Openbox publishes its properties immediately |
| 3. Wrong DISPLAY queried | Excluded. That gives `Cannot open display.` |
| 4. EWMH absent or unavailable | Excluded. Openbox 3.6.1 publishes all required properties on this image |
| 5. Another Xvfb or window-manager issue | Not supported. `xdotool getdisplaygeometry` returned `1280 800` |

The one fact that cannot be confirmed is the content of `$RUNNER_TEMP/openbox.log`
for that run. It was never printed or uploaded, and the gate does not authorise a
re-run. That is the limitation this correction removes: the corrected step copies
the Openbox log into the step log, so the same failure can no longer be silent.

## 3. Exact workflow change

Only the last step of the `noble-compatibility` job changed.

```text
.github/workflows/ci.yml | 95 +++++++++++++++++++++++++++++++++++++++++++++---
1 file changed, 90 insertions(+), 5 deletions(-)
```

No other job, action, permission, secret, artifact or publication step changed.
The only `uses:` in the whole workflow is still
`actions/checkout@d23441a48e516b6c34aea4fa41551a30e30af803`.

The replaced fragment was:

```yaml
          Xvfb :99 -screen 0 1280x800x24 > "$RUNNER_TEMP/xvfb.log" 2>&1 &
          eval "$(dbus-launch --sh-syntax)"
          openbox > "$RUNNER_TEMP/openbox.log" 2>&1 &
          sleep 3
          xdotool getdisplaygeometry
```

The new step body is:

```yaml
      - name: Launch, reach the ready state and shut down cleanly
        run: |
          set -euo pipefail
          export DISPLAY=:99
          xvfb_log="$RUNNER_TEMP/xvfb.log"
          openbox_log="$RUNNER_TEMP/openbox.log"
          log="$RUNNER_TEMP/nexus-launch.log"

          Xvfb :99 -screen 0 1280x800x24 > "$xvfb_log" 2>&1 &
          xvfb_pid=$!

          # Wait for the X server to accept connections before starting the
          # window manager. Openbox exits at once when it cannot connect, and
          # then no EWMH properties appear on the root window.
          display_ready=0
          for _ in $(seq 1 60); do
            if xdotool getdisplaygeometry > /dev/null 2>&1; then display_ready=1; break; fi
            kill -0 "$xvfb_pid" 2>/dev/null || break
            sleep 0.5
          done
          if [ "$display_ready" -ne 1 ]; then
            {
              echo "Xvfb did not become ready on $DISPLAY"
              cat "$xvfb_log" || true
            } >&2
            exit 1
          fi
          xdotool getdisplaygeometry

          eval "$(dbus-launch --sh-syntax)"

          # The temporary directory is not uploaded, so the window-manager log
          # must also appear in the step log.
          openbox > >(tee "$openbox_log") 2>&1 &
          wm_pid=$!

          # Bounded wait for EWMH readiness on the same DISPLAY that wmctrl
          # uses. xprop exits 0 even when a property is absent, so the output
          # text is checked.
          wm_ready=0
          wm_deadline=$((SECONDS + 30))
          while [ "$SECONDS" -lt "$wm_deadline" ]; do
            if ! kill -0 "$wm_pid" 2>/dev/null; then
              echo "openbox exited before it published its window-manager properties" >&2
              break
            fi
            wm_check="$(xprop -root _NET_SUPPORTING_WM_CHECK 2>/dev/null || true)"
            client_list="$(xprop -root _NET_CLIENT_LIST 2>/dev/null || true)"
            supported="$(xprop -root _NET_SUPPORTED 2>/dev/null || true)"
            if grep -q 'window id # 0x' <<< "$wm_check" &&
               grep -q 'WINDOW' <<< "$client_list" &&
               grep -qE '(^|[ ,])_NET_CLIENT_LIST([ ,]|$)' <<< "$supported"; then
              wm_ready=1
              break
            fi
            sleep 0.5
          done
          if [ "$wm_ready" -ne 1 ]; then
            {
              echo "the window manager did not become EWMH-ready on $DISPLAY within 30 s"
              echo "DISPLAY=$DISPLAY"
              if kill -0 "$wm_pid" 2>/dev/null; then
                echo "openbox process $wm_pid is alive"
                ps -o pid,ppid,stat,etime,cmd -p "$wm_pid" || true
              else
                echo "openbox process $wm_pid is not running"
              fi
              echo "--- openbox log ---"
              cat "$openbox_log" || true
              echo "--- root window properties ---"
              xprop -root || true
              echo "--- xvfb log ---"
              cat "$xvfb_log" || true
            } >&2
            exit 1
          fi
          echo "window manager ready: ${wm_check#*# }"

          nexus > "$log" 2>&1 &
          app=$!
          ready=0
          for _ in $(seq 1 60); do
            if [ -f "$log" ] && grep -q 'database ready' "$log"; then ready=1; break; fi
            kill -0 "$app" 2>/dev/null || break
            sleep 1
          done
          if [ "$ready" -ne 1 ]; then
            echo "startup did not reach the database-ready state" >&2
            cat "$log" >&2 || true
            exit 1
          fi
          grep 'NEXUS starting' "$log"
          grep 'database ready' "$log"

          # Bounded wait for the managed window before the close request.
          window=0
          for _ in $(seq 1 30); do
            clients="$(wmctrl -l 2>/dev/null || true)"
            if grep -q 'NEXUS' <<< "$clients"; then window=1; break; fi
            kill -0 "$app" 2>/dev/null || break
            sleep 1
          done
          if [ "$window" -ne 1 ]; then
            {
              echo "the NEXUS window did not appear in the window-manager client list"
              wmctrl -l || true
              cat "$log" || true
            } >&2
            exit 1
          fi
          wmctrl -l
          wmctrl -c 'NEXUS'
          for _ in $(seq 1 30); do
            kill -0 "$app" 2>/dev/null || break
            sleep 1
          done
          set +e
          wait "$app"
          code=$?
          set -e
          cat "$log"
          if [ "$code" -ne 0 ]; then
            echo "the application exited with $code after a window close" >&2
            exit 1
          fi
          # The stderr log layer writes ANSI colour codes, so the shutdown line
          # is not a plain substring. Strip the codes before matching it.
          sed -e 's/\x1b\[[0-9;]*m//g' "$log" | grep -q 'NEXUS exited exit_code=ExitCode(0)'
          if pgrep -x nexus >/dev/null; then
            echo "a nexus process survived the shutdown" >&2
            pgrep -af nexus >&2
            exit 1
          fi
          echo "clean startup and clean shutdown on Noble"
```

The `sleep 3` is gone. `xdotool getdisplaygeometry` is still printed, so the
display geometry stays visible in the log.

## 4. Readiness design and timeout bounds

| Check | Method | Bound | On expiry |
| --- | --- | --- | --- |
| X server accepts connections | `xdotool getdisplaygeometry`, every 0.5 s | 60 iterations (about 30 s), or at once if `Xvfb` exits | Prints `Xvfb did not become ready` and the Xvfb log, exits 1 |
| Openbox process alive | `kill -0 "$wm_pid"` before every poll | Immediate | Prints `openbox exited before it published its window-manager properties`, then the full diagnostics, exits 1 |
| EWMH root properties | `xprop -root _NET_SUPPORTING_WM_CHECK`, `_NET_CLIENT_LIST`, `_NET_SUPPORTED` | Wall-clock 30 s (`SECONDS`) | Prints DISPLAY, process status or `ps` line, Openbox log, all root properties, Xvfb log; exits 1 |
| Database ready | existing `grep 'database ready'`, every 1 s | 60 iterations | Existing behaviour, unchanged |
| Window in client list | `wmctrl -l` text, every 1 s | 30 iterations | Prints client list and application log, exits 1 |
| Application exits after close | existing `kill -0` loop and `wait` | 30 iterations | Existing behaviour, unchanged |
| Exit code zero | existing `$code -ne 0` check | Immediate | Existing behaviour, unchanged |
| Shutdown log line | existing ANSI-stripped `grep` | Immediate | Existing behaviour, unchanged |
| No surviving process | existing `pgrep -x nexus` | Immediate | Existing behaviour, unchanged |

Design notes:

- Readiness is tested directly; there is no fixed delay.
- `xprop` returns 0 for a missing property, so the check tests the output text.
- The `_NET_SUPPORTED` check uses a pattern that does not match
  `_NET_CLIENT_LIST_STACKING`.
- The Openbox command line is `openbox > >(tee "$openbox_log") 2>&1 &`, so
  `$!` is the Openbox PID (not `tee`) and the log appears in the step log while
  it is also kept in the temporary directory.
- Diagnostics are grouped and sent to stderr, so their order in the Actions log
  is the real order.
- A readiness failure always exits 1 before the application is started, so the
  shutdown checks can never run against a display without a window manager.

## 5. Successful complete Noble rehearsal

Environment: `docker run ubuntu:24.04` → `Ubuntu 24.04.5 LTS`, Openbox 3.6.1,
Xvfb and the Noble runtime libraries. The application used was the installed
`nexus-desktop 0.1.0-5` package, so `/usr/bin/nexus` is the package binary.
The step script was extracted from `.github/workflows/ci.yml` with PyYAML, so
the lines run are the lines in the file.

Full output of the final run (abridged only where the application repeats its
startup log):

```text
1280 800
Openbox-Message: Unable to find a valid menu file "/var/lib/openbox/debian-menu.xml"
window manager ready: 0x40011f
<ts>  INFO nexus::application: NEXUS starting version="0.1.0" data_dir=/root/.local/share/nexus
<ts>  INFO nexus::application: database ready schema_version=3
0x00200004  0 b1c04919d0fa NEXUS
<ts>  INFO nexus::application: NEXUS shutting down
<ts>  INFO nexus::application: NEXUS exited exit_code=ExitCode(0)
clean startup and clean shutdown on Noble
STEP EXIT: 0 ELAPSED: 4s
no surviving nexus
```

Repeated three times after a full reset of the display, window manager and
application state:

| Run | Exit | Elapsed | `window manager ready` | `clean startup and clean shutdown` | Surviving `nexus` |
| --- | --- | --- | --- | --- | --- |
| 1 | 0 | 3 s | yes | yes | no |
| 2 | 0 | 4 s | yes | yes | no |
| 3 | 0 | 3 s | yes | yes | no |

Each run covered, in order: Xvfb start, X readiness, Openbox start, EWMH
readiness, application launch, database-ready line, window in the client list,
`wmctrl -c 'NEXUS'`, zero exit code, shutdown log line, no surviving process.

## 6. Negative tests

Each case used the same extracted step with a `PATH` shim that replaced one
component. The display, state and application were reset before every case.

| Case | Injected fault | Exit | Elapsed | Reached shutdown checks | Diagnostics |
| --- | --- | --- | --- | --- | --- |
| A | `openbox` unavailable (prints a message, exits 1) | 1 | 2 s | No; `nexus` never started | `openbox exited before it published...`, `openbox process <pid> is not running`, Openbox log, root properties, Xvfb log |
| B | `openbox` alive but never EWMH-capable | 1 | 30 s | No; `nexus` never started | `the window manager did not become EWMH-ready on :99 within 30 s`, `openbox process <pid> is alive` with its `ps` line, Openbox log, root properties |
| C | Openbox terminated 0.2 s after start | 1 | 1 s | No; `nexus` never started | `openbox exited before it published...`, `openbox process <pid> is not running` |
| D | `Xvfb` cannot start | 1 | 0 s | No; `nexus` never started | `Xvfb did not become ready on :99`, simulated Xvfb error |

Case B is the bound check: 30 s wall clock, exit 1, and the step stops before the
application starts. No case treated a missing EWMH property as success.

## 7. Regression results

Run on the host, not in the container:

| Check | Command | Result |
| --- | --- | --- |
| Rust tests | `cargo test --locked` in `nexus/` | 233 passed, 0 failed |
| Skips | same | `chromium_graphical: 27` and `webkit_graphical: 37` graphical tests skipped (need a display and a real browser session) |
| Provenance suite | `make prov-test` | 61 passed, 0 failed, 0 skipped |
| Release entry point | `make prov-test` | 44 passed, 0 failed, 0 skipped |
| Package builder | `make prov-test` | 56 passed, 1 skipped — `non-English locale changelog -- no non-English locale is installed` |
| Whitespace | `git diff --check` | exit 0, no output |
| YAML parse | PyYAML `safe_load` | OK; 4 jobs (`lint`, `unit`, `packaging`, `noble-compatibility`) |
| Shell syntax | `bash -n` on every `run` block of all jobs | 0 failures |
| Workflow structure | PyYAML assertions | `ubuntu-24.04`, `timeout-minutes: 40`, 12 steps, one `uses:` (checkout), no `upload-artifact`, no secret use |

The package-builder skip count differs from hosted CI (2 there, 1 here) because
the cross-filesystem staging test passes on this host. The reason string is the
existing one.

## 8. Remaining limitations

- No hosted run was made. The gate forbids pushing or triggering CI, so this
  report shows local rehearsal only. The corrected step has not yet run on a
  GitHub-hosted runner.
- The hosted `openbox.log` from run `49329365426` was never captured, so the
  exact exit reason of that Openbox process cannot be proven. The diagnosis
  rests on the error text matching the "window manager absent on the queried
  display" signature exactly, and on the exclusion of the other candidates.
  The corrected step prints that log on every run, so the next occurrence is
  diagnosable.
- The rehearsal used the installed `nexus-desktop 0.1.0-5` package, not a
  package built from HEAD. The startup and shutdown code path is the same, and
  the changed lines are workflow lines only.
- The step assumes a display that nothing else uses. That holds on a fresh
  hosted runner. A stale X server on `:99` would pass the X readiness check; it
  would also fail the EWMH check loudly if no window manager were attached.
- The local host has no `actionlint`; workflow validation used PyYAML,
  `bash -n` and structural assertions.

## 9. Final Git state

```text
HEAD:   fd7ed0f ci: add Ubuntu Noble compatibility job
branch: feat/phase-1-foundation (no new commit)
staged: none
```

`git status`:

```text
 M .github/workflows/ci.yml
?? nexus/research/phase-2b.4/... (the 18 existing untracked reports, unchanged)
?? nexus/research/phase-2b.4/M11_4B_2C_NOBLE_READINESS_CORRECTION_REPORT.md (this report)
```

No commit, no push, no hosted re-run, no merge, no tag, no signing, no
publication. No file outside `.github/workflows/ci.yml` was modified; this
report is new and uncommitted. All existing untracked reports are preserved.
