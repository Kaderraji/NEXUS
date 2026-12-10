# NEXUS — Status

Last updated: 2026-12-10

## Done

- **Phase 0** — environment audit, dependency audit, first benchmark, 7 reports
  in `nexus/research/phase-0/`. Verdict: CONDITIONAL.
- **Phase 0.5** — native Rust GTK4 + WebKitGTK 6 harness, 27 controlled runs,
  unload experiment, 12 reports. Gate D: **REDESIGN**.
- **Phase 1** — native foundation: Rust crate (library + thin binary), GTK4 +
  libadwaita UI, SQLite schema with migrations, lifecycle state machine, tests.
- **Phase 1.1** — formatting/lint restored, 34 tests, interactive UI validation,
  delete crash fixed, dashboard reference cycle removed.
- **Phase 2A** — browser runtime architecture research
  (`nexus/research/phase-2a/PHASE2A_ARCHITECTURE_REPORT.md`). Verdict:
  **CONDITIONAL**; cookies verified isolated and persistent, Chromium windows
  verified identifiable on X11/XWayland, three storage/crash behaviours deferred
  to implementation tests.
- **Phase 2B.1** — profile and database foundation
  (`nexus/research/phase-2b.1/PHASE2B_1_REPORT.md`): schema v2 foreign key
  `applications.profile_id → profiles(id)`, `src/profiles.rs` with deterministic
  `0700` profile directories and `owner.json`, profile creation/rollback with the
  application row, `Error → Launching` retry edge. 54 tests passed at the time.
- **Phase 2B.1.1** — profile ownership uniqueness
  (`nexus/research/phase-2b.1.1/PHASE2B_1_1_REPORT.md`): schema v3 adds
  `UNIQUE INDEX idx_applications_profile(profile_id)` after a duplicate guard.
  59 tests passed at the time.
