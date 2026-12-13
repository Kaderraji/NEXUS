# NEXUS Phase 2B.4 / M8.1 — RefCell Reentrancy Remediation (H1–H3)

Date: 2026-12-11. Scope: the three High findings of
`M8_INTEGRATION_AUDIT.md` only. No new architecture, dependency, schema or
feature.

**Verdict: PASS.**

---

## 1. Baseline repository state

Recorded before any change:

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged | none |
| Unstaged (15) | `docs/STATUS.md`, `nexus/docs/ARCHITECTURE.md`, `nexus/docs/LIFECYCLE.md`, `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md`, `nexus/src/application.rs`, `nexus/src/chromium/mod.rs`, `nexus/src/chromium/process.rs`, `nexus/src/core/app_registry.rs`, `nexus/src/core/mod.rs`, `nexus/src/database/repositories.rs`, `nexus/src/error.rs`, `nexus/src/ui/app_window.rs`, `nexus/tests/chromium_graphical.rs`, `nexus/tests/registry_tests.rs`, `nexus/tests/webkit_graphical.rs` |
| Untracked | 20: M0–M8 reports plus `nexus/src/chromium/owner.rs`, `nexus/src/core/coordinator.rs` |
| Status entries | 35 |
| Stash | none |
| Toolchain | rustc/cargo 1.93.1; `rustfmt` 1.8.0 and `cargo-clippy` 0.1.93 in `~/.cargo/bin` (not on default `PATH`) |

The baseline matched the final state recorded by the M8 audit; the working tree
was treated as authoritative. No user work was ambiguous or at risk.

Existing validation baseline (from M8): debug 208 passed, release 207, Chromium
22 graphical tests, WebKit 12, `cargo fmt --check` 107 hunks, clippy
`-D warnings` fails on a pre-existing `assertions_on_constants`.

---

## 2. Root cause

All three defects are the same Rust lifetime rule: a `RefCell` guard produced in
the scrutinee of a `match` lives until the end of that `match` statement. A
callback invoked inside an arm therefore runs while the cell is still borrowed.

### M8-H1

`WindowManager::close_all` used

```rust
for (_, window) in self.windows.borrow_mut().drain() {
    window.close();
}
```

The mutable guard is held for the whole loop. `window.close()` synchronously
runs the `close-request` handler installed in `present`, which calls
`self.windows.borrow_mut().remove(&id)`. The second borrow panics; GTK calls the
handler from C, so the panic cannot unwind and the process aborts.

### M8-H2

`ui::dialogs::confirm_delete` used

```rust
match context.registry.borrow_mut().delete_app(app_id) {
    Ok(true) => {
        context.refresh_dashboard();
        ...
```

`refresh_dashboard` activates the dashboard's `refresh` action, which calls
`Dashboard::reload` and `registry.borrow()`. The mutable guard is still alive in
the arm. The row is already deleted when the panic aborts, so the database is
consistent and the UI never learns about it.

### M8-H3

`ui::app_window::shutdown` used

```rust
match surface.context.registry.borrow_mut().commit_plan(app_id, &steps) {
    Ok(committed) => match ...webkit_coordinator.borrow_mut().accept_for(...) {
        Ok(Plan::Act { transitions, .. }) => note(surface, &transitions),
```

`note` calls `refresh_dashboard`, which re-enters the registry. The committed
`Unloading → Unloaded` rows are already written when the process aborts.

No coordinator, token or persistence invariant caused these failures. The
guard-release boundary was simply placed after the UI notification.

---

## 3. Source changes and borrow-release boundaries

### 3.1 `nexus/src/core/window_manager.rs` — H1

`close_all` (`:56`) now drains into an owned `Vec` inside an explicit block and
closes the windows after that block ends:

```rust
let windows: Vec<adw::ApplicationWindow> = {
    let mut map = self.windows.borrow_mut();
    map.drain().map(|(_, window)| window).collect()
};
for window in windows {
    window.close();
}
```

The guard is released at the closing brace, before any `close()` call. The
manager's own `close-request` handler still removes each id; it now finds an
empty map. Shutdown semantics, per-window notifications and the order of
`close()` calls are unchanged.

