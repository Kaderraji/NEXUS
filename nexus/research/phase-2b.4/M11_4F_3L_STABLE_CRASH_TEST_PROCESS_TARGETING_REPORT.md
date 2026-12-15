# NEXUS M11.4F.3L Stable WebKit Crash-Test Process Targeting Report

Date: 2026-12-15
Scope: narrow correction to the crash-test process targeting in
`nexus/tests/webkit_graphical.rs`. No production code, workflow, timeout,
retry, 37-test gate, GLib handling, PR, tag or remote branch was changed.

## 1. Incident and root cause addressed

Hosted run `49525977834` failed in
`a_crashed_web_process_is_detected_and_recovered_without_losing_the_profile`
under commit `2d2b4c0`:

- First target snapshot: 8 `WebKitWebProcess` descendants.
- `kill_web_processes()` then took a second, fresh snapshot and killed 9.
- The UI process aborted with `SIGABRT` 8 ms after the kill report.
- GLib reported `Connection: failed to receive credentials`, matching
  WebKitGTK bug 305344 in `ProcessLauncher::launchProcess`.

The destructive helper rescanned `/proc` at kill time. Any WebKit process
that appeared between the two scans was added to the kill set. A process
still completing its launch handshake could be killed before sending its
Unix-socket credential byte, and WebKitGTK treats that launch failure as
fatal to the UI process.

Remaining uncertainty: the log does not name the ninth PID or prove its
role. The fix removes the rescan and the destructive handling of any PID
outside the authoritative snapshot. It does not claim to prove that a
snapshot target has finished launching.

## 2. Implementation and guarantees

Changes are confined to the process helpers and the crash-test call site in
`nexus/tests/webkit_graphical.rs`.

### Authoritative snapshot

`web_process_targets()` is now the only builder of the destructive target
set. It:

- Takes one `/proc` process-table snapshot.
- Keeps only descendants of the test process whose command line contains
  `WebKitWebProcess`.
- Records PID, parent PID, command line and Linux process start time from
  field 22 of `/proc/<pid>/stat`.
- Parses start time after the last `)` in the `stat` line, so spaces or
  parentheses in the command name are safe.
- Skips a PID with a diagnostic when it is gone or its start time is
  unreadable.
- Orders targets deepest-first. Killing a bwrap parent first reparents its
  children; deepest-first keeps the remaining targets owned by the test
  process when each one is validated. Observed on the first local run:
  without this ordering, only the outer bwrap wrapper was signaled and the
  test failed because the reparented children were rejected.

### Signal validation

`signal_web_process_targets()` iterates only over the supplied snapshot. It
never scans `/proc` for additional targets. Immediately before each signal
it checks the target's current identity and rejects it diagnostically if:

- the PID or start time is invalid (`Invalid`);
- the process is gone (`Gone`);
- the start time changed, the process is no longer a descendant of the test
  process, or its command line no longer contains `WebKitWebProcess`
  (`IdentityChanged`).

Only an unchanged target is signaled with `kill -9`. A failed signal is
recorded and not retried. An empty target list returns an empty report and
signals nothing.

The existing `kill_web_processes()` helper now uses the same snapshot and
validation path. The unrelated crash-banner test keeps its call and
assertions unchanged.

### What the identity model guarantees

- The target set is fixed once per crash test. A process that appears later
  is never signaled, even if it matches the command-line filter.
- Start time plus descendant and command-line checks protect against
  signaling a PID that is now a replacement process.
- The model does not claim that two equal snapshots prove a process has
  finished launching. It guarantees membership and observed identity only.
- A small check-to-signal race remains between the final `/proc` read and
  `kill -9`. Linux pidfd signaling is not used because this change is
  restricted to the test file and no new dependencies are authorized.

## 3. Regression tests and fault injection

An internal deterministic test, `process_targeting_regression_checks`, was
added to the test harness with the internal flag. It is excluded from the
normal 37-test selection and is run directly with `--exact`. It uses a fake
process inspector and a recorded signal callback; no sleeps are used.

Cases covered:

1. A process present in the inspector but absent from the authoritative
   snapshot is not signaled; the stable target is signaled.
