# NEXUS — Status

Last updated: 2026-12-10

## Done

- **Phase 0** — environment audit, dependency audit, first benchmark, 7 reports
  in `nexus/research/phase-0/`. Verdict: CONDITIONAL.
- **Phase 0.5** — 5 authorized dev packages installed; native Rust GTK4 +
  WebKitGTK 6 harness built; 27 controlled benchmark runs; unload experiment;
  12 reports in `nexus/research/phase-0.5/`. Gate D: **REDESIGN**.
- **Phase 1** — native foundation implemented in `nexus/`:
  - Rust crate (library + thin binary), GTK4 4.22.4 + libadwaita 1.9.1.
  - SQLite schema v1 with migrations, foreign keys, WAL, repositories.
  - `AppConfig`/`Profile`/`AppPreferences` models with URL and name validation.
  - Lifecycle state machine (9 states, 15 transitions) persisted as an event log.
  - Dashboard with search, empty state, add dialog; per-app placeholder window;
    settings dialog (startup intent, theme, log level).
  - `make check` extended to build and test both crates.
- **Phase 1.1** — validation and cleanup, report in
  `nexus/research/phase-1.1/PHASE1_1_REPORT.md`:
  - `rustfmt` 1.8.0 and `clippy` 0.1.93 available again (Ubuntu packages
    extracted into the agent cargo home; no root, no system install).
    `cargo fmt --check` and `cargo clippy … -D warnings` both pass, no
    suppressions.
  - **34 tests pass** (11 unit, 10 database, 6 lifecycle, 7 registry); two new
    tests cover lifecycle cascade-on-delete and state derivation by insertion
    order.
  - Interactive UI driven end to end through AT-SPI + XTEST on a nested display:
    create (two engines), three validation failures, application window and
    metadata, delete cancel/confirm with cascade checks, search, settings and
    restart persistence.
  - **Crash fixed**: confirm-delete aborted the process with "RefCell already
    mutably borrowed" because the registry `RefMut` outlived the match arm that
    refreshed the dashboard.
  - **Reference cycle removed**: `AppContext` keeps only a
    `glib::WeakRef` to the dashboard and asks it to reload through a window
    action.
  - `adw::MessageDialog` replaced with `adw::AlertDialog`; the deprecated-API
    `#[allow]` is gone.

## In progress

Nothing is mid-change. Exact stopping point: Phase 1.1 is complete and awaiting
review; the working tree is committed on branch `feat/phase-1-foundation`. No
Phase 2 work has started.

## Next steps

1. Review Phase 1.1 against the acceptance gate; merge the branch if accepted.
2. Phase 2 (needs new authorization): engine adapter trait with WebKit and
   Chromium backends, engine choice persisted per app.
3. `MemoryPressureSettings` experiment on a `WebContext` variant — still the one
   untested memory lever.
4. User-supervised authenticated compatibility pass for the six target sites;
   no compatibility claim exists yet.

## Blockers

None. Two limitations of the validation setup, not of the product:

- The UI harness runs without a window manager, so AT-SPI widget positions are
  unusable; the settings rows are clicked by pixel while their state is still
  asserted semantically. The harness itself lives in `/tmp/nexus-ui/` and is not
  shipped.
- **No engine integration by design**: Phase 1 forbids WebKitGTK and browser
  launching, so no lifecycle transition is driven by a real process.
- **Evidence base** remains one machine, unauthenticated pages.
