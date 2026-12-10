# NEXUS — Phase 1.1: Foundation Validation, UI Interaction Testing & Technical Cleanup

Date: 2026-12-10
Branch: `feat/phase-1-foundation`
Scope: validation and cleanup only. No browser engine, no URL loading, no
scheduler, no UI redesign. Phase 0 and Phase 0.5 research untouched.

**Verdict: PASS.** Formatting, clippy (warnings denied) and all 34 automated
tests pass; every required interactive workflow was exercised against the real
binary; one crash and one reference cycle were found and fixed; one deprecated
API was migrated. Two non-blocking limitations remain and are listed in §10.

---

## 1. Formatting result

`rustfmt` was not installed, and `sudo` requires interactive authentication in
this shell (`sudo -n true` → "sudo: interactive authentication is required").
The official Ubuntu packages were downloaded with `apt-get download` and
extracted into the agent cargo home — no root, no system files touched, no
unrelated package upgraded:

| Package | Version | Binary |
|---|---|---|
| `rustfmt-1.93` | `1.93.1+dfsg-0ubuntu6` | `rustfmt 1.8.0`, `cargo-fmt` |
| `rust-1.93-clippy` | `1.93.1+dfsg-0ubuntu6` | `clippy 0.1.93`, `cargo-clippy` |

Extraction target: `/home/derka/freebuff4/.cargo/bin` (prepended to `PATH`).
Both match the installed toolchain (`rustc 1.93.1`); `libstd-rust-1.93` was
already installed system-wide, so nothing else was needed.

Initial state: `cargo fmt --check` exited 1 with **26 diffs across 14 files**
(source and tests). `cargo fmt` was applied; no manual reformatting.

Final:

```
$ cargo fmt --check
exit 0
```

## 2. Clippy result

```
$ cargo clippy --locked --all-targets --all-features -- -D warnings
    Checking nexus v0.1.0
    Finished `dev` profile
exit 0
```

Two genuine errors were found and fixed at the source; **no `#[allow]` was
added**:

1. `clippy::field_reassign_with_default` — `src/config/settings.rs:191`, the
   settings round-trip test mutated a `Settings::default()`. Rewritten with
   struct-update syntax.
2. `clippy::doc_overindented_list_items` — `src/core/lifecycle.rs:9`, the
   module-level state list used continuation indentation. Reflowed to the
   2-space form Clippy expects, which also renders correctly in rustdoc.

The deprecated-API `#[allow(deprecated)]` from Phase 1 is gone; see §7.

## 3. Automated test result

```
$ cargo check --locked --all-targets     exit 0
$ cargo test --locked                    exit 0
$ cargo build --locked                   exit 0
```

`cargo test --locked`: **34 passed, 0 failed** (11 unit, 10 database, 6
lifecycle, 7 registry). Phase 1 had 32; two tests were added (§5).

## 4. UI interaction test result

Phase 1 verified rendering only. Phase 1.1 drove the real binary with real
input. No GUI automation tool was installed: `xdotool` is absent, and
`libXtst` plus Python 3.14 were already present, so input is injected with a
small `ctypes` XTEST helper while state is read back through the **AT-SPI
accessibility tree** (roles, names, text, `CHECKED`/`FOCUSED` states) and the
SQLite file. The harness lives outside the repository (`/tmp/nexus-ui/`).

Environment: private `dbus-daemon` session, `Xephyr :99` (1200x820, nested in
the host Xwayland display), `GDK_BACKEND=x11`, isolated `HOME` under
`/tmp/nexus-ui/home`, database `…/.local/share/nexus/nexus.db`.

The full suite (`/tmp/nexus-ui/flow.sh`) ran from an empty data directory and
finished with exit 0. Each step below passed in that run.

### Application creation
- Opened "Add application" from the header button.
- Entered `WhatsApp` / `https://web.whatsapp.com`, selected **Chromium family**
  (GtkDropDown via keyboard: the popover items expose only a copy action).
