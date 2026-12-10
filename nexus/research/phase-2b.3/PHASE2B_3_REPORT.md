# Phase 2B.3 — Chromium-Family External Runtime Integration

Date: 2026-12-10
Branch: `feat/phase-1-foundation`
Status: complete, uncommitted (the phase forbids commits)

> **Correction addendum (Phase 2B.3.1).** Addendum A (§17) supersedes the
> window-close mapping stated in §1 item 5, §8 and §10 of this report: a window
> that disappears while the Chromium main process is still alive is `Idle`, not
> `Unloaded`. The original evidence below is left exactly as measured; §17 is the
> correction of record.

---

## 1. Executive summary

NEXUS can now register an application with the Chromium engine and open it in a
real Google Chrome or Brave Browser window, with a profile of its own, and track
that window's lifecycle without embedding Chromium and without touching the
user's own browser profile.

The work splits into five pieces:

1. **Discovery** (`src/chromium/discovery.rs`) — installed Chrome and Brave are
   found through `PATH` and distribution paths, resolved to canonical paths, and
   queried for a version with a bounded subprocess. Nothing is installed.
2. **Launch** (`src/chromium/mod.rs`, `launch_args`) — a validated URL and a
   dedicated profile become an argument vector, never a shell string:
   `--user-data-dir=<profile> --app=<url> --ozone-platform=x11 --no-first-run
   --no-default-browser-check`.
3. **Process identity** (`src/chromium/process.rs`) — the runtime is identified by
   the profile marker in the raw `/proc/<pid>/cmdline`, the browser binary on
   `/proc/<pid>/exe`, and the process start time, not by the child PID that
   `spawn()` returned.
4. **Window attribution** (`src/chromium/x11.rs`) — `_NET_WM_PID` is matched
   against the *verified* main process, together with `WM_CLASS` and
   `_NET_WM_WINDOW_TYPE_NORMAL`. `Active` is recorded only after that chain
   succeeds.
5. **Lifecycle integration** — `Launching → Active` on attribution,
   `Active → Unloading → Unloaded` on a normal close, `Crashed` plus explicit
   recovery on an abrupt end, and no automatic retries.

Verified on the real session display (XWayland `:0`, GNOME window manager) and
under a nested X server (`:98`): 7 graphical Chromium tests pass in both
environments, 8 WebKitGTK graphical tests still pass, and 117 headless tests
pass. No browser installation, sandbox change, remote-debugging port, profile
deletion or process-wide termination exists anywhere in the code.

What was **not** achieved, and is documented in §14: native Wayland window
attribution, an in-app "close window" action, and crash-durability guarantees for
Chromium's batched cookie/`localStorage` writes.

---

## 2. Architecture inspected

Before any change, the existing implementation was read rather than assumed:

| Area | File | What it established |
| --- | --- | --- |
| Engine selection | `src/models/app.rs` | `BrowserEngine::{WebKit, Chromium, Auto}` already existed; `Chromium` was a stored preference only |
| Registry | `src/core/app_registry.rs` | one profile per application, engine change allocates a **new** profile, deletion never touches profile data |
| Profiles | `src/profiles.rs` | profile roots are `<data>/profiles/<uuid>/`, `0700`, with `owner.json` `0600`; foreign/corrupt roots are refused |
| Lifecycle | `src/core/lifecycle.rs` | the transition table used unchanged; `Error → Launching` is the only exit from `Error` |
| WebKit runtime | `src/webkit.rs` | per-app `NetworkSession` + `WebView`, engine dir `<profile>/webkit/` |
| Window | `src/ui/app_window.rs` | one native window per application, generation guard against stale signals |
| Launch flow | `src/ui/dashboard.rs` | the dashboard's Open button called `WindowManager::present` directly |
| Docs | `docs/ARCHITECTURE.md`, `docs/LIFECYCLE.md`, `docs/DATABASE.md` | matched the code, with `Chromium` listed as unimplemented |

`Auto` resolves to WebKit at launch (Phase 2B.2 behaviour, re-read from the
running code, not from the report). This phase leaves that rule untouched: the
brief does not authorise redefining `Auto`.

The architecture report was treated as a starting point only. Two decisions in
it did not survive contact with the implementation (see §5 and §6).

---

## 3. Browser discovery

`discovery::discover_in(brand, &Search)`:

* searches `executable_names()` (`google-chrome`, `google-chrome-stable` /
  `brave-browser`, `brave-browser-stable`) in every `PATH` entry, then in
  `/usr/bin`, `/usr/local/bin`, `/snap/bin`, then the distribution paths
  (`/opt/google/chrome/google-chrome`, `/opt/brave.com/brave/brave`,
  `/snap/bin/brave`);
