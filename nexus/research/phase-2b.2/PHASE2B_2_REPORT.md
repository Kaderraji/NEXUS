# NEXUS Phase 2B.2 — WebKitGTK 6 Runtime Integration

**Phase:** 2B.2 (implementation, second stage of 2B)
**Branch:** `feat/phase-1-foundation` (uncommitted, as the phase requires)
**Date:** 2026-12-10
**Gate verdict:** PASS (see §14)

---

## 1. Executive summary

Phase 2B.2 is the first phase in which NEXUS runs an actual browser. A registered
application now opens in a real GTK4/libadwaita window containing a WebKitGTK 6
web view, with its own `WebKitNetworkSession`, its own website-data directories,
its own persistent SQLite cookie jar, and its own web process. The dashboard
remains the entry point and was not redesigned.

What was delivered:

1. **A WebKit engine module** (`src/webkit.rs`) with explicit engine-specific
   operations and no speculative cross-engine trait. It prepares the profile
   layout from Phase 2B.1, builds the persistent session, constructs the view,
   and reports load/permission/termination/policy events to the UI.
2. **A real application window** (`src/ui/app_window.rs`) that embeds the view,
   reflects the application identity, maps runtime events onto the existing
   lifecycle table, and records lifecycle events through `AppRegistry` only.
3. **Verified per-application isolation** of cookies, `localStorage`, IndexedDB
   and service-worker registrations, including after a genuine process restart.
4. **Failure handling**: main-frame load failure → `Error` with Retry; web
   process termination → `Crashed` with Recover; recovery rebuilds the runtime
   without touching the profile. No automatic retries, no automatic unloading.
5. **Conservative security defaults**: permissions denied, popups/downloads/file
   choosers refused, navigation restricted to `http`/`https` (plus WebKit's own
   `about`/`blob`/`data`), no WebKit security setting relaxed.

Evidence: **72 headless tests** and **8 graphical integration tests** pass, all
required build/lint gates are green, and the browser storage claims below are
backed by restart and cross-profile tests rather than by configuration alone.

No Chromium/Brave integration was written.

---

## 2. Architecture implemented

```text
Dashboard (existing)
  └─ WindowManager::present
       └─ ui::app_window::build
            ├─ AppRegistry::profile(app)      read profile / state
            ├─ AppRegistry::transition(...)   lifecycle events only
            └─ WebRuntime::open
                 ├─ ProfileStorage::prepare   verify owner, create webkit/
                 ├─ ProfileStorage::open_session
                 │    └─ NetworkSession (non-ephemeral, data/cache dirs,
                 │         Sqlite cookie persistence)
                 └─ WebView (one WebProcess) ── signals ── WebEvent
                                                      └─ app_window maps to
                                                         lifecycle / status page
```

Module responsibilities added or completed:

| Module | Owns | Must not |
|---|---|---|
| `webkit` | profile engine layout, session/cookie persistence, view construction, event translation, shutdown | write lifecycle rows, read the dashboard, know UI text |
| `ui::app_window` | native window, embedded view, loading/error/status pages, retry/recover/delete actions | call SQL, construct sessions directly |
| `core::window_manager` | one window per application, reuse, close tracking | read the database |

`WebRuntime` is a plain RAII object held by the window surface. Dropping it
terminates the web process; closing the window destroys the surface and therefore
the runtime. No WebKit object leaves the GLib main context.

---

## 3. Verified APIs and versions

| Component | Installed | Rust binding |
|---|---|---|
| WebKitGTK | 2.52.6 | `webkit6` 0.6.1, feature `v2_42` |
| GTK | 4.22.4 | `gtk4` 0.11.5, feature `v4_18` |
| libadwaita | 1.9.1 | `libadwaita` 0.9.2, feature `v1_9` |
| SQLite | 3.46.1 (system) | `rusqlite` 0.43.0 |

APIs used and verified against the installed crate source:

- `NetworkSession::builder().data_directory(..).cache_directory(..).is_ephemeral(false).build()`
- `NetworkSession::cookie_manager()` → `CookieManager::set_persistent_storage(path, CookiePersistentStorage::Sqlite)`
- `WebView::builder().network_session(&session).settings(&settings).build()`
- `load_uri`, `reload`, `terminate_web_process`, `is_web_process_responsive`, `uri`
- `load-changed` (`Started`/`Finished`), `load-failed`, `web-process-terminated`
- `decide-policy` + `NavigationPolicyDecision`, `permission-request`, `create`,
  `run-file-chooser`, `download-started`