- Submitted: dialog closed, dashboard refreshed without restart.
- Database: `('WhatsApp', 'https://web.whatsapp.com/', 'chromium')` — the URL
  is normalised by the `url` crate, including the trailing slash.
- Row metadata rendered: name, normalised URL, `Chromium family`, `Installed`,
  `Open`.
- Repeated with `Mattermost` / `https://chat.example.com` / **WebKitGTK**;
  second row appeared correctly.

### Validation failures
| Input | Message shown | Database |
|---|---|---|
| empty name + valid URL | `invalid input: name must not be empty` | unchanged |
| `example.com` | `invalid input: url must be an absolute http or https URL` | unchanged |
| `ftp://example.com` | `invalid input: unsupported URL scheme: ftp` | unchanged |

The dialog stays open, the error label is visible inside it, and the row count
stayed at 2 for all three cases. Duplicate application IDs are not reachable
from the UI (IDs are UUID v4); the constraint is covered by the automated test
`duplicate_ids_are_rejected`.

### Application window
- Opened from the row's `Open` button; a second `Open` reuses the window.
- Metadata rows verified: Address, Engine preference, Lifecycle state,
  Profile — the profile UUID matched the database value exactly.
- Placeholder text present and explicit about the absence of browser
  integration (124 characters).
- Window closed via its `Close` button; the dashboard stayed functional.

### Deletion
- Opened the target application window, pressed the delete button.
- Confirmation is an `adw::AlertDialog`: `Cancel` left the record and the
  window in place.
- `Delete` removed the record, closed the application window, refreshed the
  dashboard, and left the process alive.
- Database after: 0 applications, 0 orphan `app_preferences`, 0 orphan
  `lifecycle_events`, **2 profiles retained** (seeded lifecycle history was
  inserted before the test to make the cascade observable).

### Search
- `whats` → only `WhatsApp`; `Mattermost` absent.
- `zzz` → empty state with "No application matches this search."
- Cleared → both applications restored.

### Settings
- Theme combo, "Reopen keep-alive applications" switch and log-level combo
  were all changed through the UI; `~/.config/nexus/settings.toml` was written
  with `startup = "reopenkeepalive"`, `theme`, `log_level`.
- After a full application restart the dialog showed the stored values again
  (switch `checked=True`, `Dark`, `debug`) — settings are not reset.
- The log level is not applied until the next start, as the row subtitle says;
  the restart above confirmed the stored value.

### Crash found by this testing (fixed)
The first confirm-delete **aborted the whole process**:

```
thread 'main' panicked at src/ui/dashboard.rs:29:48:
RefCell already mutably borrowed
```

Cause: `match context.registry.borrow_mut().delete_app(app_id) { … }` keeps the
`RefMut` alive for the entire `match`, including the arm that refreshes the
dashboard, which takes another borrow of the same registry. Fixed by binding
the result before matching. Re-tested: deletion works and the application stays
up.

## 5. Database integrity findings

Verified by inspection, by `PRAGMA` queries against the live database, and by
tests:

- **Foreign keys**: `PRAGMA foreign_keys = ON` is set per connection in
  `database::connection`, for both the file and in-memory databases.
  `PRAGMA foreign_key_check` on the post-test database: no rows.
- **Cascade policy**: deleting an application removes `app_preferences` and
  `lifecycle_events`; `profiles` has no foreign key and is never removed.
  Matches the documented policy and was observed end-to-end in the UI.
- **Transactions**: `create_app` inserts profile, application and preferences
  in one transaction; `transition` inserts the event and touches `updated_at`
  in one transaction. A failed validation or rejected transition writes
  nothing (tested).
- **Migrations**: versioned with `PRAGMA user_version`, each applied inside a
  transaction that also sets the version. Re-running is a no-op (tested);
  live database reports `user_version = 1`.
- **Journal / integrity**: live database `journal_mode = wal`,
  `PRAGMA integrity_check = ok`.