### 3.2 `nexus/src/ui/dialogs.rs` — H2

`confirm_delete` (`:155`) binds the deletion result in its own statement:

```rust
let result = context.registry.borrow_mut().delete_app(app_id);
match result {
    Ok(true) => {
        tracing::info!(%app_id, "application deleted");
        context.refresh_dashboard();
        on_deleted();
    }
    ...
```

The temporary mutable guard is dropped at the semicolon. This matches the
pattern `add_application` already used (`:100`). Deletion ordering, error
logging, the `Ok(false)` warning and the `on_deleted` contract are unchanged;
`on_deleted` runs only after a successful deletion.

### 3.3 `nexus/src/ui/app_window.rs` — H3

`shutdown` (`:803`) now delegates persistence to a helper and notifies after all
guards are gone:

```rust
if let Some(token) = surface.token.get() {
    if let Some(transitions) = record_window_close(surface, token) {
        note(surface, &transitions);
    }
}
surface.context.refresh_dashboard();
```

`record_window_close` (`:748`) reads the state, calls `coordinator::decide`,
commits with `commit_plan`, calls `accept_for`, and returns
`Option<Vec<AppState>>`. Each guard is bound to its own statement
(`let committed = match ...`, `let accepted = ...`), so both are released before
the function returns.

Preserved:

- `decide → commit_plan → accept_for` is the only path; no direct write.
- The token is retired only by an accepted terminal plan.
- A failed commit logs and returns `None`: the token is kept, and nothing is
  reported as closed.
- `Plan::Nothing` and a refused plan behave as before (`note` is not called for
  `Nothing`; a refused plan still logs).
- The existing double refresh on a successful close (`note` plus the final
  `refresh_dashboard`) is unchanged.

No other production code was changed.

---

## 4. Regression tests

Added to `nexus/tests/webkit_graphical.rs` (the ignored, `harness = false`
graphical suite). Three helpers were added: `find_button_widget` (now also used
by the existing `find_button`), `toplevel_titled`, `dialog_delete_button` and
`list_row_count`.

### T1 — `closing_all_windows_closes_each_once_without_reentrant_borrow` (H1)

Path: two real WebKit windows are tracked by `WindowManager`; `close_all()` is
called. Each window's close runs the manager's own removal handler.

Asserts:

- No abort (the process survives; pre-fix it dies at `window_manager.rs:41`).
- `open_count() == 0` after the call.
- A second `close-request` handler on each window ran exactly once.
- That reentrant handler read the registry and saw `Unloaded`, so the registry
  was not borrowed when it ran.
- Each application's history ends in `unloading, unloaded`.
- A repeated `close_all()` is safe and closes nothing twice.

### T2 — `deleting_an_application_refreshes_the_live_dashboard_without_reentrant_borrow` (H2)

Path: a live dashboard is built, then `dialogs::confirm_delete` is called with
the real `adw::AlertDialog`. The test finds the dialog's "Delete" button and
emits a click, so the original response-handler body runs.

Asserts:

- No abort (pre-fix it dies at `dashboard.rs:29`).
- The `on_deleted` callback ran and the row is gone.
- The dashboard list row count is 1 before and 0 after, so the refresh observed
  the committed deletion.
- A deletion of a missing UUID does not run `on_deleted` (no false success).
- Two further `refresh_dashboard()` calls are safe and keep the list empty.
- The deleted application's history is empty.

The row is deleted exactly once; the test also waits for the first dialog to
close before opening the second, so no stale button can be clicked.

### T3 — `closing_a_window_with_a_live_dashboard_records_the_end_without_reentrant_borrow` (H3)

Path: a live dashboard exists, then a WebKit application window is built through
`WindowManager::present`; `window.close()` runs `shutdown → note →
refresh_dashboard`.

Asserts:

- No abort (pre-fix it dies at `dashboard.rs:29`).
- History is exactly `launching, active, unloading, unloaded`.
- The manager is empty, and the dashboard still lists the application.
- Reopening reaches `Active` again and closing gives eight history entries: the
  old token was retired and a new generation was accepted.