- `evaluate_javascript` (tests and diagnostics)

Corrections against Phase 2A / the architecture report, found by inspecting the
installed source rather than assuming:

1. **Cookie persistence is explicit.** A non-ephemeral `NetworkSession` with a
   data directory did **not** persist cookies by itself; the restart test failed
   until `set_persistent_storage(..., Sqlite)` was called. This confirms the
   Phase 2A warning.
2. **No `OutOfMemory` variant.** The enum variant is
   `WebProcessTerminationReason::ExceededMemoryLimit`; it is mapped to
   `TerminationReason::OutOfMemory`.
3. **Version functions live under `webkit6::functions::*`**, not at the crate
   root, and `gio` is re-exported as `webkit6::gio`.
4. **The feature that gates the session directory API is `v2_42`** in
   `webkit6` 0.6.1 (the earlier report said 2.40; the crate feature is `v2_42`).
5. **GTK is main-thread-only.** The default Rust test harness runs every test on
   a worker thread; the first test initialised GTK on its thread and later tests
   panicked with "libadwaita may only be used from the main thread". The
   graphical suite therefore uses a custom `harness = false` runner that runs
   all tests sequentially on the process main thread.

---

## 4. Profile and session ownership

```text
~/.local/share/nexus/profiles/
└─ <profile-uuid>/                 0700   owner.json (0600) from Phase 2B.1
   └─ webkit/                      0700   created on first launch
      ├─ data/                     0700   localStorage, IndexedDB, service workers
      ├─ cache/                    0700   network cache
      └─ cookies.sqlite            WebKit-managed persistent cookie jar
```

The cookie database is created by WebKit inside the `0700` engine directory;
NEXUS does not chmod WebKit's file itself, and the parent's mode keeps it private
to the user.

- Paths come from the profile UUID and the validated `profiles.storage_path`;
  display names never reach a path. `ProfileStore::verify_record` still rejects
  relative, traversing or mismatched stored paths.
- `BrowserEngine::Auto` is resolved to WebKit at launch. The stored preference is
  **not** rewritten; the profile's `owner.json` keeps saying `auto`, and the
  WebKit directory is the one used.
- A Chromium profile is refused with an error. NEXUS does not open a Chromium
  `--user-data-dir` as a WebKit session.
- `Missing`/`Empty` roots are recreated (there is no data to lose); `Foreign`,
  `Corrupt` and `Unavailable` roots are errors and are never adopted, replaced or
  deleted. There is no ephemeral fallback.
- One `WebRuntime` per application: one session, one view, one web process. No
  session or view is shared, cached or pooled.

---

## 5. Cookie persistence evidence

The restart test runs two **separate OS processes** of the test binary against the
same temporary data directory:

1. child process opens the app, writes a cookie, `localStorage`, an IndexedDB
   record and registers a service worker, then exits;
2. a second child process reopens the same profile and reads them back.

Observed output:

```text
restart state: {"cookie":"nexus_test=persist","idb":"persist","local":"persist"} sw_registrations=1
```

The cookie survives a full process exit because `cookies.sqlite` is written by
`set_persistent_storage` in the profile's `webkit/` directory. This is the
regression that would have shipped silently if isolation alone had been tested.

---

## 6. localStorage, IndexedDB and service-worker results

| Storage | Persists across restart | Isolated between A and B | Evidence |
|---|---|---|---|
| Cookies | **yes** | **yes** | restart test; both isolation directions |
| `localStorage` | **yes** | **yes** | restart `"local":"persist"`; B sees `null` |
| IndexedDB | **yes** | **yes** | restart `"idb":"persist"`; B sees `"missing"` |
| Service worker registration | **yes** | **yes** | restart `sw_registrations=1`; B reports `0` |

Scope of the claim: for service workers only **registration persistence and
isolation** were measured. Offline interception, precache contents and update
behaviour were not tested and are not claimed. Cache contents beyond the fact
that a per-profile cache directory is configured were not inspected per file.

---

## 7. Isolation test results

Two applications run simultaneously against the same test server, each with its
own profile:

1. A writes a unique cookie, `localStorage` key, IndexedDB record and registers a
   service worker.