- **Phase 2B.2** — WebKitGTK 6 runtime
  (`nexus/research/phase-2b.2/PHASE2B_2_REPORT.md`). Verdict: **PASS**.
  - `src/webkit.rs`: one `WebKitNetworkSession`, one `WebView` and one web
    process per application; profile engine directories (`webkit/data`,
    `webkit/cache`, `webkit/cookies.sqlite`) with `0700` permissions; explicit
    SQLite cookie persistence; `Auto` resolved to WebKit at launch.
  - `src/ui/app_window.rs`: real browser window; Active only after an
    `http`/`https` main-frame load (the initial `about:blank` is ignored);
    load failure → `Error` + Retry (URL re-read from the database); web-process
    termination → `Crashed` + Recover; generation guard drops stale signals from
    replaced views; window close → `Unloading → Unloaded`.
  - Security: permissions denied, popups/downloads/file chooser refused,
    navigation limited to `http`/`https` (+ WebKit's `about`/`blob`/`data`),
    no WebKit security setting relaxed, logged URLs reduced to their origin.
  - Evidence: **72 headless tests** and **8 graphical integration tests** pass.
    A genuine two-process restart preserved cookies, `localStorage`, IndexedDB
    and a service-worker registration (`sw_registrations=1`); A and B could not
    see each other's data in either direction. Killing the web process produced
    `Crashed`; Recover rebuilt the runtime and the pre-crash cookie survived.
  - Measurements (isolated run, debug build, trivial local page, tree PSS):
    ~119 MiB baseline, 197 / 217 / 236 / 255 / 274 MiB at 1–5 runtimes,
    ~140 MiB after closing all; cold launch 210–234 ms, warm reopen 212–236 ms,
    reload 16–21 ms. Not comparable to Phase 0.5 and not a memory-reduction claim.
- **Phase 2B.3** — Chromium-family external runtime
  (`nexus/research/phase-2b.3/PHASE2B_3_REPORT.md`). Verdict: **PASS**.
  - `src/chromium/`: discovery of installed Chrome and Brave (`PATH`, then the
    distribution paths; `--version` with a 3 s deadline), one dedicated profile
    per application (`<profile>/chromium`, `0700`, `browser.json` `0600`),
    app-mode launch (`--user-data-dir`, `--app=<validated url>`,
    `--ozone-platform=x11`, `--no-first-run`, `--no-default-browser-check`) with
    no shell, and window attribution via `xwininfo`/`xprop` (`_NET_WM_PID`,
    `WM_CLASS`, type NORMAL) against a main process verified by the profile
    marker in the raw `/proc/<pid>/cmdline`, the binary on `/proc/<pid>/exe` and
    the process start time. No Xlib in-process: its error handler is global.
  - `src/ui/launch.rs` dispatches Open by engine; the dashboard gained a delete
    button because a Chromium application has no NEXUS window.
  - Lifecycle: `Launching → Active` only with an attributed window; a window
    that disappears while the browser still runs → `Idle` (runtime kept); a
    clean browser shutdown → `Unloaded` (singleton lock removed); an abrupt end
    → `Crashed` (lock present); explicit recovery with a new runtime generation;
    no retries, no kill calls anywhere.
  - Evidence: **117 headless tests** and **10 graphical Chromium tests** pass on
    both the nested X server (`:98`) and the live XWayland display (`:0`); the
    **8 WebKitGTK graphical tests** still pass. Cookies, `localStorage` and
    IndexedDB are isolated per application and survive a browser restart; after
    `SIGKILL` the committed IndexedDB store survives while batched
    cookie/`localStorage` writes may not.
  - Measurements (debug build, local static page, tree PSS): 1 / 3 / 5 Chrome
    runtimes 387 / 678 / 953 MiB total (11 processes each), 1 Brave runtime
    289 MiB (10 processes); cold launch 360–582 ms, warm reopen 361 ms; crash
    detected in ~1.0 s, recovery to Active ~1.15 s; NEXUS shell alone 154 MiB.
    Not comparable to Phase 2B.2 and not a memory claim.
- **Phase 2B.3.1** — Chromium lifecycle correction (Addendum A of the 2B.3
  report). Verdict: **PASS**.
  - The window-close mapping no longer claims a destroyed runtime. A window that
    disappears while the verified browser main process is alive is `Idle`: the
    runtime stays tracked with the same PID, profile and singleton lock, and the
    monitor keeps classifying it. `Unloaded` now requires clean-shutdown
    evidence; an abrupt end from `Idle` is `Crashed`.
  - Opening an application whose row says `Idle` records nothing up front and
    reconciles the process first (adopt the window, refuse to duplicate a
    windowless browser, or spawn when none exists); a failed attempt on an
    `Idle` row reports the problem without overwriting it.
  - Evidence: three new graphical tests (idle instead of unloaded, clean exit
    after idle → unloaded, restarted NEXUS never duplicates a windowless
    browser). **10 graphical Chromium tests** pass on `:98` and on `:0`; the
    idle tests were run three times with no retries. **117 headless** and **8
    WebKitGTK graphical** tests still pass. Observed: `active → idle` 2.05 s,
    `idle → crashed` 1.02 s, `idle → unloaded` 1.02 s.

## In progress

Nothing is mid-change. Phase 2B.3.1 is complete. Phases 2B.1, 2B.1.1, 2B.2, 2B.3
and 2B.3.1 are committed on branch `feat/phase-1-foundation` as atomic commits.

## Next steps

1. Review Phases 2B.1, 2B.1.1, 2B.2, 2B.3 and 2B.3.1 against their gates, then
   commit in small atomic commits (the phase rule forbade committing during the
   work).
2. Reopening a window for an application that is `Idle`: the browser is alive but
   has no window, and Open currently does nothing. Asking the running browser for
   a window is a deliberate action with its own semantics, so it was left out of
   the correction.
3. Closing and refocusing a Chromium window from NEXUS: both need X11 event
   sending (`WM_DELETE_WINDOW`, `_NET_ACTIVE_WINDOW`) and a UI decision, and were
   deliberately left out of 2B.3 (no lifecycle action exists that could close the
   wrong window).
4. WebKit hardening still open from 2B.2: download destination/UI, permission
   prompts, popup handling, and per-type website-data persistence tests.
5. Measurement debt: the runtime numbers are single-page, debug-build and
   single-sample; a real-page, release-build comparison against Phase 0.5 is
   still open.

## Blockers

None. Known limitations of the current build:

- Chromium runs in an external browser: native Wayland windows are not
  attributed, `x11-utils` is required, permissions/popups follow the browser's
  own settings, and no close/focus action exists in the UI.
- `Auto` still resolves to WebKit at launch without rewriting the stored
  preference; the Chromium brand is chosen explicitly per application.
- Downloads, popups, file uploads and every permission request are refused, with
  no UI; service-worker offline interception is not verified.
- No automatic unloading, scheduler, memory policy, profile deletion, backup or
  cross-engine migration. Deleting an application never closes its Chromium
  window and never deletes profile data.
- Hard-killing NEXUS can leave a row saying `Active`; the next open records
  `Crashed → Recovering` rather than reconciling at startup. A row left `Idle`
  is kept as `Idle` and reconciled on open, because the browser may still be
  running without a window.