- **Event ordering**: current state is the `next_state` of the highest
  autoincrement id, and history is ordered by that id. Event time is display
  metadata only, so a backwards clock jump cannot resurrect an old state. This
  is now pinned by a test (`current_state_follows_insertion_order_not_wall_clock`).
- **New tests**: `deleting_an_application_also_removes_its_lifecycle_history`
  (the cascade previously had no test, only preferences did) and the ordering
  test above.

No schema change was made; none was needed. Two deliberate observations:

1. `applications.profile_id` is **not** protected by a foreign key to
   `profiles`, so a non-NEXUS writer could store an application pointing at a
   missing profile. The application itself always writes both rows in one
   transaction, and the Phase 1 policy keeps profiles after deletion, so no
   path in this codebase can produce a dangling reference. Adding the
   constraint would require rebuilding both tables for no observed defect.
2. Deleted applications leave their profile rows behind by design. Repeated
   add/delete cycles accumulate orphan profile *rows* (never directories, since
   Phase 1 creates none). This is the documented retention policy; a future
   phase that writes profile data must add a garbage-collection step.

## 6. Ownership-cycle findings

Phase 1 stored `refresh_dashboard: RefCell<Option<Rc<dyn Fn()>>>` in
`AppContext`, where the callback captured `Rc<Dashboard>` and `Dashboard` holds
`Rc<AppContext>` — a cycle that pinned the dashboard, its window and the whole
context for the process lifetime.

Resolved without `unsafe`, without threads and without moving GTK objects:

- `AppContext.dashboard` is now
  `RefCell<Option<glib::WeakRef<adw::ApplicationWindow>>>`.
- The dashboard registers a `refresh` action on its own window; the handler
  captures `Rc<Dashboard>`, so the callback lives with the widget it belongs
  to.
- `AppContext::refresh_dashboard()` upgrades the weak reference and activates
  the action; if the dashboard is gone nothing happens.

There is no strong path from the context to any widget, so the cycle through
the context is gone by construction (the field type enforces it — there is no
place left to store a strong callback).

The remaining edges are `window → signal handler → Rc<Dashboard> → window`,
i.e. the ordinary GTK callback pattern. This one is bounded and intentional:
exactly one dashboard exists per process, it carries the application's lifetime
anyway, and the process exits with the window. Breaking it would require
converting every handler to weak widget captures without changing behaviour,
which this cleanup deliberately did not do.

No automated test asserts this: `AppContext::build` needs a live GTK display,
which the test suite must not require. The guarantee is type-level, and the
behaviour (window refresh after an out-of-window delete) is covered by the UI
workflow above.

## 7. Deprecated API decision

`adw::MessageDialog` (deprecated since libadwaita 1.6) was used for the delete
confirmation. Migration to `adw::AlertDialog` turned out to be straightforward:
`AlertDialog::new(heading, body)` replaces `MessageDialog::new`, `add_response`,
`set_response_appearance`, `set_default_response` and `set_close_response` are
identical, `connect_response(None, …)` has the same shape, and `present(Some(parent))`
replaces the old constructor's parent argument. No async machinery, no
`choose_finish`, no extra state.

Implemented: `src/ui/app_window.rs` now uses `AlertDialog`, the
`#[allow(deprecated)]` attribute is deleted, and `AlertDialog` closes itself
after a response (the explicit `dialog.close()` is gone). Re-tested through the
UI: the confirmation presents, `Cancel` and `Delete` behave as before.

The accessibility role differs (`alert` instead of `dialog`), which the test
harness accounts for; this is a libadwaita implementation detail, not a
behaviour change.

## 8. Files changed