2. B reads: cookie does not contain A's cookie, `localStorage` is `null`,
   IndexedDB reports `missing`, service-worker registrations are `0`.
3. B then writes its own values; A still sees only its own cookie
   (`nexus_test=persist`) and its own `localStorage`.

Additionally, three applications were opened at once: all three loaded, all three
were responsive, all three profile paths were distinct, and dropping one runtime
left the other two responsive and able to evaluate JavaScript.

No application can observe another's session because no session, view or data
directory is shared.

---

## 8. Runtime lifecycle and failure handling

| Observation | Recorded transition |
|---|---|
| Window opens, app `Installed`/`Unloaded`/`Error` | `→ Launching` |
| Window opens while row says `Active`/`Idle` | `→ Crashed → Recovering` (the old process no longer exists) |
| First `http`/`https` main-frame load finished | `Launching/Recovering → Active` |
| Main-frame load failed during launch/recovery | `→ Error` |
| Web process crashed / exceeded memory limit | `Active/Idle → Crashed`; `Launching/Recovering → Error` |
| Recover clicked | `Crashed → Recovering`, runtime rebuilt, `→ Active` on load |
| Retry clicked after `Error` | `Error → Launching`; URL re-read from the registry |
| Window closed while `Active`/`Idle` | `Unloading → Unloaded` |
| Window closed before the first load | `Launching → Error` |

Details that matter:

- **Active is not "a window appeared".** A new WebKit view first finishes an
  internal `about:blank` load; that event is ignored. Only an `http`/`https`
  main-frame `Finished` moves the application to `Active`.
- **Retry uses the current database row.** The window no longer caches the launch
  URL; an invalid URL fixed while the error page is open is picked up on Retry.
- **Stale signals are dropped.** Each runtime carries a generation number; after
  a view is replaced, callbacks queued by the old view cannot change the new
  state. This was observed as duplicate failure events from the discarded view
  before the guard was added.
- **Recovery rebuilds rather than reloads.** The experiment required by the brief
  was run: after killing the web process, `view.reload()` **did** revive a process
  (`reload_after_crash revived=true`, new PIDs). NEXUS nevertheless rebuilds the
  session and view on Recover: the crashed view's state is undefined, the
  lifecycle needs an explicit `Crashed → Recovering → Active` sequence, and
  rebuilding re-runs profile/session initialization. The cookie written before
  the crash was present after recovery.
- **No automatic retry or unload loop.** Nothing retries a failure; nothing
  terminates a healthy runtime.
- **Process exit.** Closing NEXUS closes windows, drops runtimes and terminates
  every web process. If NEXUS is killed, the last row can still say `Active`;
  the next open records `Crashed` and recovers into a new process using the same
  persistent profile.

---

## 9. Security decisions

- **No WebKit setting is relaxed.** `enable_web_security`,
  `allow_universal_access_from_file_urls`, developer extras and TLS bypasses keep
  their safe defaults. JavaScript may not open windows automatically.
- **Permission requests are denied by default** (media, geolocation,
  notifications, clipboard, other). There is no permission UI in this phase; the
  limitation is explicit rather than a silent grant.
- **Popups are refused** (`create` returns no view). `target="_blank"` links do
  nothing.
- **Downloads are cancelled** as soon as they start; no file is written because
  there is no destination or download UI.
- **File chooser / uploads are refused.**
- **Navigation policy**: `http`/`https` must pass `validate_web_url`; `about`,
  `blob` and `data` are permitted as WebKit-internal locations; `file`,
  `javascript`, `ftp`, `chrome` and custom schemes are refused and reported as
  `NavigationBlocked`. A page-initiated `http → file` navigation is blocked by
  WebKit's own local-resource rule before the policy callback; the test verifies
  the page does not move, and `WebRuntime::load("file:…")` is also rejected by
  NEXUS validation before WebKit sees it.
- **No secrets in logs.** URLs are reduced to scheme/host/port before logging, so
  query strings and fragments (tokens, one-time codes) never reach the log file.
  Cookie values are never logged.
- The web content never receives profile paths, the database or NEXUS state.

---

## 10. Resource measurements

Method: one isolated run of the measurement test (nothing else in the process but
the test harness, a local `127.0.0.1` HTTP server thread and WebKit), PSS summed
over the test process and all descendant processes (`smaps_rollup`), sampled after
the page reported `Finished`. Debug build, trivial static HTML page, Xephyr
display with software rendering. Two consecutive isolated runs agreed within
~1 MiB, so one run is reported:

| State | Tree PSS (KiB) | Tree PSS (MiB) |
|---|---|---|
| Baseline (GTK/WebKit initialised, no runtime) | 121,970 | 119.1 |
| 1 runtime | 202,039 | 197.3 |
| 2 runtimes | 222,269 | 217.1 |
| 3 runtimes | 241,934 | 236.3 |
| 4 runtimes | 261,417 | 255.3 |
| 5 runtimes | 280,734 | 274.2 |
| After closing all runtimes | 143,743 | 140.4 |
| Reopen one profile (warm) | 202,538 | 197.8 |

Marginal cost: ~78 MiB for the first runtime (includes the WebKit process model
and one-time setup) and ~19–20 MiB for each additional runtime on this page.

Launch/load timings (same run):

| Operation | Time |
|---|---|
| Cold launch (first load, per runtime) | 210–234 ms |
| Warm reopen (new session + process, persisted profile) | 212–236 ms |
| Reload of a loaded page | 16–21 ms |

**Do not read this as a memory-reduction result.** The page is a trivial local
document and the build is unoptimised, so the numbers are not comparable to
Phase 0.5's real-site measurements (1,439.3 MiB at five apps). They are here to
establish the per-runtime cost of this implementation, not to revive the "lighter
than a browser PWA" claim, which Phase 0.5 retired. No scheduler, memory pressure
policy or automatic unloading was added.

---

## 11. Files changed

Added in this phase:

| Path | Purpose |
|---|---|
| `nexus/src/webkit.rs` | profile storage, persistent session, view, events, security policy |
| `nexus/tests/webkit_tests.rs` | 8 headless tests for the storage/profile contract |
| `nexus/tests/webkit_graphical.rs` | 8 graphical integration tests + custom main-thread harness |
| `nexus/research/phase-2b.2/PHASE2B_2_REPORT.md` | this report |

Modified in this phase:

| Path | Change |
|---|---|
| `nexus/Cargo.toml` | `webkit6` dependency (`v2_42`), graphical test target (`harness = false`) |
| `nexus/Cargo.lock` | WebKit/GTK binding dependency graph |
| `nexus/src/lib.rs` | expose `webkit`, update crate documentation |
| `nexus/src/ui/app_window.rs` | real window, runtime ownership, lifecycle mapping, retry/recover/delete |
| `nexus/docs/ARCHITECTURE.md` | WebKit runtime section, threading/test-harness note, omissions |
| `nexus/docs/LIFECYCLE.md` | runtime transition mapping, process-exit behaviour |
| `docs/STATUS.md`, `docs/MEMORY.md` | status and durable findings |

Still uncommitted from Phases 2B.1/2B.1.1 (not changed by this phase): migrations
002/003, `src/profiles.rs`, profile tests and their reports. No Chromium, no
dependency upgrades, no system packages, no commit/push.

---

## 12. Known limitations

1. **Chromium is not implemented.** Applications with a `Chromium` profile show
   an error and are not opened. `Auto` resolves to WebKit for now; the stored
   preference is unchanged. There is no cross-engine migration.
2. **No download support.** Every download is cancelled.
3. **No popup windows.** `target="_blank"` and `window.open` do not create a
   NEXUS window.
4. **No file uploads.** The file chooser is cancelled.
5. **All permission requests are denied** (camera, microphone, geolocation,
   notifications, clipboard). There is no permissions UI.
6. **Service workers**: registration persistence/isolation is verified; offline
   interception and precache behaviour are not.
7. **Per-type storage verification is limited** to cookies, `localStorage`,
   IndexedDB and service-worker registration. The session's data/cache directories
   are configured, but other website-data types were not inspected individually.
8. **No profile deletion, backup, restore or engine migration.** Data is retained
   by design.
9. **No automatic unloading, scheduler, memory-pressure policy or active-call
   detection.**
10. **Crash recovery rebuilds the runtime.** `reload()` was observed to revive a
    crashed process, but NEXUS deliberately rebuilds to re-run profile/session
    initialization and keep the lifecycle sequence explicit.
11. **Measurement is single-page, debug-build, single-sample**, with GTK/WebKit
    baseline included and no settle window beyond `Finished`. It is not comparable
    to Phase 0.5.