- The dashboard reflects the state after the close, so the refresh ran after the
  commit.

### Why these tests would fail before the fix

Each was executed against the unfixed tree first:

| Test | Result before | Panic site |
|---|---|---|
| T1 | SIGABRT (cargo exit 101, signal 6) | `src/core/window_manager.rs:41:33`, `RefCell already borrowed` |
| T2 | SIGABRT | `src/ui/dashboard.rs:29:48`, `RefCell already borrowed` |
| T3 | SIGABRT | `src/ui/dashboard.rs:29:48`, `RefCell already borrowed` |

All three died with `thread caused non-unwinding panic. aborting.` After the
fixes each test passes individually and in the full suite. The tests exercise
the same callbacks that failed; T2 clicks the real dialog button rather than
calling a helper.

No new unit test was added for the underlying coordinator or registry; their
behavior is unchanged.

---

## 5. Lifecycle and persistence invariants verified

- Coordinator remains the only decision path; `shutdown` still calls
  `coordinator::decide` for `Observation::WindowClosed` and `record_window_close`
  only forwards the decision.
- All writes still use `commit_plan`; no direct transition write was added.
- Commit-before-token-allocation and single-use, exact receipts are untouched.
- Token retirement is still generation-bound through `accept_for` with the
  surface identity; the helper passes the same identity as before.
- A failed commit keeps the token and the runtime, and the window drop proceeds:
  the existing "token is kept" warning is preserved.
- `LastKnownRuntime` behavior is unchanged; no coordinator code was edited.
- Callback generation checks and the WebKit runtime destruction path are
  unchanged.
- The H3 test's reopen proves the retired generation cannot block a new one.
- Deletion still removes applications, preferences and history only, and never
  the profile.

---

## 6. Validation

Commands were run from `nexus/` unless shown, with
`CARGO_HOME=/home/derka/freebuff4/.cargo`, `CARGO_NET_OFFLINE=true`, and (for
graphical runs) `DISPLAY=:0`, `TMPDIR=$PWD/target/test-tmp`,
`WEBKIT_DISABLE_DMABUF_RENDERER=1`.

| Command | Result |
|---|---|
| Three focused pre-fix runs | all aborted (see §4) |
| Three focused post-fix runs (`--ignored --exact <name>`) | 3/3 passed, exit 0 |
| `cargo test --locked` (debug) | **208 passed, 0 failed** (147 lib + 61 integration) |
| `cargo test --release --locked` | **207 passed, 0 failed** (146 lib + 61) |
| WebKit graphical, full | **15 passed, 0 failed**, exit 0 |
| Chromium graphical, full run 1 | 22/22 passed, exit 0 |
| Chromium graphical, full run 2 | 22/22 passed, exit 0 |
| Chromium graphical, full run 3 | 22/22 passed, exit 0 |
| `cargo check --locked --all-targets` | exit 0 |
| `cargo build --locked` | exit 0 |
| `make check` (project root, default `PATH`) | exit 0; `fmt: SKIPPED`, `clippy: SKIPPED`; script syntax OK; app and harness tests pass |
| `cargo fmt --check` (`~/.cargo/bin` on `PATH`) | exit 1; **107** hunks in 9 files, identical to the M8 baseline |
| `cargo clippy --locked --all-targets --all-features -- -D warnings` | exit 101; the pre-existing `assertions_on_constants` at `src/core/app_registry.rs:785:23` |

The formatting check has the same count and the same per-file distribution as
before this change (22/8/1/5/19/5/41/1/5); the new test code was formatted
manually so it adds no hunk. The repository-wide formatting debt was not fixed
here; that remains the M8-L3 item.

The clippy failure is the same pre-existing test assertion recorded by M8 and
is not caused by this change; no new lint appears in the changed files.

Chromium runs are reported in full. All three passed; no run was omitted.
No tool was installed.

### Limitations

- The three tests live in the ignored graphical suite, so plain `cargo test`
  still skips them. They need a display and WebKit. This matches the rest of the
  UI coverage.