```
nexus/docs/ARCHITECTURE.md            | 26 +   ownership + borrow discipline
nexus/src/application.rs              | 31 +-  weak dashboard handle + refresh
nexus/src/config/settings.rs          | 16 +-  clippy: struct update syntax, fmt
nexus/src/core/lifecycle.rs           | 20 +-  clippy: doc list, fmt
nexus/src/database/connection.rs      |  3 +-  fmt
nexus/src/database/repositories.rs    |  7 +-  fmt
nexus/src/models/app.rs               | 24 +-  fmt
nexus/src/ui/app_window.rs            | 48 +-  AlertDialog + borrow fix
nexus/src/ui/components/app_list.rs   |  4 +-  fmt
nexus/src/ui/dashboard.rs             | 15 +-  refresh action + weak ref
nexus/src/ui/dialogs.rs               |  7 +-  fmt
nexus/src/ui/settings.rs              |  4 +-  fmt
nexus/tests/common/mod.rs             |  5 +-  fmt
nexus/tests/database_tests.rs         | 83 +-  cascade + ordering tests
nexus/tests/lifecycle_tests.rs         | 21 +-  fmt
nexus/tests/registry_tests.rs         | 14 +-  fmt
Makefile                              | app-fmt / app-lint targets
```

Plus `docs/STATUS.md` and this report. No production behaviour changed except
the delete path (crash fix, dialog implementation, refresh mechanism) and the
new tests; formatting touched the remaining files.

`make check` now runs `cargo fmt --check` and `cargo clippy -D warnings` when
the cargo subcommands exist and prints an explicit `SKIPPED` line when they do
not, instead of claiming they can never run.

`git diff --stat main -- nexus/research` is empty: Phase 0 and Phase 0.5
research is unmodified (this report is the only addition under `research/`).

## 9. Dependencies added

**No Rust crates were added.** `Cargo.toml` and `Cargo.lock` are unchanged; the
refresh action uses `gtk::gio` re-exported by the existing GTK dependency.

Tooling: `rustfmt` 1.8.0 and `clippy` 0.1.93 from the Ubuntu `rustfmt-1.93` and
`rust-1.93-clippy` packages, extracted locally as described in §1. No system
package was installed or upgraded.

## 10. Known limitations

1. **No window manager in the harness.** `Xephyr` runs without a WM, so AT-SPI
   widget extents are all `(0, 0)` and keyboard focus follows the pointer. Most
   controls were driven semantically (actions, `EditableText`, focus + keys);
   the two combo boxes and the switch inside the settings dialog were clicked at
   fixed pixel coordinates taken from a screenshot. That makes those steps
   layout-sensitive: a UI redesign would require updating the harness, not the
   assertions (state is still verified through AT-SPI and the settings file).
2. **Harness is not in the repository.** The XTEST/AT-SPI scripts live in
   `/tmp/nexus-ui/` and are not part of the deliverable; they are reproducible
   from the commands described here and add no dependencies to the project.
3. **No engine integration by design**, so no lifecycle transition is driven by
   a real browser process. Until Phase 2, `transition()` is exercised only by
   tests.
4. **Single machine, unauthenticated pages** remains true from earlier phases.
5. `Application::run()` parses `argv` as files, so the harness launches the
   binary with no arguments and uses environment variables for isolation.

## 11. Remaining failures

None. Every check listed in the Phase 1.1 gate was executed and passed.
The only items that could not be run as specified were already explained:
`rustfmt`/`clippy` could not be installed system-wide (no non-interactive
`sudo`), so the official packages were used from the cargo home; that is a
tooling-installation detail, not a skipped check.

## 12. Final Phase 1 acceptance decision

**PASS.**

- Formatting passes.
- Clippy passes with `-D warnings`; no suppressions.
- All 34 automated tests pass.
- Critical interactive workflows (create, validation, window, delete with
  cancel/confirm, search, settings with restart) were exercised successfully on
  the real binary.
- No known database integrity defect; the cascade and state-derivation
  behaviour is documented and tested.
- The ownership cycle is resolved with a weak reference and a window action.
- No browser integration, no engine dependency, no new crate.

Phase 2 is **not** started. Awaiting explicit authorization.