12. **Graphical tests need a real display** (Xephyr/Xvfb acceptable) and are not
    part of `cargo test`; they run under `--ignored` with the custom harness.
13. **Window state after a hard NEXUS kill** can remain `Active` until the next
    open records `Crashed → Recovering`; there is no startup reconciliation pass.
14. **A crashed runtime's profile is retained and reused**, but profile
    corruption is only detected at prepare time; there is no repair tool.

---

## 13. Exact validation commands and results

Run from `nexus/` with `HOME=/home/derka`, `CARGO_HOME` pointing at the populated
crate cache, and `CARGO_NET_OFFLINE=true` (the host's crates.io connection drops;
all dependencies were already resolved and cached):

```text
cargo fmt --check
  → fmt: OK

cargo clippy --locked --all-targets --all-features -- -D warnings
  → clippy: OK

cargo check --locked --all-targets
  → Finished `dev` profile

cargo test --locked
  → unit (src/lib.rs)              27 passed
  → tests/database_tests.rs        17 passed
  → tests/lifecycle_tests.rs        8 passed
  → tests/profile_tests.rs          5 passed
  → tests/registry_tests.rs         7 passed
  → tests/webkit_tests.rs           8 passed
  → graphical target: "8 graphical tests skipped" (requires --ignored/display)
  → total 72 passed, 0 failed

cargo build --locked
  → Finished `dev` profile

make check (repo root)
  → harness build/test, app build/test, fmt: OK, clippy: OK,
    python and bash syntax OK, exit 0
```

Graphical suite, run with `DISPLAY=:98`, `GDK_BACKEND=x11`,
`WEBKIT_DISABLE_DMABUF_RENDERER=1`:

```text
cargo test --locked --test webkit_graphical -- --ignored --test-threads=1 --nocapture

test cookies_local_storage_indexeddb_and_service_worker_survive_a_restart
  → restart state: {"cookie":"nexus_test=persist","idb":"persist","local":"persist"}
    sw_registrations=1 ... ok
test profiles_do_not_share_cookies_local_storage_or_indexeddb ... ok
test three_applications_run_in_independent_windows_and_one_can_close_alone ... ok
test window_activation_unload_and_reopen_follow_the_lifecycle
  → lifecycle: ["launching","active","unloading","unloaded",
                "launching","active","unloading","unloaded"] ... ok
test a_network_failure_is_recorded_and_retry_recovers_after_the_url_is_fixed ... ok
test a_crashed_web_process_is_detected_and_recovered_without_losing_the_profile
  → killed web processes: 3
  → reload_after_crash revived=true processes=[…] ... ok
test navigation_to_a_local_file_is_refused ... ok
test measure_runtime_memory_and_launch_cost ... ok

8 test(s) passed
```

The two `child_*` phases are internal: the restart test spawns them as separate
processes; they are not counted in the eight.

Evidence runs used disposable temporary directories and a local HTTP server on
`127.0.0.1`; no live account, credential or production data was involved.

---

## 14. Gate verdict

| Criterion | Result | Evidence |
|---|---|---|
| Real WebKitGTK runtime integration | **Pass** | real windows/views; 8 graphical tests |
| Correct per-application session ownership | **Pass** | one session/view/process per app; three-app test; isolation test |
| Persistent cookie storage | **Pass** | explicit SQLite persistence; restart test |
| Verified localStorage and IndexedDB persistence and isolation | **Pass** | restart JSON; both isolation directions |
| Service-worker behaviour verified or classified | **Pass** | registration persists and is isolated; interception not claimed |
| Multiple simultaneous application windows | **Pass** | three runtimes, independent close |
| Correct lifecycle state transitions | **Pass** | transition table + recorded history test |
| Web-process failure detection and explicit recovery | **Pass** | kill → `Crashed` → Recover → `Active`; cookie preserved |
| No profile data loss | **Pass** | profile retained across close/reopen/crash; corrupt root untouched |
| No unauthorized Chromium integration | **Pass** | none present; Chromium profile refused |
| All required build and test gates pass | **Pass** | §13 |

**Verdict: PASS**, with the limitations in §12. The most important residual gap
is that only cookie/`localStorage`/IndexedDB/service-worker-registration
persistence was individually proven; other website-data types are configured but
not separately tested. Service workers are verified only as persistent
registrations, not as offline workers.