2. A PID that disappears before signaling is rejected as `Gone` and nothing
   is signaled.
3. A reused PID with a different start time is rejected as
   `IdentityChanged` and nothing is signaled.
4. A non-descendant process and a process whose command line is not
   `WebKitWebProcess`, even with the same start time, are rejected and not
   signaled.
5. Two unchanged targets are both signaled.
6. An empty target list signals nothing.
7. Invalid PID/start-time targets are rejected as `Invalid` and signal
   nothing.
8. Descendant depth returns the correct depth and rejects an unknown parent.
9. The `/proc/<pid>/stat` parser reads field 22 correctly with spaces in the
   command name and rejects incomplete lines.

Result: `1 test(s) passed`, exit 0.

## 4. Targeted repeated runs

Command under the existing serial harness (with Xvfb on `DISPLAY=:99`,
`WEBKIT_DISABLE_DMABUF_RENDERER=1`, no D-Bus session bus and no Wayland):

```text
cargo test --locked --test webkit_graphical -- --ignored --exact \
  a_crashed_web_process_is_detected_and_recovered_without_losing_the_profile \
  --test-threads=1
```

Result: **10 of 10 runs passed**, exit 0.

Each run captured diagnostics for PID, parent PID, command line and start
time. The local snapshot had three targets: one inner `WebKitWebProcess`
and two bwrap wrappers. In every run:

- The inner `WebKitWebProcess` was signaled (1 signaled).
- The two bwrap wrappers exited after the child and were skipped as
  `Gone` (2 rejected).
- No extra process was signaled; 0 signal failures.
- `reload_after_crash revived=true` appeared and the test passed.
- No credential error, GLib fatal error, or SIGABRT occurred.

The first local attempt before deepest-first ordering failed with only one
wrapper signaled and two reparented children rejected. That failure is
preserved here as part of the validation history.

## 5. Full suite 37/37

Ran the unmodified workflow step script against local Xvfb with
`WAYLAND_DISPLAY` removed, using the exact 37-test gate:

```text
WebKit graphical suite: 37 of 37 passed in 53s
```

- Exact summary line present: `37 test(s) passed`.
- 37 tests started; 0 failed; 0 skipped.
- Exit status 0; suite exit 0.
- No `FAILED`, GLib fatal credential error, or SIGABRT.
- The crash test snapshot had 12 targets: 4 inner WebKit processes and 8
  bwrap wrappers; 4 signaled, 8 rejected as `Gone`, 0 signal failures.
- The fresh-banner crash test also passed through the same helper.

The local host has no system Xvfb package. Validation used the extracted
Xvfb binary at `/tmp/xvfbroot/root/usr/bin/Xvfb`, as in earlier local gates.
The workflow script was executed unchanged; no package ownership version is
available for that local binary, which is expected.

## 6. Cleanup evidence

- The workflow cleanup printed no `cleanup:` error line and no survivor list.
- No `Xvfb`, `WebKitWebProcess`, `webkit_graphical` or bwrap WebKit process
  remained after the targeted loop or the full-suite run.
- The temporary local Xvfb process was stopped explicitly after the
  targeted loop.

## 7. Checks and limitations

- `make app-fmt app-lint`: both reported `SKIPPED` because rustfmt and
  clippy are not installed on this host. Style was checked by reviewing the
  diff; no formatter or Clippy result is claimed.
- `git diff --check`: passed.
- `cargo test --locked --test webkit_graphical ...`: compiled and passed.
- Only `nexus/tests/webkit_graphical.rs` changed in tracked code. The report
  file is the only added document.
- No production Rust code, workflow, timeout, retry, GLib error handling,
  PR metadata, branch protection, tag or remote branch was changed.

## 8. Final verdict

- Snapshot targeting correction: **PASS**.
- Deterministic regression checks: **PASS**.
- Targeted crash test repeated runs: **PASS** (10/10).
- Full graphical suite exact 37-test gate: **PASS** (37/37).
- Process cleanup: **PASS** (no survivors, no cleanup error output).
- Formatter/linter execution: **NOT RUN** (tools not installed locally).
- Hosted verification: **NOT AUTHORIZED / NOT RUN**.
- PR, tag, release and remote state: **UNTOUCHED**.
