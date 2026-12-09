# NEXUS — Status

Last updated: 2026-12-09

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
  - 32 tests (11 unit + 21 integration), zero compiler warnings.
  - `make check` extended to build and test both crates.
- UI verified by screenshot on a nested X display: dashboard with records, empty
  state, add dialog, settings, application window.

## In progress

Nothing is mid-change. Exact stopping point: Phase 1 is complete and awaiting
review; the working tree is committed on branch `feat/phase-1-foundation`. No
Phase 2 work has started.

## Next steps

1. Review Phase 1 against the acceptance gate; merge the branch if accepted.
2. Phase 2 (needs new authorization): engine adapter trait with WebKit and
   Chromium backends, engine choice persisted per app.
3. `MemoryPressureSettings` experiment on a `WebContext` variant — still the one
   untested memory lever.
4. User-supervised authenticated compatibility pass for the six target sites;
   no compatibility claim exists yet.

## Blockers

- **`cargo fmt --check` and `cargo clippy` cannot run**: the distribution
  toolchain ships neither `rustfmt` nor `clippy`. Installing them needs sudo,
  which is unavailable in the agent shell.
- **Click-driven UI flows were not exercised**: no input-injection tool
  (`xdotool`) is installed. Dialog/settings/window rendering was verified by
  presenting the real constructors and screenshotting them; the button→dialog→
  create→refresh path is untested end to end.
- **No engine integration by design**: Phase 1 forbids WebKitGTK and browser
  launching, so no lifecycle transition is driven by a real process.
- **Evidence base** remains one machine, unauthenticated pages.