* requires a regular file with an execute bit, resolves it with
  `fs::canonicalize`;
* runs `<exe> --version` with a **3 s** deadline (`src/chromium/exec.rs`), reads
  stdout (stderr if stdout is empty), and extracts the trailing dotted-numeric
  token;
* identifies the product from the output (`Brave` / `Chrome`); a plain
  `Chromium` build is **not** accepted as either brand.

Failure kinds are distinct and actionable: `NotFound(brand)`, `NotExecutable`,
`VersionFailed`, `WrongBrowser`, and `NoneAvailable` with both browsers' reasons.
`describe()` appends the searched locations and the sentence "NEXUS does not
install browsers".

**Selection policy (deterministic):** Chrome, then Brave, used once when a
profile has no recorded browser. After the first successful launch the choice is
written to `<profile>/chromium/browser.json` (`0600`, schema 1: brand, executable,
version, timestamp) and reused. If the recorded executable disappears,
`verify_recorded` fails with a message that names the recorded path and says NEXUS
does not switch browsers automatically — a Chrome update cannot silently move an
application's data into Brave.

Measurements on this host:

```
google-chrome -> /usr/bin/google-chrome (wrapper) -> /opt/google/chrome/chrome
                 "Google Chrome 158.0.8127.107 "
brave-browser -> /usr/bin/brave-browser (wrapper) -> /opt/brave.com/brave/brave
                 "Brave Browser 158.1.100.62"
```

The wrapper is what NEXUS launches (it is the supported entry point); the
canonical path is kept for reporting.

---

## 4. Launch configuration

`launch_args(user_data_dir, url)` returns exactly five arguments:

| Argument | Why |
| --- | --- |
| `--user-data-dir=<profile>/chromium` | the application's own profile; never `~/.config/google-chrome`, never another application's |
| `--app=<url>` | the registered address, one argument; validated as absolute `http`/`https` with a host before the browser exists |
| `--ozone-platform=x11` | approved X11/XWayland mode; the only reason window attribution is possible |
| `--no-first-run` | suppresses first-run UI that would open unrelated windows |
| `--no-default-browser-check` | suppresses the default-browser prompt |

Not present, and asserted absent by tests: `--remote-debugging-port`,
`--no-sandbox`, `--disable-web-security`, per-window size overrides, or any flag
that relaxes Chromium security. The URL is never split: a URL such as
`https://example.com/?q=$(touch /tmp/pwned)&next=1` becomes one argument, and
`std::process::Command` is used with no shell anywhere in the crate.

The browser profile directory is created `0700` inside the existing profile root
(`ChromiumProfile::prepare`), which itself is verified against its UUID, its
`owner.json` and the application that owns it. `browser.json` is written
atomically (`0600`).

---

## 5. Process identity and monitoring

### What the platform actually does

Two findings from probing `/proc` changed the design:

1. **Brave's wrapper does not `exec`.** `/usr/bin/brave-browser` runs
   `"$HERE/brave" "$@" || true`, so a `/bin/bash` process lives for the whole
   session with the same `--user-data-dir` argument. The initial `Child` PID is a
   shell, and its exit status is masked by `|| true`. Chrome's wrapper does
   `exec`, so there the child *is* the browser.
2. **Chromium rewrites its command line.** `/proc/<pid>/cmdline` for a running
   Chrome contains **no NUL bytes**; separators are replaced by spaces so `ps`
   shows one readable line. Splitting on NUL yields a single "argument", and
   splitting on spaces would break a profile path that contains a space.

### Identity model

```text
application (UUID)
  └─ profile (UUID) ── <data>/profiles/<uuid>/chromium     ← --user-data-dir marker
       └─ browser main process:
            cmdline contains the exact marker           (raw-byte match)
            AND no --type= token                        (not zygote/renderer/gpu/utility)
            AND /proc/<pid>/exe basename is chrome|brave (not the wrapper shell, not crashpad)
            AND start_ticks = /proc/<pid>/stat field 22  (PID-reuse defence)
```