- T2 creates an unregistered `adw::Application` for the dashboard; GTK prints
  `New application windows must be added after the GApplication::startup signal`
  as a `Gtk-CRITICAL` message. It is test-only and does not affect the assertion.
- The H3 persistence-failure branch (a failed `commit_plan` keeping the token)
  was not driven through the UI; there is no injection point in the registry.
  It is covered by the existing registry/coordinator failure tests and kept
  structurally by `record_window_close` returning `None` on error.

---

## 7. Additional equivalent defects

The immediate call paths were re-read: `ui/dialogs.rs`, `ui/dashboard.rs`,
`ui/launch.rs`, `ui/app_window.rs`, `ui/settings.rs`, `ui/components/`, and the
`refresh_dashboard`/`report_problem` call sites in `chromium/mod.rs`.

Found and fixed: only H1–H3. No fourth case has a guard held across a callback
that re-enters the same cell.

The `add_application` create handler (`dialogs.rs:100`) already binds its result
before `on_created()`, and the dashboard's row callbacks run later, not during
`reload`.

Recorded but **not** changed, because they are not demonstrated reentrancy
defects:

1. `app_window::observe` holds the `webkit_coordinator` `RefMut` across `note`.
   `note` does not touch the coordinator today, so no panic is possible. It is
   the same shape as H3 and should be tightened if `note` ever grows a
   coordinator read.
2. `app_window::start_runtime` holds a shared `registry` borrow across
   `WebRuntime::open` and `load_uri`. WebKit signals are asynchronous, so this
   is latent; a synchronous load callback would re-enter.
3. `WindowManager::present` holds a shared borrow of `windows` across
   `window.present()`; GTK does not call back into the manager there.
4. `ChromiumHost::open` holds shared `runtimes`/`probes` guards across
   `refresh_dashboard`; the dashboard borrows the registry, not those cells.

These are documentation for a later review, not claimed defects.

---

## 8. Remaining risks

- The H3 fix moved notification after persistence. If the registry is deleted
  while a window closes, the existing error path stays: the close is not
  recorded, the token is kept, and the window is destroyed. That was the
  pre-existing behavior.
- The tests prove the current UI path. Any future callback added inside
  `refresh_dashboard` would run after the guards; that is now the required
  shape.
- `close_all` still calls `close()` on each window, which may pump the main
  context in future GTK versions; the map is no longer borrowed, so re-entry is
  safe.
- Repository-wide formatting and the clippy gate remain as M8 left them.

---

## 9. Final Git state

- Branch and HEAD unchanged: `feat/phase-1-foundation`,
  `263a7e8cd44f26f1ae7a1367f7ea69d518321545`.
- No commit, push, stage, stash, rebase or reset.
- Changed for this phase: `nexus/src/core/window_manager.rs`,
  `nexus/src/ui/dialogs.rs` (newly modified; they were clean), and
  `nexus/src/ui/app_window.rs`, `nexus/tests/webkit_graphical.rs` (already
  modified at baseline).
- New file: `nexus/research/phase-2b.4/M8_1_REMEDIATION_REPORT.md`.
- The historical M8 report was not modified (it remains untracked, as at
  baseline).
- Final measured status: **38 entries** — the 35 baseline entries, the two newly
  modified files, and this report. `git diff --name-only` contains only the 17
  baseline-and-phase files listed above; no other file was touched.

---

## 10. Verdict

**PASS.**

- All three reentrancy defects are corrected at the borrow-release boundary,
  not hidden.
- Each original abort path now has a graphical regression test that failed
  before the fix with the same panic and passes after it.
- No guard remains held across the reentrant callback in H1–H3.
- Registry and lifecycle state are committed before notification and verified
  after each operation.
- Coordinator, token, generation and persistence invariants are unchanged.
- Debug, release, WebKit graphical and three Chromium graphical runs pass;
  `check`, `build` and `make check` pass.
- Only the three source files and the test file changed; formatting and clippy
  debt is pre-existing and untouched.

M8.2 or M9 was not started.