Marker matching (`process::uses_profile`) works on the raw bytes with
token-boundary rules, accepts both NUL- and space-separated command lines, and
rejects a *prefix* of another profile (`/profiles/ab` vs `/profiles/abc`). An
ordinary user browser is never matched: its `--user-data-dir` is
`~/.config/google-chrome` (or Brave's equivalent), which is not a NEXUS profile.

`is_alive()` also treats a **zombie** as gone. A browser NEXUS spawned stays a
zombie in `/proc` until it is reaped, and treating that as "still running" is
exactly what made the first crash test report `Unloaded`.

### Monitoring

One dedicated worker thread (`nexus-chromium`) handles discovery, `/proc` scans,
X11 queries and `spawn`. It is driven by explicit requests from the GLib main
context — it never polls by itself:

* a 250 ms timer on the main context drains worker responses;
* every fourth tick (≈1 s) sends one scan while a runtime is tracked;
* the scan is skipped while a previous one is in flight, so scans cannot pile up.

The main thread therefore never reads `/proc` or runs an X tool. Detection
latency is the scan interval: window appearance and disappearance are observed
within ~1–1.25 s. Measured in the graphical suite: kill → `Crashed` in
**1.03 s**; recovery launch → `Active` in **1.15 s**.

### Monitored events

| Evidence | Meaning |
| --- | --- |
| main process alive, no window yet | still launching (until the 15 s deadline) |
| main process alive, window attributed | `Active` |
| window gone, main process alive for two scans | window closed, browser may still run → `Unloaded` |
| main process gone | classified by exit status / singleton lock (§8) |
| no window within 15 s | `Error`; the process is **not** stopped |

---

## 6. XWayland window attribution

### Implementation choice

Attribution is done with `xwininfo -root -tree` and
`xprop -id <win> _NET_WM_PID WM_CLASS _NET_WM_WINDOW_TYPE`, run as bounded
subprocesses (3 s deadline) with an argument vector.

This was a deliberate trade-off. Binding Xlib in-process would be faster, but
Xlib's error handler is **process-global**: `BadWindow` on a window that closes
between the tree walk and the property query reaches the default handler, which
terminates the process. GTK already owns that handler for its own display, so a
second raw Xlib connection inside NEXUS could kill the application during a
normal race. Helper processes contain that failure: a window that disappears
mid-query produces one failed `xprop`, which the scanner skips.

The cost is a documented runtime dependency on `x11-utils` (present on every
desktop install and on this host). It is stated in §14 and in the module docs.

### Attribution chain

```text
app UUID → profile UUID → <profiles>/<uuid>/chromium
   → --user-data-dir in /proc/<pid>/cmdline → verified browser main process
   → _NET_WM_PID on an X11 window → WM_CLASS matches brand → window type NORMAL
   → managed window of this application
```

`WM_CLASS` alone is not unique (two applications may run the same browser) and
`_NET_WM_PID` alone proves only which process drew the window, so both are used
**after** the PID has been matched to the expected profile marker. Helper windows
are excluded by `_NET_WM_WINDOW_TYPE_NORMAL` (with a size fallback): each Chrome
instance keeps an unmapped 10×10 InputOnly window with the same PID and class,
and a test asserts it is not attributed.

The scanner does not depend on EWMH `_NET_CLIENT_LIST`: it walks the whole window
tree, so it works with no window manager (the nested X server used in testing) and
with GNOME's reparenting frame windows (the live XWayland session).

### Results

* **Nested X server (`:98`, no WM):** window `0x200002`, `WM_CLASS`
  `("127.0.0.1" "Google-chrome")`, `_NET_WM_PID` = main PID, type NORMAL →
  attributed.
* **Live XWayland (`:0`, GNOME/Mutter):** all 7 graphical tests pass, including
  attribution, multiple windows, crash and recovery.
* **Brave:** `WM_CLASS` `("127.0.0.1" "Brave-browser")`, same chain, attributed;
  the wrapper shell is not the runtime identity.
* **No `DISPLAY`:** `X11Error::NoDisplay`; the launch still happens but no window
  can be attributed, so the application reaches `Error` after the startup
  deadline with an explanatory message. Native Wayland is explicitly unsupported.

### Window closure

A normal close is initiated in the browser (the user clicks the window's close
button). NEXUS **never** sends X11 events and never terminates a process; it
observes the result. The probe in this phase confirmed that sending
`WM_DELETE_WINDOW` directly to the client window closes exactly that window (used
by the test suite only), but that capability was deliberately not built into the
application: closing from NEXUS would be a new lifecycle action with no UI yet,
and every avoided code path is one that cannot close the wrong window.

---

## 7. Singleton handling

`launch_externally` performs, before spawning:

1. profile preparation and validation (existing profile root rules);
2. a `/proc` scan for a main process carrying the exact profile marker;
3. if such a process exists, an X11 query for its attributable windows:
   * **window found** → adopt it: no spawn, lifecycle moves to `Active`, and the
     outcome is logged as "adopting an existing browser window";
   * **no window** → refuse with: *"…is already running with this application's
     profile (pid N), but NEXUS could not find a window it can attribute to it.
     NEXUS will not start a second instance and will not stop that process."*
4. otherwise spawn once.

A successful `spawn()` is never treated as proof of a new runtime: Chrome's
singleton joins an existing instance, which was observed directly (a second launch
with the same profile opened a second window in the *same* main process, and the
second wrapper exited). The test suite asserts that opening an application twice
leaves exactly one browser main process.

`SingletonLock` is read, never written or deleted. A stale lock (dead PID) is left
in place; Chromium recovers it itself, which the crash test demonstrates by
relaunching successfully over the lock left by `SIGKILL`.

---

## 8. Lifecycle mapping

### Launch entry (`chromium::entry_transitions`)

| Stored state | States recorded before launching |
| --- | --- |
| `Installed`, `Unloaded`, `Error` | `Launching` |
| `Crashed` | `Recovering` |
| `Active`, `Idle` (row claims a runtime that this NEXUS process does not track) | `Crashed`, then `Recovering` |
| `Launching`, `Recovering` (stale, from a killed NEXUS) | none — resume in place |
| `Unloading` | refused |

### Semantics

| Transition | Evidence |
| --- | --- |
| `Launching → Active` | a window was attributed to the verified main process |
| `Launching/Recovering → Error` | discovery/launch failure, browser exit before a window, or 15 s without a window |
| `Active → Unloading → Unloaded` | the window disappeared and the browser shut down normally |
| `Active → Crashed` | the browser ended abruptly |
| `Crashed → Recovering → Active/Error` | explicit user recovery only |

`Active` is never recorded merely because a process spawned. `Idle` is unused for
Chromium: an external browser window cannot report focus loss to NEXUS without
polling the X server for focus state, which this phase does not add.

### Normal close vs crash

```text
windows gone
   ├─ main process alive (not zombie) for 2 scans → Unloaded ("browser may still run")
   └─ main process gone
        ├─ child status = signal or non-zero  → Crashed
        ├─ SingletonLock still present        → Crashed
        └─ otherwise                          → Unloaded
```

The lock is the discriminator that works for both brands: a clean shutdown removes
`SingletonLock`; `SIGKILL` (and even `SIGTERM`) leave it behind. Chrome's child
status is meaningful because its wrapper `exec`s; Brave's is masked by `|| true`,
so the lock decides there. Both were exercised: a `WM_DELETE_WINDOW` close →
`Unloaded` with the lock removed; `SIGKILL` → `Crashed` with the lock present;
`SIGTERM` (probe) → lock present.

### Recovery

`open()` on a `Crashed` application re-reads the application row (so a corrected
URL is honoured), validates the profile, verifies the recorded browser executable,
scans for an existing instance (adopting it if a window is attributable), and only
then spawns with a **new runtime generation**. Observations and launch results
carry their generation; anything from a replaced generation is dropped with a
debug log. There is no automatic retry: recovery is a user action.

### Deletion and shutdown

Deleting an application stops tracking (pruned on the next tick) but leaves the
browser running and the profile on disk. NEXUS shutdown closes nothing: the
external browser is independent, and the next NEXUS run adopts its window (§10).

---

## 9. Security analysis

| Requirement | Status |
| --- | --- |
| Dedicated profile per application | yes, `0700`, UUID-derived, `owner.json` verified |
| No reuse of the user's browser profile | enforced by construction; the marker is a NEXUS profile path and a test proves `~/.config/google-chrome` never matches |
| No sharing between applications | two applications get two UUIDs; graphical test shows independent cookies/`localStorage`/IndexedDB |
| Safe argument construction | `Command::args`, one URL argument, no shell anywhere |
| No remote debugging port | absent; asserted in tests |
| Sandbox enabled | `--no-sandbox` never passed; no security flag changed |
| No profile path traversal | profile paths come from the database and are re-validated against the derived path; URL cannot influence the profile |
| No arbitrary executable from web content | the executable comes from discovery or the recorded `browser.json`; a URL cannot change it |
| No credentials/tokens in logs | the Chromium module never logs a URL; WebKit's redaction is unchanged |
| No process-wide termination | the module contains **no** kill/signal call at all |
| Safe `/proc` handling | unreadable/vanished entries skipped; start-time checked; zombie-aware |
| Safe X11 failure | typed error, one warning, `Error` state with an explanation |
| Singleton safety | adopt or refuse; never a duplicate, never a kill |

**Security consideration introduced by using external Chromium:** NEXUS cannot
enforce the WebKit runtime's deny-by-default permission policy inside Chrome or
Brave. Camera, microphone, notifications and popups behave according to the
browser's own settings for that profile. This is inherent to an external browser
and is recorded in §14.

---

## 10. Isolation and persistence results

Test: two Chromium applications, each with a local page that writes a cookie,
`localStorage` and an IndexedDB record and reports success over `fetch`; read back
by a second page in the same profile after a restart.

```
app One  store tag=one  → profile A
app Two  store tag=two  → profile B
close both, reopen both with a read page:
  A reports cookie=one  local=one  idb=one
  B reports cookie=two  local=two  idb=two   (no value from A)
```

* **Isolation:** verified in both directions; neither profile sees the other's data.
* **Persistence across a browser restart:** verified (same profile directory,
  same values).
* **Persistence across a NEXUS restart:** verified — a second `AppContext` over
  the same data directory opens the application, finds the running browser, and
  **adopts** its window (`pid` unchanged, one process, no duplicate).
* **After a crash:** the profile directory survives, the browser relaunches over
  the stale singleton lock, and the IndexedDB transaction survives. The cookie and
  `localStorage` values did **not** survive consistently: Chromium batches those
  writes, and `SIGKILL` loses the last few seconds. The test therefore asserts the
  committed store and prints the rest (`cookie=crash local= idb=crash` in one run;
  `cookie=crash local=crash idb=crash` in another).
* **Service workers:** not verified for Chromium; the app-mode page has no
  service worker in this test.

---

## 11. Resource measurements

Method (same instrumentation family as Phase 0.5): PSS from
`/proc/<pid>/smaps_rollup`, summed over the browser main process's whole tree,
after a 20 s settle, 5 samples 10 s apart, median reported. Every application had
its own disposable profile and the exact NEXUS argument set; the page was a local
static HTML file served by a loopback HTTP server (no third-party requests).
Build: debug. Host: Wayland session, XWayland `:98` (nested X server),
Chrome 158.0.8127.107.

| Runtimes | Total tree PSS (MiB) | Per-runtime (MiB) | Processes per runtime | Launch to window (ms) |
| --- | --- | --- | --- | --- |
| 1 Chrome | 387.4 | 387.4 | 11 | 360–582 |
| 3 Chrome | 678.0 | 217–241 | 11 | 366–405 |
| 5 Chrome | 952.9 | 185–209 | 11 | 373–460 |
| 1 Brave | 288.9 | 288.9 | 10 | 488 |

Additional measurements:

| Quantity | Value | Method |
| --- | --- | --- |
| NEXUS shell, dashboard only, no runtime | 154.0 MiB PSS (median of 5) | real `nexus` binary, disposable XDG dirs, 12 s settle |
| NEXUS-side bookkeeping with one live runtime | 35.2 MiB PSS median (max 37.8) | graphical test process hosting `AppContext` + `ChromiumHost`; **does not initialise GTK**, so it isolates bookkeeping from the shell |
| Warm reopen (existing profile, trivial page) | 361 ms vs 360 ms cold | same profile root, second run |
| Crash detection (kill → `Crashed`) | 1.03 s | graphical suite timestamps |
| Recovery (request → `Active`) | 1.15 s | graphical suite timestamps |

How to read these numbers:

* The 1-runtime row is **not** directly comparable with the 3- and 5-runtime rows:
  PSS divides shared library pages among processes, so a single browser pays the
  full shared cost while five browsers share it. The honest comparison is total
  versus total.
* These numbers are **not comparable** with Phase 0.5 or Phase 2B.2: different
  build profile, page, browser version, window manager and measurement script.
  No claim is made that Chromium is lighter or heavier than WebKitGTK here.
* NEXUS's own memory does not grow with Chromium applications in the way it does
  with embedded WebKit runtimes: the browser is a separate process tree, and
  NEXUS keeps only a few hundred bytes of bookkeeping per application. The
  35 MiB figure measures a non-GTK host; the production shell baseline stays at
  ~154 MiB.
* Combined NEXUS + browser for one application ≈ 154 MiB + 387 MiB.

---

## 12. Regression results

* **Headless suite:** 117 tests pass
  (64 unit + 8 Chromium integration + 17 database + 8 lifecycle + 5 profile +
  7 registry + 8 WebKit storage).
* **WebKitGTK graphical suite:** 8/8 pass, including the two-process restart test
  (`{"cookie":"nexus_test=persist","idb":"persist","local":"persist"} sw_registrations=1`),
  A/B isolation, three simultaneous windows, lifecycle history, and web-process
  crash/recovery.
* **Chromium graphical suite:** 7/7 pass on the nested X server (`:98`) **and**
  7/7 on the live XWayland display (`:0`).
* No WebKit code path was modified except the shared delete dialog extraction and
  the dashboard's Open dispatch (§13).

---

## 13. Files changed

New:

```
nexus/src/chromium/mod.rs           runtime, worker, lifecycle reconciliation
nexus/src/chromium/discovery.rs     executable discovery + version probing
nexus/src/chromium/exec.rs          bounded subprocess helper
nexus/src/chromium/process.rs       /proc identity, marker matching, PID reuse
nexus/src/chromium/profile.rs       Chromium profile layout + browser.json
nexus/src/chromium/x11.rs           window attribution via xwininfo/xprop
nexus/src/ui/launch.rs              engine dispatch for Open
nexus/tests/chromium_tests.rs       8 headless tests
nexus/tests/chromium_graphical.rs   7 graphical tests (harness = false)
nexus/research/phase-2b.3/PHASE2B_3_REPORT.md
nexus/research/phase-2b.3/scripts/measure_chromium.py
nexus/research/phase-2b.3/raw/*.json
```

Modified:

```
nexus/Cargo.toml                     [[test]] chromium_graphical, harness = false
nexus/src/lib.rs                     `pub mod chromium`
nexus/src/application.rs             AppContext::chromium, AppContext::report_problem
nexus/src/ui/dashboard.rs            Open dispatches per engine; per-row delete
nexus/src/ui/components/app_list.rs  delete button, engine tooltip
nexus/src/ui/dialogs.rs              shared confirm_delete, corrected engine hint
nexus/src/ui/app_window.rs           delete flow uses the shared dialog
nexus/src/ui/mod.rs                  `pub mod launch`
```

No dependency was added or upgraded; `Cargo.lock` is unchanged by this phase. No
earlier research artifact was modified.

---

## 14. Known limitations

1. **Native Wayland window attribution is not supported.** Attribution needs
   `DISPLAY` and X11/XWayland; with no display the application ends in `Error`
   with an explanation. NEXUS's own GTK window keeps its normal backend.
2. **`x11-utils` is required** (`xwininfo`, `xprop`). Absent tools produce a typed
   error and an `Error` state; the message names the tool.
3. **No close/unload action.** A Chromium window is closed by the user in the
   browser. NEXUS contains no process-termination code at all.
4. **No focus of an existing window.** Requesting focus needs
   `_NET_ACTIVE_WINDOW`, i.e. X11 event sending, which was not added; a second Open
   simply reports the runtime as already tracked.
5. **No automatic recovery or retry loop.** `Crashed`/`Error` need an explicit
   Open/Retry.
6. **Crash durability is Chromium's, not NEXUS's.** Cookies and `localStorage`
   are batched and can lose the last writes on `SIGKILL`.
7. **Browser permissions and popups behave as the browser decides.** NEXUS cannot
   apply its WebKit deny-by-default policy to an external browser.
8. **Service worker persistence is not verified** for Chromium.
9. **A window that appears after a 15 s deadline** is reported as `Error`; the
   browser process is left running (never killed) and an explicit retry will find
   it and refuse to duplicate it.
10. **`Auto` still resolves to WebKit.** The brief did not authorise a rule that
    would silently pick Chromium, so `Auto` keeps Phase 2B.2 behaviour.
11. **Deleting an application does not close its browser window** and never deletes
    profile data (there is no profile-deletion feature).
12. **A browser update can change the executable path.** The recorded path is then
    reported as unavailable rather than silently switching browsers.
13. **Ordinary user browsers are never touched**, which also means a user window
    opened with a NEXUS profile by hand would be attributed to the application —
    the profile is private, so this is theoretical.

---

## 15. Exact validation commands and results

Run from `nexus/` with
`HOME=/home/derka CARGO_HOME=/home/derka/freebuff4/.cargo
PATH=/home/derka/freebuff4/.cargo/bin:$PATH CARGO_NET_OFFLINE=true`.

| Command | Result |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo clippy --locked --offline --all-targets --all-features -- -D warnings` | OK, no warnings |
| `cargo check --locked --offline --all-targets` | OK |
| `cargo build --locked --offline` | OK |
| `cargo test --locked --offline` | 117 passed, 0 failed (both graphical suites report themselves skipped without `--ignored`) |
| `DISPLAY=:98 cargo test --locked --offline --test chromium_graphical -- --ignored --test-threads=1 --nocapture` | 7 passed |
| `DISPLAY=:0 cargo test --locked --offline --test chromium_graphical -- --ignored --test-threads=1 --nocapture` | 7 passed (real XWayland) |
| `DISPLAY=:98 GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1 cargo test --locked --offline --test webkit_graphical -- --ignored --test-threads=1 --nocapture` | 8 passed |
| `make check` (repo root) | exit 0; `fmt: OK`, `clippy: OK`, `lint: python and bash syntax OK`, all suites pass |
| `python3 -c "compile(...)"` on the measurement script | OK |

Graphical tests used Xephyr `:98` (nested on the session's XWayland `:0`) and the
session display `:0` itself. All browsers used disposable profiles under
`/tmp/nexus-2b3-*`; the suite kills any browser a failed test leaves behind and
every window is closed at the end of its test.

Worktree: `git status` shows the new `src/chromium/`, `src/ui/launch.rs`, both new
test files and this research directory as untracked, and the UI files above as
modified. Nothing was committed or pushed.

---

## 16. Gate verdict

**PASS.**

| Acceptance criterion | Evidence |
| --- | --- |
| Chrome and Brave discovery works | live discovery tests, two brands, versions parsed |
| Dedicated profile per application | `0700` profile per UUID; A/B isolation test |
| Correct app-mode launch | exact argument set asserted; real windows on `:0` and `:98` |
| Correct XWayland window attribution | 7/7 tests on the live XWayland session |
| Identity robust against wrapper exit and PID reuse | Brave wrapper excluded by exe basename; start-time check; zombie rule; test |
| Singleton handled safely | adopt or refuse; one process after a second Open; stale lock left alone |
| Normal close vs unexpected termination | `WM_DELETE` → `Unloaded` (lock removed); `SIGKILL` → `Crashed` (lock present) |
| Explicit recovery without duplicates | recovery test: same profile, one process, PID-reuse-safe generation |
| Chromium storage isolated and persistent | cookies/`localStorage`/IndexedDB isolated and read back after restart |
| WebKitGTK regressions green | 8/8 graphical, all headless WebKit tests |
| No unsafe process termination | no kill/signal call in the crate |
| No user profile reuse | marker matching + canonical profile paths |
| No unauthorised scope changes | no dependency changes, no schema change, no earlier report touched |

Bounded limitations are listed in §14; none permits profile sharing, misidentifies
an ordinary browser process as managed, or can terminate an unrelated browser
session, so none triggers the CONDITIONAL or REJECT conditions as defined.

---

## 17. Addendum A — Phase 2B.3.1 lifecycle correction

Date: 2026-12-10. Scope: the Chromium lifecycle mapping only. No change to the
runtime, the process identity model, the singleton handling, the monitoring
architecture, the WebKit runtime, the schema or the dependencies.

### 17.1 What was wrong

§8 recorded `Active → Unloading → Unloaded` when the application window
disappeared and the browser main process was still alive, and then dropped the
runtime. That row claimed the runtime had been destroyed while the process, its
profile and its singleton lock were all still there. It also stopped monitoring,
so the browser's later exit could never be classified.

The trigger is real: Chromium can keep running without a window (background mode,
a slow profile teardown, a browser that outlives its last window). On this host
Chrome usually exits within the same scan as the window close, which is why the
original suite never saw the wrong row — the branch was reachable, not observed.

### 17.2 Corrected mapping

| Evidence | State |
| --- | --- |
| window attributed to the verified main process | `Active` |
| window gone, main process alive (2 consecutive scans) | `Idle` — runtime still tracked, same PID, same profile |
| window attributed again while idle | `Active` |
| main process exits cleanly while idle | `Idle → Unloading → Unloaded` |
| main process ends abruptly while idle | `Idle → Crashed` |
| window gone and process gone in the same scan | `Active → Unloading → Unloaded` or `Active → Crashed`, as before |

Implementation (`src/chromium/mod.rs`):

* `Phase::Idle` joins `Phase::Launching`/`Phase::Running`; the runtime is **not**
  removed, so the monitor keeps scanning it and the identity is preserved.
* The `Unloaded`-while-alive branch is gone. `End::Unloaded` is now produced only
  by `classify_exit`, i.e. only from evidence that the process ended cleanly.
* `EMPTY_POLL_LIMIT` (2 empty scans) still absorbs the normal shutdown moment when
  the window is already gone and the process is on its way out, so a routine close
  does not flap through `Idle`.
* Exit classification is unchanged: child exit status where NEXUS owns the real
  browser process, `SingletonLock` otherwise.
* Opening an application whose row says `Idle` no longer writes
  `Crashed → Recovering` (that would assert a crash for a possibly live process).
  `entry_transitions(Idle)` is now empty: the launch reconciles first — it adopts
  the existing window, refuses to duplicate a windowless process, or spawns when
  no process exists — and reaches `Active` from `Idle` directly.
* A failed *attempt* on an `Idle` application reports the problem without
  overwriting the row (`Idle` has no `Error` edge); a crash from `Idle` is still
  recorded, because that is real evidence.

### 17.3 Tests added

Three graphical tests, all in `tests/chromium_graphical.rs` (10 tests total now):

1. `a_windowless_browser_is_idle_and_a_later_kill_is_crashed` — the browser is
   stopped, its windows are destroyed from the X server side, and the test asserts
   `Idle` (not `Unloaded`), that the runtime is still tracked, that the PID and the
   singleton lock are unchanged and that the profile directory is untouched; then
   `SIGKILL` produces `Crashed`.
2. `a_clean_browser_exit_after_idle_is_unloaded` — a real `WM_DELETE_WINDOW`
   close, with the browser frozen the instant its window is gone, asserts `Idle`
   and then `Unloaded` with the lock released after the shutdown resumes. If the
   browser wins the race and exits first, the test relaunches and retries (bounded
   at 5); three consecutive full runs needed no retry.
3. `a_restarted_nexus_does_not_duplicate_a_windowless_browser` — a second
   `AppContext` over the same data directory opens an `Idle` application: the
   launch finds the live process, refuses to start a second instance, leaves the
   row `Idle` and leaves the process untouched.

The freeze/`XKillClient` steps are test instrumentation, clearly marked as such:
they hold still the exact situation the correction is about, because this host's
Chrome normally exits before the next scan. NEXUS itself still contains no signal
or window-destroying call.

Observed transitions (from the suite log, `:98`):

```text
active -> idle      2.05 s after Active (two empty scans)
idle   -> crashed   1.02 s after SIGKILL
idle   -> unloading -> unloaded   1.02 s after the shutdown resumed
```

### 17.4 Validation

| Command | Result |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo clippy --locked --offline --all-targets --all-features -- -D warnings` | OK |
| `cargo check --locked --offline --all-targets` | OK |
| `cargo build --locked --offline` | OK |
| `cargo test --locked --offline` | 117 passed, 0 failed |
| `DISPLAY=:98 cargo test --test chromium_graphical -- --ignored --test-threads=1 --nocapture` | 10 passed (3 consecutive runs of the idle tests: no retries) |
| `DISPLAY=:0 cargo test --test chromium_graphical -- --ignored --test-threads=1 --nocapture` | 10 passed (live XWayland) |
| `DISPLAY=:98 GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1 cargo test --test webkit_graphical -- --ignored --test-threads=1 --nocapture` | 8 passed |
| `make check` (repo root) | exit 0; `fmt: OK`, `clippy: OK`, `lint: python and bash syntax OK` |

### 17.5 Limitations after the correction

* Opening an application that is already tracked in `Idle` is still a no-op: the
  window is not re-requested from the browser. Reopening a window would need a
  deliberate "ask the running browser for a window" action, which this correction
  does not add.
* A row left `Idle` by a killed NEXUS stays `Idle` when the browser is gone and a
  relaunch fails for an unrelated reason (the state machine has no `Idle → Error`
  edge). The failure is reported to the user; nothing is claimed about the
  process.
* An `Idle` runtime keeps the monitor running, so NEXUS keeps scanning `/proc`
  and the X window list about once a second for as long as the browser lives
  without a window. That is the cost of being able to classify the exit; the
  scan interval was not changed.
* Everything in §14 still applies: no native Wayland attribution, `x11-utils`
  required, no close/focus action, browser-owned permissions, no automatic
  retries, no profile deletion.

### 17.6 Verdict

**PASS.** The lifecycle now distinguishes "the window is gone" from "the runtime
is gone": `Idle` while the verified browser process lives, `Unloaded` only on
clean-shutdown evidence, `Crashed` on an abrupt end, with identity, profile
ownership and generation protection preserved and no new termination path.
