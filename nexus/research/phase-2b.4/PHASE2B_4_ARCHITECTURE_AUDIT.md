# NEXUS Phase 2B.4 — Unified Lifecycle Management: Architecture Audit

**Date:** 2026-12-10
**Branch:** `feat/phase-1-foundation`
**HEAD:** `44482a0db8d44de06b00e6c7c1132705542d121b` (19 commits)
**Scope:** planning and inspection only. No source, test, schema, dependency, UI or
prior report was modified. The only file added is this report.
**Verdict:** **PROCEED with a thin lifecycle coordinator (Option 2)** — but
implementation must not begin until the working tree is committed (five accepted
phases are uncommitted) and the contract in §8 is adopted as written. See §12.

---

## 0. Evidence conventions

| Label | Meaning |
|---|---|
| **VERIFIED** | Established directly from the source in this tree, or from a test executed during this audit. |
| **INFERRED** | Follows from inspected code but was not exercised here. |
| **UNKNOWN** | Cannot be established with the current evidence. |
| **DEFECT** | Incorrect behaviour reproducible from the code (and, where noted, from a recorded test). |

Every significant claim cites `path:line-range` and the type/function. Test
counts below come from commands actually run in this audit; graphical suites were
**not** run (they are `#[ignore]` by default) and nothing in this report claims
otherwise.

### Commands used

```bash
cd /home/derka/Documents/Proj/light
git status --porcelain=v1
git rev-parse HEAD
git rev-list --count HEAD
find nexus/src nexus/tests -name '*.rs' | sort | xargs wc -l
cat docs/STATUS.md
cat nexus/docs/LIFECYCLE.md

cd nexus
grep -n 'fn <name>' src/chromium/mod.rs src/ui/app_window.rs src/core/*.rs
sed -n '<range>p' src/chromium/mod.rs src/core/lifecycle.rs src/database/*.rs
cat data/migrations/001_initial.sql data/migrations/002_profile_integrity.sql \
    data/migrations/003_profile_uniqueness.sql
cargo test --locked
```

`cargo test --locked` result (this audit, headless only):

```
unittests src/lib.rs        64 passed
tests/chromium_tests.rs      8 passed
tests/database_tests.rs     17 passed
tests/lifecycle_tests.rs     8 passed
tests/profile_tests.rs       5 passed
tests/registry_tests.rs      7 passed
tests/webkit_tests.rs        8 passed
                            ---------
                            117 passed, 0 failed
tests/chromium_graphical.rs  skipped (10 graphical tests, #[ignore])
tests/webkit_graphical.rs    skipped (8 graphical tests, #[ignore])
```

No graphical or real-browser test was executed by this audit. Statements about
the graphical suites refer to the evidence recorded by Phases 2B.2–2B.3.1 and are
labelled as prior evidence, not as results obtained here.

---

## 1. Executive summary

NEXUS now has two runtime backends with genuinely different ownership models, and
each backend owns its own lifecycle decisions end to end:

* **WebKitGTK** (`src/webkit.rs`, `src/ui/app_window.rs`) is an embedded runtime
  whose lifetime equals a GTK window's; the UI module maps WebKit signals to
  `AppState` and writes the transitions itself.
* **Chromium family** (`src/chromium/`) is an external process tree that NEXUS
  observes through `/proc` and `xwininfo`/`xprop`; a monitor thread plus a
  main-context timer maps observations to `AppState` and writes transitions.

Both write through the same registry (`AppRegistry::transition`,
`src/core/app_registry.rs:195-230`) and the same state machine
(`src/core/lifecycle.rs:92-126`), so persistence and validation are already
unified. What is **not** unified is the decision layer: two independent
"which state does this event mean, and what must be reconciled first" maps exist,
and they already disagree in ways that matter (§6).

The audit found:

* **4 confirmed code defects** in lifecycle decisions (D1–D4) and **1 documentation
  defect** (D5). The sharpest is D2: after the 15 s startup timeout the code asks
  for `Crashed` from `Launching`/`Recovering`, the state machine rejects it, and
  the row is left in `Launching`/`Recovering` for ever with nothing observing the
  browser (`src/chromium/mod.rs:842-866` vs `src/core/lifecycle.rs:95,101`).
  `docs/LIFECYCLE.md` and the code comment both say the outcome should be `Error`.
* **7 unresolved risks** (R1–R7), the most consequential being the absence of any
  startup reconciliation for an external runtime that outlives NEXUS (R1).
* No evidence that a deep runtime abstraction is needed or safe. The engines do
  not share close, recovery or observation mechanics, and the two places where
  unification pays are narrow: **entry reconciliation** and
  **observation → transition mapping**.

**Recommendation:** a thin, application-level `LifecycleCoordinator` (Option 2)
that owns request validation, reconciliation policy, transition ordering,
persistence and UI notification, while each backend keeps its mechanics. It is
the smallest design that fixes the *class* of defect found here, not just the four
instances. §7 compares all three options; §8 defines the contract.

---

## 2. Current architecture map

### 2.1 Module responsibilities

| Module | Owns | Key items | Lines |
|---|---|---|---|
| `src/core/lifecycle.rs` | The state vocabulary and the transition table | `AppState`, `allowed_next`, `check_transition` | 1-170 |
| `src/core/events.rs` | The persisted event shape | `LifecycleEvent` | 1-21 |
| `src/core/app_registry.rs` | The only writer of lifecycle state; app CRUD; profile lifecycle | `AppRegistry::{state, transition, create_app, update_app, delete_app, history}` | 20-232 |
| `src/database/repositories.rs` | SQL access | `LifecycleRepository::{insert, latest_state, history}`, `AppRepository` | 1-329 |
| `src/database/migrations.rs` | Schema versions 1–3 | `run`, `apply` | 1-93 |
| `src/models/app.rs` | App record, engine enum, URL validation | `AppConfig`, `BrowserEngine`, `validate_web_url` | 1-218 |
| `src/profiles.rs` | Profile directories, ownership, inspection | `ProfileStore`, `ProfileLayout`, `ProfileState` | 1-591 |
| `src/ui/launch.rs` | Engine dispatch for Open | `open` | 1-33 |
| `src/core/window_manager.rs` | One embedded window per application | `WindowManager::{present, close_all}` | 1-61 |
| `src/ui/app_window.rs` | WebKit window + WebKit lifecycle decisions | `build`, `entry_state`, `launch`, `handle_event`, `shutdown` | 1-530 |
| `src/webkit.rs` | WebKitGTK runtime mechanics | `ProfileStorage`, `WebRuntime`, `WebEvent` | 1-632 |
| `src/chromium/mod.rs` | Chromium runtime tracking, decisions, monitor | `ChromiumHost`, `entry_transitions`, `Phase`, `enforce_timeouts`, `apply_launch`, `apply_observation`, `fail`, `classify_exit` | 1-1289 |
| `src/chromium/process.rs` | Process identity (`/proc`) | `ProcessIdentity`, `is_alive`, `main_process`, `singleton_lock_owner` | 1-556 |
| `src/chromium/x11.rs` | Window attribution | `list_windows`, `app_windows_of`, `WindowInfo` | 1-379 |
| `src/chromium/profile.rs` | Chromium profile layout, `browser.json` | `ChromiumProfile` | 1-336 |
| `src/chromium/exec.rs` | Bounded subprocess execution | `run` | 1-182 |
| `src/chromium/discovery.rs` | Finding/verifying an installed browser | `discover_default_in`, `verify_recorded` | 1-481 |
| `src/application.rs` | The shared context; shutdown wiring | `AppContext::{build, report_problem, refresh_dashboard}` | 1-175 |
| `src/ui/dashboard.rs` | List, Open/Delete entry points, refresh action | `Dashboard::reload` | 1-210 |
| `src/ui/dialogs.rs` | Add / delete confirmation | `confirm_delete` | 1-165 |

### 2.2 Lifecycle responsibility map (audit objective A)

| Responsibility | Current owner | Where |
|---|---|---|
| Lifecycle vocabulary | Core | `AppState` + table, `src/core/lifecycle.rs:16-126` |
| Transition validation | Core | `AppState::check_transition`, `src/core/lifecycle.rs:114-126` |
| State persistence | Core | `AppRegistry::transition`, `src/core/app_registry.rs:195-230` (one transaction: insert event + `touch`) |
| State derivation | Core | `AppRegistry::state` → `LifecycleRepository::latest_state`, `src/core/app_registry.rs:188-192`, `src/database/repositories.rs:262-280` |
| Event log | Core | `LifecycleEvent`, `LifecycleRepository::insert`, `src/core/events.rs:11-21`, `repositories.rs:198-214` |
| WebKit runtime creation | WebKit adapter | `WebRuntime::open`, `src/webkit.rs:278-330`; called from `app_window::launch`, `src/ui/app_window.rs:262-360` |
| WebKit runtime destruction | WebKit adapter + window lifetime | `impl Drop for WebRuntime`, `src/webkit.rs:389-396`; `Surface.runtime.take()` on close/crash, `src/ui/app_window.rs:440-458, 500-505` |
| WebKit signal observation | UI glue | `build_view` handlers, `src/webkit.rs:398-520`; mapped in `app_window::handle_event`, `src/ui/app_window.rs:368-460` |
| WebKit entry reconciliation | UI glue | `app_window::entry_state`, `src/ui/app_window.rs:216-244` |
| Chromium launch | Chromium adapter | `ChromiumHost::open`, `src/chromium/mod.rs:555-648`; worker `launch_externally`, `mod.rs:314-452` |
| Chromium process/window observation | Chromium adapter | `scan`, `mod.rs:454-495`; timer `tick`, `mod.rs:735-743`; `apply_observation`, `mod.rs:947-1073` |
| Chromium entry reconciliation | Chromium adapter | `entry_transitions`, `src/chromium/mod.rs:198-220` |
| Chromium runtime end | Chromium adapter | `classify_exit`, `mod.rs:1141-1160`; `End`, `mod.rs:1132-1136` |
| Recovery | Both, separately | WebKit: Retry button → `launch`, `src/ui/app_window.rs:186-197`; Chromium: Open on `Crashed` → `Recovering`, `mod.rs:198-206` |
| Duplicate prevention | Both, separately | WebKit: `WindowManager::present` map, `src/core/window_manager.rs:30-37`; Chromium: `ChromiumHost::open` map guard `mod.rs:562-567`, process scan `mod.rs:367-407`, Chromium's own singleton |
| Generation protection | Both, separately | WebKit: `Surface.generation`, `src/ui/app_window.rs:42-45, 323-337`; Chromium: `Runtime.generation` + `ChromiumHost::generation`, `mod.rs:222-235, 870-885, 953-970` |
| Startup reconciliation | **Nobody** | No call at `AppContext::build`, `src/application.rs:53-70`; `ChromiumHost::new` starts empty and the monitor starts only on the first Open, `mod.rs:500-520, 711-733` |
| Error propagation (WebKit) | UI glue | `transition()` logs instead of propagating, `src/ui/app_window.rs:246-259`; failures shown on the window's status page |
| Error propagation (Chromium) | Chromium adapter | `fail()`, `mod.rs:1076-1102`; dialogs via `AppContext::report_problem`, `src/application.rs:72-96` |
| UI notification | Core → weak dashboard action | `AppContext::refresh_dashboard`, `src/application.rs:98-121`; `Dashboard::reload`, `src/ui/dashboard.rs:23-80` |
| Delete vs runtime | Split | `AppRegistry::delete_app` deletes rows only (`app_registry.rs:179-186`); Chromium prunes tracking (`mod.rs:773-793`); WebKit does nothing (§6 D4) |

### 2.3 Call paths

**Open, WebKit** (`up` to the first persisted transition):

```
Dashboard row Open  (src/ui/dashboard.rs:78-84)
  → ui::launch::open                       src/ui/launch.rs:20-33
  → WindowManager::present                 src/core/window_manager.rs:30-54
  → app_window::build                      src/ui/app_window.rs:48-207
  → app_window::entry_state                src/ui/app_window.rs:216-244
      → AppRegistry::transition (Launching | Crashed→Recovering)
  → app_window::launch                     src/ui/app_window.rs:262-360
      → AppRegistry::transition(next)
      → WebRuntime::open                   src/webkit.rs:278-330
      → view.load_uri                      src/webkit.rs:308
  → WebEvent::Loaded (http/https)
      → AppRegistry::transition (Active)   src/ui/app_window.rs:378-393
```

**Open, Chromium** (`spawn()` is deliberately *not* evidence):

```
Dashboard row Open  (src/ui/dashboard.rs:78-84)
  → ui::launch::open                       src/ui/launch.rs:20-27
  → ChromiumHost::open                     src/chromium/mod.rs:555-648
      → AppRegistry::{require_app, profile, state}
      → entry_transitions(state)           src/chromium/mod.rs:198-220
      → AppRegistry::transition (0..2 events)  mod.rs:602-607
      → Runtime{ generation, pending }     mod.rs:610-633
      → worker request                     mod.rs:635-641
  [worker thread] launch_externally        src/chromium/mod.rs:314-452
      → process::find_by_profile → adopt or spawn
  [main context] tick → drain_responses    mod.rs:735-771
      → apply_launch                       mod.rs:870-917
          → transition(Active) only if a window was attributed
  [main context] scan (1 Hz)               mod.rs:454-495
      → apply_observation                  mod.rs:947-1073
          → Active | Idle | Unloaded | Crashed | Error
```

**Close:** WebKit window `close_request` → `shutdown` → `Unloading→Unloaded` then
runtime drop (`app_window.rs:200-204, 472-505`). Chromium has no close action;
the user closes the browser window, and the monitor classifies it (`mod.rs:1000-1073`).

---

## 3. Engine comparison (audit objective B)

Legend: **V** = verified from source in this tree; **I** = inferred from source,
not exercised; **U** = unknown/unestablished.

| Concern | WebKitGTK | Chromium |
|---|---|---|
| **Runtime ownership** | Embedded in the NEXUS process: one `WebKitNetworkSession` + one `WebView` per application, owned by `Surface.runtime` and equal to the window lifetime (`src/webkit.rs:262-396`, `src/ui/app_window.rs:28-46`). **V** | External process tree. NEXUS owns only metadata (profile + identity) and never the browser's lifetime (`src/chromium/mod.rs:1-60`). **V** |
| **Launch completion evidence** | `LoadEvent::Finished` whose URI is `http`/`https`; the initial `about:blank` is ignored (`src/ui/app_window.rs:378-390`). **V** | A normal X11 window whose `_NET_WM_PID` is the main process carrying this profile's marker; a successful `spawn()` proves nothing (`mod.rs:314-452, 870-917`, `src/chromium/x11.rs:150-162`). **V** |
| **Active detection** | Load finished while the row is `Launching`/`Recovering` (`app_window.rs:383-393`). **V** | Scan attributes a window while `Phase::Running` (`mod.rs:1016-1029`). **V** |
| **Idle detection** | **None.** WebKit never writes `Idle`; the state is only read (`app_window.rs:228-238, 475-478`; grep of every `AppState::Idle` write). **V** | Two consecutive empty scans with the main process alive (`mod.rs:1016-1039`, `EMPTY_POLL_LIMIT` at `mod.rs:86`). **V** |
| **Clean close evidence** | Window `close_request` → `Unloading→Unloaded`; the runtime is then dropped and the web process ends (`app_window.rs:472-505`, `webkit.rs:389-396`). **V** | Child exit status success when NEXUS owns the real process, otherwise `SingletonLock` absent (`mod.rs:1141-1160`, `src/chromium/profile.rs:197-202`, `process.rs:350-360`). **V** |
| **Unexpected exit evidence** | `web_process_terminated` with a failure reason; `TerminatedByApi` is filtered (`webkit.rs:96-140, 470-480`, `app_window.rs:400-440`). **V** | Child status non-zero/signal, or `SingletonLock` left behind (`mod.rs:1141-1160`). **V** |
| **Recovery mechanism** | Rebuild the session and view in-process; a fresh `generation` drops stale signals (`app_window.rs:186-197, 262-360`). **V** | Reconcile the process first; adopt its window, refuse a windowless duplicate, or spawn; new runtime generation (`mod.rs:367-430, 870-917`). **V** |
| **Duplicate prevention** | `WindowManager` map keyed by application id (`src/core/window_manager.rs:30-37`). **V** | `ChromiumHost` map guard + `/proc` scan before spawn + Chromium's singleton (`mod.rs:562-567, 367-407`). **V** |
| **Startup reconciliation** | None at startup; on window open `entry_state` treats `Active/Idle` as a lost runtime (`Crashed→Recovering`) — correct, because the runtime died with the previous process (`app_window.rs:216-244`). **V** | None at startup; row stays `Active`/`Idle` for ever, and Open assumes a crash (`entry_transitions`, `mod.rs:198-215`). **V**, and the assumption is wrong when the browser survived (D1). |
| **Generation protection** | `Surface.generation`, checked in the event closure (`app_window.rs:42-45, 323-337`). **V** | `Runtime.generation`, checked on launch results, launch failures and scan observations (`mod.rs:870-885, 919-931, 953-970`). **V** |
| **Main-thread/process constraints** | All GTK/WebKit objects created and dropped on the GLib main context; `WebRuntime` is `!Send` by construction (`src/webkit.rs:24-40`, `app_window.rs:1-20`). **V** | GTK stays on the main context; `/proc` scans, discovery and spawn run on one worker thread, results return through an `mpsc` channel drained by a 250 ms `glib` timeout (`mod.rs:60-70, 314-452, 497-530, 711-771`). **V** |
| **Known limitations** | No `Idle`, no unload action, downloads/popups/file choosers/permissions refused, transient page state lost on close (`docs/LIFECYCLE.md: "Not implemented"`). **V** | X11/XWayland only (`x11.rs:100-108`); needs `x11-utils`; no close/focus action; a windowless browser cannot be asked for a window; NEXUS never terminates it (`docs/STATUS.md`). **V** |

### 3.1 Behaviour that is *assumed* to be universal but is not

* **Close** — WebKit close destroys the page; Chromium close leaves the browser
  running. Any coordinator that maps "close" to one semantic is wrong (`D1` class).
* **`Idle`** — only Chromium produces it (no WebKit focus tracking). A coordinator
  cannot require both engines to reach every state.
* **Recovery** — WebKit recovery always builds a new process; Chromium recovery
  may adopt a live one without spawning anything (`mod.rs:367-407`).
* **Termination** — NEXUS terminates WebKit web processes (`webkit.rs:389-396`)
  and must never terminate a Chromium process (no kill path exists; verified by
  searching `Command::new("kill")` — it appears only in tests).
* **Observation source** — WebKit events are synchronous callbacks; Chromium
  observations are asynchronous, sampled and lossy (1 Hz). A coordinator must
  accept "no observation" as a valid state.

---

## 4. Lifecycle transition and persistence map

### 4.1 The state machine

`src/core/lifecycle.rs:92-107`:

```
Installed  → Launching
Launching  → Active, Error
Active     → Idle, Crashed, Unloading
Idle       → Active, Crashed, Unloading
Unloading  → Unloaded, Error
Unloaded   → Launching
Crashed    → Recovering
Recovering → Active, Error
Error      → Launching            (explicit retry only)
```

Self-transitions are rejected; a rejected transition writes no event
(`app_registry.rs:195-212`, `docs/LIFECYCLE.md: "Transitions"`). **V**

### 4.2 Where every state is written

| State | WebKit write site | Chromium write site |
|---|---|---|
| `Launching` | `app_window::launch`, `app_window.rs:266-280` (from `entry_state`) | `ChromiumHost::open`, `mod.rs:602-607`; retry path |
| `Active` | `handle_event(Loaded)`, `app_window.rs:387` | `apply_launch`, `mod.rs:914`; `apply_observation`, `mod.rs:1027` |
| `Idle` | **never** | `apply_observation`, `mod.rs:1033-1038` |
| `Unloading` | `shutdown`, `app_window.rs:477` | `apply_observation` end path, `mod.rs:1064-1070` |
| `Unloaded` | `shutdown`, `app_window.rs:478` | `apply_observation` end path, `mod.rs:1064-1070` (only via `End::Unloaded`) |
| `Crashed` | `handle_event(ProcessTerminated)`, `app_window.rs:405-410`; `entry_state`, `app_window.rs:230-235` | `fail(.., crashed=true)`, `mod.rs:1076-1095`; `entry_transitions(Active)` writes `Crashed` at `mod.rs:602-607` |
| `Recovering` | `app_window.rs:230-241` (entry), Retry button `app_window.rs:186-197` | `entry_transitions(Crashed)`, `mod.rs:202-204` |
| `Error` | `load` failure, `app_window.rs:413-420`; runtime build failure, `app_window.rs:352-358`; close while `Launching`, `app_window.rs:480-487` | `fail(.., crashed=false)`, `mod.rs:1076-1095`; `open` send failure, `mod.rs:637-641` |

**Observation:** the transition table is shared, but the *decision* — which state an
observation means and which state a request may assume — is implemented twice,
in two different styles (`app_window::entry_state`/`handle_event` versus
`entry_transitions`/`apply_observation`/`fail`).

### 4.3 Persistence ordering

`AppRegistry::transition` (`app_registry.rs:195-230`):

1. `require_app` (outside the transaction)
2. read `previous` via `state()` (**outside** the transaction, line 200)
3. `check_transition`
4. `BEGIN`; insert event; `touch applications.updated_at`; `COMMIT`

Consequences, verified from source:

* **A transition is never written for an operation that has not happened yet** …
  except where the backend deliberately writes intent first (`Launching`) or
  asserts an outcome it has not proved (D1).
* **A refused transition is silent at the data layer** — callers receive
  `InvalidTransition`, but both backends log and continue
  (`app_window.rs:246-259`, `mod.rs:1105-1130`). D2 relies on this.
* **`previous` is read outside the transaction.** With one connection and the
  single-threaded GLib loop this cannot interleave inside one NEXUS process.
  Two NEXUS processes on the same WAL database can: both read the same
  `previous`, both validate, both insert. `state()` then returns the higher id,
  so the log becomes self-contradictory. **INFERRED risk (R2)**.
* **Timestamp resolution is one second** (`models/app.rs:117-119`), so several
  transitions in one second share `event_time`; ordering is by `id`
  (`repositories.rs:216-230`). **V**, low impact, **R3**.

---

## 5. Sixteen failure-scenario traces

Format: **sequence → database → runtime → gaps**. "Correct" means the sequence
matches the documented semantics in `docs/LIFECYCLE.md` and the transition table.

### 5.1 User opens a WebKit application — correct

* Sequence: Dashboard Open → `ui::launch::open` (`src/ui/launch.rs:20-33`) →
  `WindowManager::present` (`window_manager.rs:30-54`) → `app_window::build`
  (`app_window.rs:48-207`) → `entry_state` (`216-244`) → `launch` (`262-360`) →
  `WebRuntime::open` (`webkit.rs:278-330`) → `load_uri` → `LoadEvent::Finished` →
  `handle_event(Loaded)` (`app_window.rs:368-393`).
* Database: `Installed|Unloaded|Error → Launching → Active`; from `Crashed →
  Recovering → Active`; from stale `Active|Idle → Crashed → Recovering → Active`.
* Runtime: a new persistent session, a new `WebView`, one new web process; the
  window is inserted in the `WindowManager` map before the first event.
* Gaps: if the profile row is missing or unreadable, `build` returns a window with
  a status page and **writes no lifecycle event** (`app_window.rs:95-160`) — the
  row stays whatever it was while the user sees a failure. **V**

### 5.2 User opens a Chromium application — correct

* Sequence: `ui::launch::open` → `ChromiumHost::open` (`mod.rs:555-648`) →
  `entry_transitions` (`198-220`) → worker `launch_externally` (`314-452`) →
  `apply_launch` (`870-917`).
* Database: `Installed|Unloaded|Error → Launching`; `Crashed → Recovering`; stale
  `Active → Crashed → Recovering`; `Idle`, `Launching`, `Recovering` write nothing.
* Runtime: either a new browser process (validated executable, dedicated
  `--user-data-dir`, app-mode window) or adoption of an existing managed window;
  `Active` only after a window is attributed.
* Gaps: the two transitions for a stale `Active` row are written **before** the
  worker discovers whether the browser is alive (D1). No UI feedback while a
  launch is in flight beyond the lifecycle label.

### 5.3 User rapidly clicks Open twice — correct within one process

* WebKit: the second click finds the window already in `WindowManager.windows`
  and only calls `present()` (`window_manager.rs:30-34`). The window is inserted
  immediately after `build` returns (`window_manager.rs:46`), and the
  single-threaded GLib loop cannot dispatch the second click in between, so no
  second view can be created.
* Chromium: `open` returns early when `runtimes` already contains the app
  (`mod.rs:562-567`); the entry is inserted before the worker request is sent
  (`mod.rs:633`), so the second click is a no-op. Recorded test:
  `a_second_launch_does_not_create_a_second_instance` (`tests/chromium_graphical.rs:709-746`).
* Gaps: (a) the no-op is silent — an `Idle` windowless runtime makes Open do
  nothing at all (`docs/STATUS.md`); (b) two **NEXUS processes** are not
  coordinated: each has its own map, and both can write lifecycle events (R2).

### 5.4 User closes a WebKit window — correct, with one unhandled state

* Sequence: `close_request` (`app_window.rs:200-204`) → `shutdown` (`472-505`) →
  runtime dropped → `terminate_web_process` (`webkit.rs:389-396`).
* Database: `Active|Idle → Unloading → Unloaded`; `Launching → Error`.
* Runtime: the page is destroyed and its web process ends; the native window is
  destroyed; the `WindowManager` entry is removed by the same signal.
* Gaps: (a) `Recovering` is not matched: closing during recovery writes **no**
  event and leaves the row `Recovering` with no runtime (**D3**); (b) the state is
  persisted *before* the runtime is dropped — synchronous in practice, but the
  database is briefly ahead of the process (`app_window.rs:477-478` then `500-505`).

### 5.5 User closes a Chromium window while the browser main process lives — correct

* Sequence: the window disappears; the 1 Hz scan finds `windows.is_empty()` twice
  (`EMPTY_POLL_LIMIT = 2`, `mod.rs:86`) with `main_alive == true` →
  `Phase::Idle` (`mod.rs:1016-1039`).
* Database: `Active → Idle` (`mod.rs:1033-1038`).
* Runtime: unchanged — same PID, profile and `SingletonLock`; the monitor keeps
  scanning; the runtime stays tracked.
* Gaps: the two-scan debounce means `Idle` is written ~2 s after the close; the
  row therefore reads `Active` for up to two seconds after the window is gone
  (recorded 2B.3.1 observation: 2.05 s). No close action exists in NEXUS, so this
  path is always user-initiated in the browser.

### 5.6 Chromium exits cleanly after entering `Idle` — correct

* Sequence: next scan `main_alive == false` → `classify_exit` (`mod.rs:1141-1160`)
  → child status success (Chrome `exec`s) or `SingletonLock` absent (Brave) →
  `End::Unloaded`.
* Database: `Idle → Unloading → Unloaded` (`mod.rs:1064-1070`).
* Runtime: the runtime is removed from the map; the browser is already gone.
* Gaps: if the browser exits during the debounce window, the runtime is still in
  `Phase::Running` and the end is written `Active → Unloading → Unloaded` — a
  correct single end, just without the `Idle` step (recorded behaviour, 2B.3.1).

### 5.7 Chromium crashes while `Active` — correct

* Sequence: scan sees `main_alive == false` → `classify_exit` → non-zero/signal
  child status or a `SingletonLock` still naming a PID → `End::Crashed` →
  `fail(.., crashed=true)` (`mod.rs:1076-1095`).
* Database: `Active → Crashed`.
* Runtime: the browser is untouched (it is already dead); tracking is dropped; a
  dialog is shown; the row stays `Crashed` until the user opens the app again.
* Gaps: none observed in the path; the lock heuristic is the only evidence when
  Brave's wrapper masks the exit status (documented, recorded 2B.3 evidence).

### 5.8 Chromium crashes while `Idle` — correct

* Sequence: `Phase::Idle` + `main_alive == false` → `classify_exit` → `Crashed`.
* Database: `Idle → Crashed` (allowed at `lifecycle.rs:97`).
* Runtime: tracking dropped; profile and lock left as found.
* Gaps: none in the transition. Note that a `Crashed` Chrome leaves the
  `SingletonLock` behind and NEXUS never removes it (by design; Chromium recovers
  it on the next launch) — so a later launch of the same profile must not read the
  stale lock as "the old runtime is alive" (it does not: liveness comes from
  `/proc`, `process.rs:232-240`).

### 5.9 WebKit web process terminates — correct

* Sequence: `connect_web_process_terminated` (`webkit.rs:470-480`) →
  `WebEvent::ProcessTerminated` → `handle_event` (`app_window.rs:400-445`).
* Database: `Active|Idle → Crashed`; `Launching|Recovering → Error`.
* Runtime: the view is taken out on the next idle iteration (`app_window.rs:437-443`);
  the window shows a status page with a Recover button; the profile is untouched.
* Gaps: a `TerminatedByApi` termination is ignored (`webkit.rs:96-112`), which is
  right for an explicit unload but means a page that a *future* close action
  terminates through the API would not produce an `Unloading` record by itself —
  no such action exists today.

### 5.10 User explicitly recovers a crashed WebKit application — correct

* Sequence: Retry button (`app_window.rs:186-197`) reads the row: `Crashed →
  Recovering`, anything else → `Launching`; then `launch` (`262-360`) builds a new
  runtime with a new generation.
* Database: `Crashed → Recovering → Active` (or `→ Error` on load failure).
* Runtime: new session and view; the old view was already taken; the page
  reloads; transient state is gone (documented).
* Gaps: the button's mapping duplicates `entry_state`; the URL is re-read from the
  database (`app_window.rs:283-303`), so a Retry after a URL fix works — recorded
  in `tests/webkit_graphical.rs:843`.

### 5.11 User explicitly recovers a crashed Chromium application — correct

* Sequence: Open on a `Crashed` row → `entry_transitions` `→ Recovering`
  (`mod.rs:202-204`) → worker: no live process → spawn; live process → adopt or
  refuse (`mod.rs:367-430`).
* Database: `Crashed → Recovering → Active`; a launch failure from `Recovering`
  yields `Error` (`lifecycle.rs:101`).
* Runtime: a new browser with the same profile, or adoption of a surviving one;
  no automatic retry.
* Gaps: there is no explicit "Recover" affordance in the UI — Open is the only
  action, which is correct but means "recover" and "open" cannot diverge later
  without a coordinator.

### 5.12 NEXUS restarts while a Chromium application remains alive — **DEFECT D1**

* Sequence: previous NEXUS exits (or is killed); the browser keeps running
  (`docs/LIFECYCLE.md: "External browser windows outlive NEXUS"`). New process:
  `AppContext::build` (`application.rs:53-70`) opens the DB and builds an empty
  `ChromiumHost`; **no reconciliation runs**. The dashboard reads the last event,
  which still says `Active`.
* Database: unchanged at startup. On Open: `entry_transitions(Active)` writes
  `Crashed` then `Recovering` (`mod.rs:198-210`, `602-607`), *before* the worker
  checks whether the browser exists.
* Runtime: the worker finds the existing main process and its window, adopts it
  without spawning (`mod.rs:367-407`), and the row returns to `Active`. The
  browser is never touched.
* Gaps: the history records a crash that did not happen — the one claim Phase
  2B.3.1 was created to prevent (`docs/LIFECYCLE.md`, Addendum A). If the adoption
  then fails (window not attributable, X11 error), the row ends `Error` from
  `Recovering`, so a **running** application is reported as failed. Also: until
  the user clicks Open, the row says `Active` while NEXUS observes nothing (R1).
  Recorded test `a_restarted_nexus_adopts_the_running_window`
  (`tests/chromium_graphical.rs:1171-1231`) asserts the final `Active` and the
  same PID, but never inspects the history, so the false crash is untested.

### 5.13 NEXUS restarts after a WebKit runtime disappears — correct in outcome

* Sequence: a clean quit closes every window (`application.rs:167-171` →
  `WindowManager::close_all`), each writing `Unloading → Unloaded`; a killed
  NEXUS leaves the last event as it was. On the next Open, `entry_state`
  (`app_window.rs:216-244`) maps `Active|Idle → Crashed → Recovering`.
* Database: after a clean quit, `Unloaded → Launching`; after a kill,
  `Active → Crashed → Recovering`.
* Runtime: a new embedded runtime is the only possibility — a WebKit runtime
  cannot outlive the process.
* Gaps: `Crashed` is written without evidence (the web process was killed with
  NEXUS, not crashed). The state machine has no "NEXUS died" edge, so this is the
  least-wrong available claim; the gap is semantic, not operational. **I**

### 5.14 A stale callback arrives after a runtime has been replaced — correct

* WebKit: every event closure captures the runtime `generation` and drops the
  event unless `surface.generation` still matches (`app_window.rs:323-337`). A
  view dropped by recovery cannot write into its successor.
* Chromium: launch results (`mod.rs:870-885`), launch failures (`919-931`) and
  scan observations (`953-970`) are compared against the tracked runtime's
  generation and dropped on mismatch; the host also increments a global counter
  per open (`mod.rs:610-612`).
* Database: nothing is written for a stale event.
* Gaps: generation alone does not reap resources — see R5 (a dropped
  `LaunchOutcome` owns a `Child` that is never waited for).

### 5.15 An application is deleted while a runtime is alive — **DEFECT D4 (WebKit)**

* WebKit, from its own window: `confirm_delete` → registry delete → `deleted=true`
  → `window.close()` (`app_window.rs:507-530`), and `shutdown` suppresses events
  (`app_window.rs:473-475`). Correct: window gone, runtime dropped, row gone.
* WebKit, from the **dashboard** while the window is open: `on_delete` calls
  `dialogs::confirm_delete(..., || {})` (`src/ui/dashboard.rs:63-77`) — nothing
  closes the window. The row and its history are deleted; the window and its
  runtime stay alive, in no map keyed by the row, and its later events can no
  longer be recorded (its row is gone).
* Chromium: the monitor's `prune_deleted` drops tracking within one tick and
  leaves the browser and profile untouched (`mod.rs:773-793`), as documented and
  recorded in `deleting_an_application_drops_tracking_and_keeps_the_profile`
  (`tests/chromium_graphical.rs:1235-1279`).
* Gaps: WebKit deletion from the dashboard leaks a live runtime and a window; the
  lifecycle history that described it is cascaded away while the runtime exists.

### 5.16 A runtime operation fails after a lifecycle transition has been requested

* Chromium, send failure: `Launching` is already written, the runtime is removed
  and `Error` is written (`mod.rs:637-641`). Correct.
* Chromium, worker failure: `apply_launch_failure` → `fail(.., crashed=false)` →
  `Recovering|Launching → Error` (`mod.rs:919-931, 1076-1095`). Correct.
* Chromium, 15 s without a window: `fail(.., crashed=true)` → asks for `Crashed`
  from `Launching`/`Recovering`, which the state machine **rejects**; the runtime
  is removed and the row is left `Launching`/`Recovering` for ever
  (`mod.rs:842-866`, `lifecycle.rs:95,101`). **DEFECT D2.**
* WebKit, runtime build failure: `Launching → Error` and a status page
  (`app_window.rs:352-358`). Correct.
* WebKit, missing profile: no event at all (§5.1). Gap shared with D4's class:
  the failure is shown but not recorded.

---

## 6. Confirmed defects and unresolved risks (audit objective C)

Only behaviour reproduced from the code (and, where available, from a recorded
test) is called a defect. Everything else is a risk.

### D1 — A restart adoption records a crash that did not happen  **[DEFECT]**

**Evidence:** `entry_transitions(Active) = Some([Crashed, Recovering])`
(`src/chromium/mod.rs:206-210`), written in `ChromiumHost::open` (`mod.rs:602-607`)
*before* `Request::Launch` is sent (`mod.rs:635-641`). The worker only then calls
`process::find_by_profile` and may adopt the live window (`mod.rs:367-407`).

**Why it is wrong:** Chromium runtimes outlive NEXUS by design (`mod.rs:1-60`,
`docs/LIFECYCLE.md`). An `Active` row after a restart therefore does **not** imply
the runtime is gone. Writing `Crashed` asserts a termination the code has not
observed, which is exactly the semantic Phase 2B.3.1 removed for window
 disappearance (`docs/STATUS.md`, 2B.3.1). If the adoption then fails, `Crashed →
Recovering → Error` is persisted for a browser that is still running.

**Impact:** corrupted audit trail; a live application can be shown as `Error`.
**Not caught by tests:** `a_restarted_nexus_adopts_the_running_window`
(`tests/chromium_graphical.rs:1171-1231`) checks only the final state and the PID.

### D2 — The 15 s startup timeout asks for an invalid transition  **[DEFECT]**

**Evidence:** `enforce_timeouts` pushes `(…, true)` for the startup timeout
(`src/chromium/mod.rs:842-856`) and passes that flag as `crashed` to `fail`
(`mod.rs:856-866`). `fail` selects `AppState::Crashed` for `crashed == true`
(`mod.rs:1076-1083`). `Launching.allowed_next() = [Active, Error]`
(`lifecycle.rs:95`) and `Recovering.allowed_next() = [Active, Error]`
(`lifecycle.rs:101`), so `check_transition` returns `InvalidTransition`
(`lifecycle.rs:114-126`). `ChromiumHost::transition` logs the refusal and moves on
(`mod.rs:1105-1130`); the runtime has already been removed (`mod.rs:864`).

**Result:** after 15 s without a window, the row is left `Launching` or
`Recovering` **for ever**, nothing observes the browser, and the user is told
"The application stopped" (`mod.rs:1096-1101`) although it may be running.

**Documentation contradiction:** the Chromium table in `docs/LIFECYCLE.md` says
"No attributable window within 15 s → `Launching/Recovering → Error` (process left
running)". The comment in `enforce_timeouts` says the same (`mod.rs:826-827`).
The code does neither. No test exercises this path (grep for `STARTUP_TIMEOUT`
and `15 seconds` in `tests/` finds nothing).

### D3 — Closing a WebKit window during `Recovering` writes nothing  **[DEFECT]**

**Evidence:** `shutdown` handles `Active|Idle` and `Launching`; `Recovering` falls
through `_ => {}` (`src/ui/app_window.rs:472-500`). The runtime is dropped
(`app_window.rs:500-505`) and the window is destroyed.

**Result:** the row stays `Recovering` with no runtime. The next Open treats
`Recovering` as resumable and rebuilds (`app_window.rs:216-244`), so it recovers —
but until then the dashboard and the history claim a recovery is in progress.

### D4 — Deleting a WebKit application from the dashboard leaves its runtime alive  **[DEFECT]**

**Evidence:** the dashboard passes an empty `on_deleted`
(`src/ui/dashboard.rs:63-77`); only the in-window delete closes the window
(`src/ui/app_window.rs:507-530`). `WindowManager` still holds the window
(`src/core/window_manager.rs:30-54`); `AppRegistry::delete_app` removes the row
and cascades the history (`core/app_registry.rs:179-186`, migration 001).

**Result:** a live embedded runtime with no row, no recorded state and no
lifecycle events possible (all later writes target a missing application). The
window is only closed when the user closes it; the profile data is retained, as
intended.

### D5 — (documentation-only) `docs/LIFECYCLE.md` overstated `Idle` tracking  **[DEFECT of documentation]**

`docs/LIFECYCLE.md` states that an `Idle` runtime "stays tracked". That is true
for a window that closes while a runtime is tracked, but **not** for an `Idle`
row with no tracked runtime in this process: Open on it inserts a runtime, the
worker refuses to duplicate the windowless browser, `apply_launch_failure`
removes that runtime and `fail` suppresses the state write
(`mod.rs:919-945, 1076-1095`). After that the browser is alive and untracked, so
its later exit can never be classified. This is consistent with "Open does
nothing" in `docs/STATUS.md` but not with the stronger `Idle` claim.

### Unresolved risks

| ID | Risk | Status |
|---|---|---|
| **R1** | No startup reconciliation for either engine. A Chromium runtime alive across a restart is unobserved until the user clicks Open; the row can say `Active` indefinitely (`application.rs:53-70`, `chromium/mod.rs:500-520, 711-733`). | **INFERRED**, operational |
| **R2** | Two NEXUS instances share the database, profiles and lifecycle log. Chromium's singleton prevents two browsers, but both processes can track and write. `AppRegistry::transition` reads `previous` outside the write transaction (`app_registry.rs:200`). WAL + 5 s busy timeout only serialise the write (`database/connection.rs:14-40`). | **INFERRED** |
| **R3** | One-second `event_time` resolution makes several transitions share a timestamp; ordering relies on `id` (`models/app.rs:117-119`, `repositories.rs:216-230`). Any future consumer ordering by time is ambiguous. | **VERIFIED**, low impact |
| **R4** | The Chromium monitor stops when `runtimes` becomes empty (`mod.rs:711-733`, `is_idle`). After a failed launch or a timeout removes the last runtime, a still-running browser is no longer observed. | **VERIFIED**, design |
| **R5** | A stale `LaunchOutcome` is dropped with its `Child` (`mod.rs:870-885`); `Child` is not waited for on drop, so a browser that did start leaves a zombie until NEXUS exits. Reachable when the 25 s request timeout removes a runtime while its launch is still in flight and the user opens again. | **INFERRED** |
| **R6** | Without a usable X11 display, `list_windows` returns an error and the scan continues with an empty window list (`mod.rs:454-495`, `apply_scan` `mod.rs:939-947`). A `Running` runtime then accumulates empty polls and is reclassified `Idle` after ~2 s, although its native Wayland window exists and is not attributable. Documented as "not supported on native Wayland" (`x11.rs:100-108`) but the **state** consequence is not. | **VERIFIED mechanism, INFERRED impact** |
| **R7** | An engine change preserves the application row and its lifecycle history but creates a new profile (`app_registry.rs:133-176`) and does not notify a running runtime. A tracked Chromium runtime would keep writing transitions for an application that is now WebKit. No UI exposes the change today (only tests call `update_app`), so this is latent API risk. | **VERIFIED latent** |

---

## 7. Coordinator design comparison (audit objective D)

### 7.1 Option 1 — no new coordinator; fix the inconsistencies in place

Keep `app_window.rs` and `chromium/mod.rs` as the two orchestrators and repair D1–D4
where they are.

* **Correctness:** adequate for the four findings. D1 is fixed by moving the
  `Active → Crashed` write after the worker's reconciliation; D2 by passing
  `false` for the startup timeout (or by adding the missing edge); D3 by handling
  `Recovering` in `shutdown`; D4 by closing the window on dashboard delete.
* **Complexity:** lowest — four local diffs, no new module, no new type.
* **Testability:** the fixes are testable in the existing graphical harness, but
  every decision stays inside a GTK window module or a 1 289-line file with a
  worker thread, so no headless test can cover entry semantics for Chromium
  (`entry_transitions` is unit-tested, but nothing tests the *order* between
  reconciliation and persistence).
* **Engine preservation:** perfect — nothing is shared.
* **Concurrency/GLib:** unchanged.
* **Failure isolation:** unchanged.
* **Migration cost:** near zero.
* **Maintenance:** the root cause remains: two decision maps that already diverge.
  D1 is exactly a disagreement about what an entry state means; D3/D4 are holes
  in one backend's handling that the other backend does not share. The next
  requirement (reopen an idle window, close/focus a Chromium window, startup
  reconciliation) widens both maps again.

**Verdict:** solves the instances, not the class. Acceptable only if this phase
were the last runtime work, which `docs/STATUS.md` says it is not.

### 7.2 Option 2 — thin lifecycle coordinator

A small, engine-neutral module that owns **request → validation → persistence**
and **observation → persisted decision**, while each backend keeps its mechanics
(launch, scan, signals, X11, GLib objects).

* **Correctness:** one place decides what an entry state means, one place decides
  what an observation means, and persistence cannot precede the evidence the
  coordinator requires. D1, D2, D3 and D5 become impossible by construction
  rather than by a fixed call order; D4 becomes an explicit "delete while running"
  policy instead of an omission.
* **Complexity:** medium. One new module (~250–400 lines), two adapter seams, no
  trait objects, no async runtime, no threads beyond the existing worker.
* **Testability:** the decision core is a pure function over
  (`current state`, `request/observation`, `engine`) → `Decision` (a list of
  transitions plus an action). It is exhaustively unit-testable headlessly,
  including every state × every engine × every request. The graphical suites
  then test only mechanical integration.
* **Engine preservation:** explicit. The contract has engine-specific
  reconciliation outcomes (`NoRuntime`, `Adopt(window)`, `WindowlessProcess`,
  `ProcessGone(evidence)`) instead of pretending the mechanics match.
* **Concurrency/GLib:** the coordinator lives on the GLib main context like
  `AppRegistry` and `AppContext` do (`application.rs:20-50`); WebKit callbacks
  stay synchronous; Chromium results still arrive through the channel drained by
  `tick`. No GTK object moves threads.
* **Process ownership/failure isolation:** unchanged — the coordinator asks the
  backend to spawn; it never signals a process and never owns a `Child` beyond
  handing it to the Chromium host.
* **Migration cost:** moderate but incremental; each backend can be routed through
  the coordinator in a separate commit (§10), with the old decision code deleted
  only after the graphical suites pass.
* **Maintenance:** the decision table is one file with one test; adding an engine
  means adding an adapter and a reconciliation probe, not a third copy of the map.

### 7.3 Option 3 — deep unified runtime abstraction

A common trait that owns open/close/recover/observe for both engines.

* **Correctness:** risks encoding the WebKit model as the default (`close`
  destroys, `recover` always respawns). The two engines genuinely differ in
  ownership, close evidence, recovery and observation; a trait forces either
  lowest-common-denominator semantics or escape hatches that reintroduce the
  duplication.
* **Complexity:** high — an object-safe trait with associated observation types,
  or an enum that owns two lifetimes; either way the GTK/WebKit half cannot be
  `Send`, while the Chromium half is worker-driven, so the trait boundary would
  need to split synchronous and asynchronous operations anyway.
* **Testability:** better than Option 1 for the shared part, but the shared part is
  small; most behaviour stays behind the trait.
* **Engine preservation:** the main casualty — see above.
* **Concurrency:** the trait would have to be usable from the main context and the
  worker, which is exactly where the current split (main-context host + worker +
  channel, `mod.rs:60-70`) is correct. A trait spanning both invites a GTK object
  off-context, which the codebase currently forbids.
* **Migration cost:** high; it rewrites both backends, touches the UI and the
  tests, and would need a new generation/token story.
* **Maintenance:** good *if* a third and fourth engine arrive with the same
  ownership model; none is planned, and the two present engines do not share one.

### 7.4 Comparison

| Criterion | Option 1 (none) | Option 2 (thin) | Option 3 (deep) |
|---|---|---|---|
| Fixes D1–D5 | Yes, individually | Yes, structurally | Yes, at the cost of semantics |
| Prevents the next divergence | No | Yes | Yes |
| New code | 0 | ~300 lines + tests | 600+ lines, both backends rewritten |
| Headless-testable decisions | Partly (`entry_transitions` only) | Yes, exhaustively | Partly |
| Engine semantics preserved | Yes | Yes, explicit in the contract | At risk |
| GLib/main-context safety | Unchanged | Unchanged | At risk |
| Process ownership isolation | Unchanged | Unchanged | At risk (trait owns runtime) |
| Migration cost | ~0 | Incremental, 5 commits | One large rewrite |
| Long-term maintenance | Two maps drifting | One map + two adapters | One abstraction, two awkward fits |

**Recommendation: Option 2.** It is the smallest design that fixes the *class* of
defect demonstrated here, and it does not require the engines to pretend they are
the same. Option 1 is only defensible if the four defects are all that will ever
be asked of the lifecycle layer; the backlog in `docs/STATUS.md` (reopen an idle
window, close/focus, startup reconciliation, unload policy) guarantees they are
not.

---

## 8. Recommended architecture and contract (audit objective E)

> **Correction notice (added by Phase M0-A, 2026-12-10).** Sections 8.1–8.12 are
> retained verbatim as originally written. Two passages were internally
> inconsistent: the operation-based write ownership in §8.3, which contradicted
> the states recorded by §8.4's request table, and the "`previous` is read inside
> the transaction" phrasing in §8.5, which is necessary but not sufficient for
> concurrent writers. Both are corrected in **§8.13**, which is the operative
> contract. §8.4's table is kept as decision *content* and re-read there as
> trigger-selected evidence. Nothing above is deleted, so the audit trail of the
> original claim survives. See `M0_A_CHECKPOINT_AUDIT.md` §9.
>
> **Second correction (added by Phase M0-A.1, 2026-12-10).** Two defects inside
> §8.13 are corrected in place, with the superseded text retained and marked:
> the concurrency regression test sketched in §8.13.6 was not a concurrency test
> (no lock was held across the competing attempt), and the contract minted a
> `RuntimeToken` inside the pure `decide` (§8.13.3) while §8.6 gave generation
> ownership to the coordinator. The operative text is now §8.13.6 (rewritten and
> extended) and §8.13.10 (token ownership, amends §8.6). Nothing else in §8
> changed. See `M0_A_1_CONTRACT_REVIEW.md`.

### 8.1 Shape

One new module, `src/core/coordinator.rs`, plus one new `AppRegistry` entry point.
No trait, no dynamic dispatch, no new thread.

```text
UI (dashboard / window)                    engine mechanics
        │                                         │
        ▼                                         │
 LifecycleCoordinator  ── decision table ──        │
        │  validate + persist (one transaction)   │
        ▼                                         │
    AppRegistry (unchanged storage)               │
        ▲                                         │
        │  Plan / Observation (main context)       │
        └────────────── adapters ─────────────────┘
             app_window.rs (WebKit)   chromium/mod.rs (Chromium)
```

The coordinator is **not** a runtime. It owns no `WebView`, no `Child`, no
window, no timer and no thread. Each adapter keeps exactly the state it has
today (`Surface`, `Runtime`, `ChromiumHost`) and calls the coordinator with facts.

### 8.2 Public types

```rust
// src/core/coordinator.rs  (proposed; not implemented by this phase)

/// Which mechanics an application runs on.  `Auto` is resolved *before* the
/// coordinator is asked (today: to WebKit at launch, `ui/launch.rs:20-33`).
pub enum Engine { WebKit, Chromium }

/// Proof the engine gathered for the reconciliation step.  The coordinator
/// never invents presence; it only interprets a probe result.
pub enum Presence {
    /// No process/embedded runtime exists.
    NoRuntime,
    /// A verified runtime exists and owns at least one attributed window.
    LiveWindow { windows: usize },
    /// A verified runtime exists but owns no attributable window.  Chromium only.
    LiveWindowless,
    /// The runtime ended; `clean` is `None` when the evidence is unavailable.
    Gone { clean: Option<bool> },
}

/// A runtime this coordinator instance has started or adopted.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct RuntimeToken { pub app_id: Uuid, pub generation: u64 }

/// What the UI asked for.
pub enum Request { Open, Recover }

/// What a backend observed.  Every variant carries the token it was produced
/// under, so a stale event is rejected before it can reach the table.
pub enum Observation {
    LaunchAccepted { windows: usize },          // Chromium launch outcome
    LaunchFailed { reason: String, alive: bool },
    WindowAttributed { windows: usize },
    WindowGone,
    RuntimeEnded { clean: Option<bool> },        // process exit / web process end
    LoadFinished { url_ok: bool },               // WebKit only
    LoadFailed { message: String },              // WebKit only
}

/// Result of a request.  The coordinator has already persisted any transitions
/// it returns; the adapter must not write lifecycle events itself.
pub enum Plan {
    /// Nothing to record; the adapter must do nothing (duplicate open, no-op).
    Nothing,
    /// Transitions recorded in order; the adapter must now perform `action`.
    Act { action: Action },
    /// Recorded (e.g. Error) and reported; the adapter must not retry.
    Refused { problem: Problem },
}

pub enum Action {
    /// Start a runtime and mint a token for it.
    Spawn { token: RuntimeToken },
    /// Take over an existing runtime/window (Chromium adoption, restart).
    Adopt { token: RuntimeToken },
    /// A live runtime is windowless; NEXUS must not duplicate or kill it.
    RefuseWindowless { pid: Option<u32> },
}

pub struct Problem { pub title: String, pub message: String }
```

### 8.3 Operations

```rust
impl LifecycleCoordinator {
    /// Called when the user asks to open/recover an application.
    /// Reads the current state, probes presence (engine adapter callback),
    /// validates every transition, persists them, and returns the plan.
    pub fn request(
        &mut self,
        app_id: Uuid,
        request: Request,
        probe: impl FnOnce() -> Presence,
    ) -> Result<Plan>;

    /// Called by an adapter for every runtime fact.  Stale tokens are dropped.
    pub fn observe(&mut self, token: RuntimeToken, event: Observation) -> Result<()>;

    /// Startup: one pass over every application whose row claims a runtime.
    /// Read-only probes first; decisions are fixed before anything is written.
    pub fn reconcile_all(&mut self, probe: impl FnMut(Uuid) -> Presence) -> Result<Vec<Problem>>;

    /// Explicit delete policy; see 8.8.
    pub fn delete(&mut self, app_id: Uuid) -> Result<DeletePlan>;
}
```

`request` is the only path that may write `Launching`/`Recovering`. `observe` is
the only path that may write `Active`/`Idle`/`Unloading`/`Unloaded`/`Crashed`/
`Error` from runtime evidence. Adapters never call `AppRegistry::transition`
themselves.

> **Superseded by §8.13.1–§8.13.2.** This operation-based ownership is wrong: it
> contradicts the states §8.4's own request table records (`Active`, `Idle`,
> `Unloading`, `Unloaded`, `Crashed`, `Error`), and startup reconciliation fits
> neither category. The ownership rule that replaces it is: **the coordinator
> owns all lifecycle persistence, and the trigger selects which evidence row is
> evaluated — it does not confer or withhold write rights.** The second sentence
> (adapters never write) stands.

### 8.4 The decision table (contract, not code)

**On `request`** — `P` is the probe result, `S` the current state:

| Current `S` | Probe `P` | Recorded states | Action |
|---|---|---|---|
| `Installed`, `Unloaded`, `Error` | `NoRuntime`, `Gone { .. }` | `Launching` | `Spawn` |
| `Installed`, `Unloaded`, `Error` | `LiveWindowless` | none | `RefuseWindowless`: `Intent::Track`, token allocated on acceptance; never duplicate or terminate |
| `Crashed` | any | `Recovering` | `Spawn` or `Adopt` |
| `Launching`, `Recovering` (stale) | `NoRuntime` | `Error` ("launch never completed") | `Refused` |
| `Launching`, `Recovering` (stale) | `LiveWindow` | `Active` | `Adopt` |
| `Launching`, `Recovering` (stale) | `LiveWindowless` | none — `Idle` is not an edge from either state (§4.1) | `RefuseWindowless`: `Intent::Track`, token allocated on acceptance |
| `Active` | `LiveWindow` | none | `Adopt` (token minted) |
| `Active` | `LiveWindowless` | `Idle` | `RefuseWindowless` |
| `Active` | `NoRuntime`, `Gone{clean: Some(true)}` | `Unloading`, `Unloaded` | `Spawn` |
| `Active` | `NoRuntime`, `Gone{clean: Some(false)}` | `Crashed` | `Refused` ("it stopped unexpectedly; recover") |
| `Active` | `NoRuntime`, `Gone{clean: None}` | none | `Refused` (evidence unavailable; never guess) |
| `Idle` | `LiveWindow` | `Active` | `Adopt` |
| `Idle` | `LiveWindowless` | none | `RefuseWindowless` |
| `Idle` | `NoRuntime`, `Gone{clean: Some(true)}` | `Unloading`, `Unloaded`, `Launching` | `Spawn` |
| `Idle` | `NoRuntime`, `Gone{clean: Some(false)}` | `Crashed`, `Recovering` | `Spawn` |
| `Unloading` | `LiveWindow` / `LiveWindowless` | none | `Refused` ("still unloading") |
| `Unloading` | `NoRuntime`, `Gone{clean: Some(_)}` | `Unloaded` | `Spawn` |
| `Unloaded`, `Installed`, `Error` | `LiveWindow` | `Active`? **No** | `Refused` with a distinct "foreign runtime" problem; see 8.9 |

> **Amended by §8.13.3 and §8.13.10.** This table supplies decision *content*,
> not persistence rights (§8.13.5), and the `Adopt` action it names is
> `Action::Track` in the revised types. The parenthetical "(token minted)" in the
> `Active + LiveWindow` row is superseded: the pure decision returns
> `Intent::Track`, and the coordinator allocates the token only after accepting
> it. The row still adopts and still records nothing.
>
> **Amended by M1.2 (§8.13.11, §M1.2-A).** Three changes reconcile this table
> with the frozen machine in §4.1 and with the M1 coordinator:
>
> 1. The `Installed`/`Unloaded`/`Error` spawn row was `any` probe. It is split:
>    `NoRuntime`/`Gone { .. }` still spawn, and `LiveWindowless` now records
>    nothing and tracks the verified running runtime instead of recording a
>    second `Launching` for a launch that will not happen.
> 2. The stale `Launching`/`Recovering` + `LiveWindowless` row is corrected from
>    `Idle` to `none`. `Launching → Idle` and `Recovering → Idle` are not legal
>    edges (`lifecycle.rs:92-107`); recording `Idle` would require a lifecycle
>    change that this amendment does not authorize. The row stays
>    `Launching`/`Recovering` until a window is attributed (`→ Active`) or the
>    runtime ends (`→ Error`), and startup reconciliation re-evaluates it.
> 3. Both rows are Chromium-only in practice. A conforming WebKit adapter never
>    produces `LiveWindowless`; if one does, the decision is the
>    `UNSUPPORTED_EVIDENCE` refusal with no transition, no token and no action
>    (§8.13.11.6).

**On `observe`** — only the evidence the engine can supply:

| Current `S` | Observation | Recorded states |
|---|---|---|
| `Launching`, `Recovering` | `LaunchAccepted{windows > 0}` / `WindowAttributed` | `Active` |
| `Launching`, `Recovering` | `LaunchFailed{alive: false}` / `RuntimeEnded` | `Error` |
| `Launching`, `Recovering` | `LaunchFailed{alive: true}` | `Error`, process left running |
| `Launching`, `Recovering` | `LoadFinished{url_ok:true}` (WebKit) | `Active` |
| `Launching`, `Recovering` | `LoadFailed` (WebKit) | `Error` |
| `Active`, `Idle` | `WindowGone` (Chromium, after debounce) | `Idle` |
| `Active`, `Idle` | `WindowAttributed` | `Active` |
| `Active`, `Idle` | `RuntimeEnded{clean: Some(true)}` | `Unloading`, `Unloaded` |
| `Active`, `Idle` | `RuntimeEnded{clean: Some(false)}` | `Crashed` |
| `Active`, `Idle` | `RuntimeEnded{clean: None}` (Chromium only) | none + problem (never guess) |
| `Active`, `Idle` | `RuntimeEnded` (WebKit web process) | `Crashed` |
| any | `LoadFinished` for a non-`http(s)` URI | none |
| any | stale token | none (dropped before the table) |

Every cell above is a compile-time-checked `match` on
`(state, engine, observation)` in the pure decision function, with one test per
cell. Cells that the table leaves at `none` are legitimate: **absence of
observation is not evidence**.

### 8.5 Persistence boundary

Add one method and use it everywhere:

```rust
impl AppRegistry {
    /// Validates a whole plan against the *simulated* previous state, then writes
    /// every event and the `updated_at` touch in one transaction.  `previous` is
    /// read inside the transaction.  An invalid step writes nothing at all.
    pub fn transition_plan(&mut self, app_id: Uuid, steps: &[(AppState, Option<&str>)])
        -> Result<AppState>;
}
```

> **Strengthened by §8.13.6.** Reading `previous` inside a *deferred* transaction
> is not enough: in WAL the upgrade path fails with `SQLITE_BUSY_SNAPSHOT`, which
> the 5 s busy timeout does not cover, and two writers can still read the same
> state before either takes the write lock. The operative requirement is
> `BEGIN IMMEDIATE` **before** the read — the lock is taken first, so validation
> happens against the serialized, latest committed state. The method name and
> signature above are unchanged; see §8.13.6 for the exact strategy and the
> two-connection test that proves it. The method is named `commit_plan` in the
> operative contract (§8.13.2); the `transition_plan` name above is retained as
> written.
>
> **Amended by M1.2 (§8.13.11).** The `-> Result<AppState>` above describes the
> legacy one-step wrapper (`AppRegistry::transition`, which returns the new
> state). The operative writer returns a receipt:
> `commit_plan(&mut self, app_id: Uuid, steps: &[(AppState, Option<&str>)]) -> Result<Committed>`.
> `Persisted` in the §8.13.2 diagram is that `Committed`. The unit is the plan,
> not the last state, because a plan with zero steps has no last state yet still
> has to be proved committed before a token exists (§8.13.11).

Rules the coordinator enforces:

* at most one `Active` per observation;
* `Unloading` and `Unloaded` always travel together when the runtime is provably gone;
* nothing is written after a reconcile that produced `Gone{clean: None}`;
* a problem that has no valid state edge is reported, never persisted (§8.7).

This also fixes R2's read-outside-transaction window inside the coordinator path;
the legacy `transition` stays for `create/update` flows and is removed once all
runtime writes go through `transition_plan`.

### 8.6 Tokens and generations

* The coordinator mints `RuntimeToken { app_id, generation }` when it returns
  `Spawn` or `Adopt`; generation is the host's monotonic counter, not a timestamp.
* The adapter stores the token next to its runtime (`Surface.generation`,
  `Runtime.generation` already do this) and attaches it to every observation.
* `observe` drops a token that is not the coordinator's current token for that
  app, **before** any state read or write. This preserves the existing guarantee
  (Phase 2B.2/2B.3) and moves it to one place.
* Replacing a runtime mints a new token; the old one can never write again.

> **Amended by §8.13.10.** "The coordinator mints" is right; "the host's
> monotonic counter" is not, and neither is minting inside the pure decision.
> The `LifecycleCoordinator` owns one strictly increasing counter, allocates a
> generation only after `commit_plan` has accepted the decision, and hands the
> resulting token to the executable `Action`. Each adapter labels its runtime
> with `token.generation` instead of incrementing a local counter; the drop
> comparison it already performs is unchanged. See §8.13.10.

### 8.7 Error handling

* Backend failures are `Problem { title, message }` values, mapped to a state
  only when the table has an edge from the current state. If it does not, the
  problem is reported to the UI and **nothing is written** — D2 cannot recur.
* A refused transition inside the coordinator is a programming error: it is
  `debug_assert!`ed in debug builds and reported as a `Problem` in release, never
  silently logged (as both backends do today: `app_window.rs:246-259`,
  `mod.rs:1105-1130`).
* No retries, no backoff, no automatic recovery. The user is the only retry path.

### 8.8 Startup reconciliation

`AppContext::build` (`application.rs:53-70`) calls `reconcile_all` **after**
migrations and **before** the dashboard is built, so the first painted row is
true.

* Probes are read-only: Chromium = `process::find_by_profile` + `x11::app_windows_of`
  with the same identity rules as `scan` (`mod.rs:454-495`); WebKit = `NoRuntime`,
  because an embedded runtime cannot outlive the process.
* Only rows in `Launching`, `Active`, `Idle`, `Recovering`, `Unloading` are probed.
* A live Chromium runtime is **adopted at startup**, not on first Open: the host
  inserts a `Runtime` with the probed identity and a fresh token, and the monitor
  resumes. This fixes R1 and makes D1 unreachable.
* A live windowless Chromium runtime becomes `Idle` at startup (same rule as 2B.3.1).
* A dead runtime with clean evidence becomes `Unloaded`; with abrupt evidence,
  `Crashed`; with no evidence, nothing is written and the row is reported in the
  log as unclassified (it stays as it was, and Open will reconcile).
* WebKit rows are left untouched: the runtime is provably gone, but NEXUS cannot
  distinguish a crash from its own exit, so it records nothing at startup and
  lets `entry_state`'s existing `Crashed → Recovering` claim happen on Open
  (§5.13).

### 8.9 The `Idle` windowless Chromium runtime

* Open on `Idle` probes first. `LiveWindowless` → `RefuseWindowless` with the
  existing message (`mod.rs:382-397`) and **no state write**; the runtime is
  adopted into the host so the monitor keeps classifying it (this also fixes the
  D5 divergence).
* `NoRuntime` → `Idle → Unloading → Unloaded → Launching` when the exit was clean,
  or `Idle → Crashed → Recovering` when abrupt, then spawn.
* Asking the running browser for a new window (`Action::AskForWindow`) is a future
  action; the contract reserves the variant and does nothing today. No duplication,
  no termination, no profile reset.

### 8.10 WebKit recovery vs Chromium recovery

Both arrive as `Request::Recover`, but the probe answers differently:

* **WebKit**: `NoRuntime` always (the old runtime was destroyed with its window or
  web process). The coordinator records `Crashed → Recovering` (or `Recovering`
  when the row already says so) and asks for `Spawn`.
* **Chromium**: `LiveWindow` → `Recovering → Active` by adoption, no spawn;
  `LiveWindowless` → refuse, stay `Idle`; `NoRuntime` → `Recovering` then spawn,
  reusing the same profile and the recorded browser.

The coordinator must never treat "recover" as "restart the process".

### 8.11 UI notification

* The coordinator returns `Problem` values and a `changed: bool` per call; the
  `AppContext` performs one `refresh_dashboard()` per batch and one
  `report_problem()` per `Problem` (`application.rs:72-121`). No backend calls the
  UI directly.
* The dashboard stays a read-only view of persisted state; no optimistic label is
  painted before the event is committed.

### 8.12 What the coordinator must never do

* Kill or force-terminate a Chromium process (no `Command::new("kill")`, no signal).
* Pretend WebKit and Chromium share close/recovery mechanics.
* Recover automatically, indefinitely, or without a user request.
* Automatically unload `Active` or unknown runtimes.
* Infer runtime destruction from window disappearance alone.
* Delete, reset or "repair" a profile.
* Move a GTK/WebKit object off the GLib main context.
* Add Tokio or any background infrastructure beyond the existing Chromium worker.
* Change lifecycle semantics to simplify the interface (no new states, no removed edges).
* Write a lifecycle event for a request that has not been validated, or for an
  observation whose evidence is `None`.
* Mint a token for a decision whose plan was not durably committed, or accept a
  receipt that does not describe exactly that plan (§8.13.11).

### 8.13 Contract clarification — one planner, one writer

> **M1.2 notice.** §8.4's two `LiveWindowless` rows, §8.13.3's `accept`
> signature and §8.13.6's empty-plan pseudocode were corrected on 2026-12-11,
> and §8.13.11 was added. The corrections remove the last places where the
> contract disagreed with the frozen state machine, with the M1 coordinator, or
> with the APIs that actually exist. Superseded wording is retained in the
> marked blocks, never deleted. §8.13.1–§8.13.10 otherwise stand as written.
>
> **M0-A.1 notice.** On 2026-12-10 (M0-A.1) §8.13.2, §8.13.3, §8.13.4,
> §8.13.5, §8.13.6, §8.13.7, §8.13.8 and §8.13.9 were revised in place for two
> defects found in the first clarification, and §8.13.10 was added. Superseded
> text is retained and marked, never deleted. The operative rules are the ones
> outside the marked blocks. §8.13.1 is unchanged.

#### 8.13.1 The inconsistency, stated exactly

§8.3 reserves six states to `observe` and two to `request`. §8.4's request table
then records, on a request:

| §8.4 row | State recorded | Why a request must record it |
|---|---|---|
| `Active` + `LiveWindow` | `Active` (adopt) | a restart finds a live browser; no process is started |
| `Active` + `LiveWindowless` | `Idle` | the window is gone but the process is alive (2B.3.1) |
| `Active` + clean `Gone` | `Unloading`, `Unloaded` | the runtime ended; the row still says `Active` |
| `Active` + abrupt `Gone` | `Crashed` | the runtime crashed; the row still says `Active` |
| stale `Launching`/`Recovering` + `NoRuntime` | `Error` | the recorded launch never completed |

Both statements cannot hold. The §8.3 rule is also wrong in principle:

1. **A trigger is not an authority.** A transition is legitimate when the
   current state and the evidence allow it, not when a function with a
   particular name asks for it. A user request that probes a dead Chromium
   runtime has *real* evidence; refusing to record the crash because "request
   may only write `Launching`" would leave the row asserting a runtime that no
   longer exists — the defect class this audit is about.
2. **Startup reconciliation belongs to neither category.** It probes like an
   observation but is not backend-triggered, and it must record the full
   evidence-derived range.
3. **Per-operation ownership breeds duplicate implementations.** Every state
   would need a write path in each trigger; D1 and D2 are what that produces.

#### 8.13.2 Four separated layers, one writer

```text
 1. DECIDE      decide(state, engine, trigger) -> Decision                  pure, total
                     |
 2. PERSIST     AppRegistry::commit_plan(app_id, steps) -> Persisted        BEGIN IMMEDIATE,
                     |                                                      one transaction,
                     |                                                      all-or-nothing
 3. EXECUTE     adapter performs the accepted `Action`                      spawn / track / none
                     |
 4. OBSERVE     adapter event -> token check -> decide -> commit -> execute
```

Rules that make this a contract rather than a sketch:

* **`decide` is pure and total.** No I/O, no clock, no UI, no registry, no
  token. For every `(state, engine, trigger)` it returns a `Decision` or a typed
  planning error; it never returns "maybe". The evidence is carried *inside* the
  trigger (`Trigger::Observed(Observation)`, `Request`), so it is not a fourth
  parameter; §8.13.3 and §8.13.10 use the same three-argument form. It is a
  **free function**, not a coordinator method, so it cannot reach the generation
  counter even by accident (§8.13.10).
* **`commit_plan` is the only code in the crate that inserts `lifecycle_events`.**
  `AppRegistry::transition` is reimplemented as a one-step plan over it
  (`AppRegistry::transition:195-230` becomes a wrapper), so there is exactly one
  writer implementation and the R2 fix applies everywhere at once.
* **Adapters never call `AppRegistry::transition`** and never write lifecycle
  rows. This half of the original §8.3 rule is kept.
* **Observation is not a second write path.** It is the same `decide` +
  `commit_plan`, preceded by a token check. `observe` returns a `Plan`, exactly
  like `request`, because an observation can itself require recorded
  transitions (a failed launch, a load failure, a runtime end).
* **Startup reconciliation is not privileged.** It is `decide` with
  `Trigger::Reconcile` + `commit_plan`; §8.13.7.

#### 8.13.3 Types (revised §8.2)

The types in this subsection replace the `Plan`/`Action` definitions in §8.2.
`Engine`, `Presence`, `RuntimeToken`, `Request` and `Observation` are unchanged.
The first block below is the M0-A version and is kept as written; the operative
M0-A.1 definitions follow it.

```rust
// src/core/coordinator.rs  (proposed; not implemented by this phase)

/// Why `decide` was called.  Selects an evidence row; confers no write rights.
pub enum Trigger {
    Request(Request),        // user asked to Open or Recover
    Observed(Observation),   // adapter reported a runtime fact
    Reconcile,               // startup pass over rows that claim a runtime
}

/// One validated step.  `details` is the human-readable reason stored with it.
pub struct Transition {
    pub to: AppState,
    pub details: Option<String>,
}

/// The pure result.  Never persisted by `decide`.
pub struct Decision {
    /// Ordered; each step is valid from the state the previous step produced.
    pub transitions: Vec<Transition>,
    pub action: Action,
    pub problem: Option<Problem>,
}

pub enum Action {
    /// Recorded (possibly nothing); nothing may be started.
    None,
    /// Start a new runtime; the adapter must mint/keep `token`.
    Spawn { token: RuntimeToken },
    /// An existing verified runtime is taken over for monitoring.  Starts
    /// nothing: no process is spawned, signalled or focused.
    Track { token: RuntimeToken },
}

/// What the caller receives.  Every `transitions` entry has been committed
/// before this value exists.
pub enum Plan {
    /// No transition, no token, no action, no problem.  (Duplicate open; a
    /// non-`http(s)` load; an observation that is not evidence.)
    Nothing,
    /// `transitions` were committed (may be empty) and the adapter may perform
    /// `action` (`None` = recorded, nothing to start).  No problem to show.
    Act {
        transitions: Vec<AppState>,
        action: Action,
    },
    /// `transitions` were committed (may be empty) and `problem` must be shown
    /// or logged.  The adapter **must not start a runtime**.  A token is present
    /// only when a live runtime was found and must keep being observed rather
    /// than duplicated (`Idle` + `LiveWindowless`).
    Refused {
        transitions: Vec<AppState>,
        track: Option<RuntimeToken>,
        problem: Problem,
    },
}

pub struct Problem {
    pub title: String,
    pub message: String,
}
```

> **Superseded by M0-A.1.** The block above cannot be operative: `Decision.action`
> carries a `RuntimeToken`, so `decide` would have to mint one — impossible for a
> pure function (§8.13.2) and in conflict with §8.6, which gives generation
> ownership to the coordinator. `Action` also mixes the pure obligation ("start
> something" / "bind something") with the identity of one runtime instance. The
> operative definitions and the allocation rules follow; §8.13.10 gives the
> reasoning and the rejected alternatives.

```rust
// src/core/coordinator.rs  (proposed; not implemented by this phase)

/// What must be done about the runtime, if anything.  Pure data: it names an
/// obligation and never identifies a runtime instance, so `decide` can return
/// it without a counter, a clock or a registry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Intent {
    /// Nothing may be started and no runtime is bound.
    None,
    /// A new runtime must be started.
    Spawn,
    /// A verified live runtime must be bound for monitoring; start nothing.
    Track,
}

/// The pure result.  `decide` returns this and nothing else; it is never
/// persisted and it contains no token.
pub struct Decision {
    /// Ordered; each step is valid from the state the previous step produced.
    pub transitions: Vec<Transition>,
    pub intent: Intent,
    pub problem: Option<Problem>,
}

/// The executable action, produced by the coordinator on acceptance.  This is
/// the only type that names a runtime instance.
pub enum Action {
    /// Recorded (possibly nothing); nothing may be started.
    None,
    /// Start a new runtime; `token` was allocated by the coordinator.
    Spawn { token: RuntimeToken },
    /// Bind an existing verified runtime for monitoring.  Starts nothing: no
    /// process is spawned, signalled or focused.
    Track { token: RuntimeToken },
}
```

`Trigger`, `Transition`, `Plan` and `Problem` are unchanged from the block
above; `Action::Adopt` in §8.2 is `Action::Track` here.

**Token allocation is not part of planning.** The coordinator allocates a token
only after `commit_plan` has accepted the decision, and only for an intent that
needs a runtime instance:

```rust
impl LifecycleCoordinator {
    /// One generation per token, strictly increasing, never from a clock.
    fn allocate(&mut self, app_id: Uuid) -> RuntimeToken {
        self.generations += 1;
        RuntimeToken { app_id, generation: self.generations }
    }

    /// The only path in the crate that can mint a token.  It consumes a receipt
    /// produced by the writer (`AppRegistry::commit_plan`) and verifies that the
    /// receipt describes exactly this plan (§8.13.11).  A commit that failed
    /// returns `Err` and never reaches this function.
    fn accept(&mut self, committed: Committed, decision: Decision) -> Result<Plan> {
        // Checked in every build.  A `debug_assert!` disappears in release and
        // would accept a receipt for a plan that was never committed.
        let planned: Vec<(AppState, Option<String>)> = decision
            .transitions
            .iter()
            .map(|step| (step.to, step.details.clone()))
            .collect();
        if committed.steps() != planned.as_slice() {
            return Err(NexusError::CommittedDecisionMismatch {
                app_id: committed.app_id(),
                reason: "the receipt does not describe the planned transitions",
            });
        }
        // `Spawn` without a recorded `Launching`/`Recovering` row would start a
        // runtime that no row claims; the table never produces it.
        if decision.intent == Intent::Spawn && committed.steps().is_empty() {
            return Err(NexusError::CommittedDecisionMismatch {
                app_id: committed.app_id(),
                reason: "a spawn plan must record at least one transition",
            });
        }

        let app_id = committed.app_id();
        let committed = committed.into_states(); // the durable states, in order

        // A `Spawn` that also carries a problem would start nothing, so it is a
        // non-tracking refusal and must not mint (§8.13.4).
        let intent = match (decision.intent, &decision.problem) {
            (Intent::Spawn, Some(_)) => {
                debug_assert!(false, "decide returned Spawn with a problem");
                Intent::None
            }
            (intent, _) => intent,
        };
        let token = match intent {
            Intent::None => None,
            Intent::Spawn | Intent::Track => Some(self.allocate(app_id)),
        };
        if let Some(token) = token {
            self.current.insert(app_id, token); // the previous token is stale now
        }

        Ok(match (intent, decision.problem, token) {
            (Intent::None, None, _) if committed.is_empty() => Plan::Nothing,
            (Intent::None, None, _) => Plan::Act {
                transitions: committed,
                action: Action::None,
            },
            (Intent::Spawn, None, Some(token)) => Plan::Act {
                transitions: committed,
                action: Action::Spawn { token },
            },
            (Intent::Track, None, Some(token)) => Plan::Act {
                transitions: committed,
                action: Action::Track { token },
            },
            (Intent::Track, Some(problem), token) => Plan::Refused {
                transitions: committed,
                track: token,
                problem,
            },
            (Intent::None, Some(problem), _) => Plan::Refused {
                transitions: committed,
                track: None,
                problem,
            },
            (_, _, None) => unreachable!("a token-bearing intent allocates above"),
        })
    }
}
```

| `Decision` | Rows | `Plan` | Token |
|---|---|---|---|
| any, `commit_plan` fails | none | `Err(..)` (no rows, no allocation) | none |
| `None`, no problem, no steps | none | `Nothing` | none |
| `None`, no problem, steps | committed | `Act { action: None }` | none |
| `None`, problem | committed (0..n) | `Refused { track: None }` | none |
| `Spawn`, no problem | committed | `Act { action: Spawn }` | one |
| `Track`, no problem | committed | `Act { action: Track }` | one |
| `Track`, problem | committed | `Refused { track: Some }` | one |
| `Spawn`, problem | committed | `Refused { track: None }` | none (invariant violation, `debug_assert`) |

> **Amended by M1.2 (§8.13.11).** The M0-A.1 form of `accept` above took
> `(app_id, decision)` and called `commit_plan` itself. That *split* signature is
> superseded: `accept(committed: Committed, decision: Decision) -> Result<Plan>`
> is the operative one, because only the writer may produce the receipt. The
> old signature was retained after the M1 implementation was written, which is
> why `coordinator.rs` and this block disagreed. Consequences now normative:
>
> * a failed commit returns `Err` from `commit_plan`; `accept` is not called and
>   no generation is consumed;
> * receipt/decision mismatch returns `Err(CommittedDecisionMismatch { .. })` in
>   debug and release, **before** any allocation or `current` update;
> * `Intent::Spawn` with an empty plan is rejected the same way, which closes the
>   release-mode hole where a `Spawn` could start a runtime with no `Launching`
>   row written;
> * the `Spawn, problem → Intent::None` downgrade is unchanged: in release it
>   fails safe (no spawn, no token).

Consumption side: `observe(token, event)` compares `token` with
`current[token.app_id]` and drops a mismatch **before** any state read or write
(§8.13.10, rule 5), returning no plan, no write and no problem.

#### 8.13.4 `Nothing`, `Act` and `Refused`, precisely

| Variant | Rows written | Runtime may start | Token | Problem |
|---|---|---|---|---|
| `Nothing` | none | no | none | none |
| `Act` | 0..n, all committed | yes, if `action` is `Spawn` or `Track` | in `action` | none |
| `Refused` | 0..n, all committed | **never** | only when `track` is `Some` | exactly one |

Invariants, each covered by a headless test (§8.13.9):

* `Nothing` means *nothing happened*: no read-modify-write, no token, no dialog.
* `Act` with an empty `transitions` is legal and means "adopt/track only" — the
  evidence was already consistent with the row.
* `Act` with `Action::None` and a non-empty `transitions` is legal: the state was
  corrected (or recorded) and nothing may be started (startup reconciliation,
  and every observation that only records an end).
* `Refused` is **not** an error and **not** necessarily non-mutating. It always
  means "no runtime may be started now", and it may carry transitions that were
  already committed (a crash discovered by a probe is recorded *and* the retry is
  refused, so the user is told to recover explicitly). The pure non-mutating
  refusal is the special case `transitions.is_empty() && track.is_none()`.
  This separation is deliberate: it makes "what was recorded" and "what may
  run" independent, which is exactly the distinction §8.4's rows blur.
* **An invalid step is never a `Refused`.** `commit_plan` returns
  `Err(InvalidTransition)` and writes nothing — no partial event, no `updated_at`
  touch, no state change. A stale/duplicate request therefore cannot leave a
  half-plan behind.
* **A generation is consumed only when a token is returned.** `Nothing`, a
  non-tracking `Refused` and an `Err` allocate nothing, so a rejected plan never
  advances the counter (§8.13.10, rule 6).
* **A token in `Refused.track` is not an action.** It only says which verified
  runtime must keep being observed; the adapter starts nothing from a `Refused`.

`Problem` is an operational failure surfaced to the user and the log. It is not a
lifecycle state, is never stored in `lifecycle_events`, and never replaces a
state that the evidence did not produce. A problem with no valid edge from the
current state is reported and writes nothing (D2).

#### 8.13.5 The decision table, re-read

§8.4's rows remain the decision content. The heading "**On `request`**" means
"these rows are evaluated when the trigger is a request", **not** "these writes
belong to `request`". The trigger selects the row set; the current state and the
probe decide the transitions; `commit_plan` writes them.

Three additions the clarified contract makes explicit:

1. `Trigger::Reconcile` evaluates the same rows as a request, with one
   restriction: **it may never return `Intent::Spawn`.** A reconcile that would
   otherwise spawn resolves to `Intent::None`, so it returns
   `Act { action: Action::None }` with the transitions it legitimately recorded
   and allocates no token (§8.13.10). NEXUS never starts a runtime because the
   application started.
2. `Trigger::Observed` evaluates §8.4's second table. It may not return
   `Intent::Spawn` either: spawning is a decision of a request or of a
   reconcile-that-adopts, never of a late event.
3. Rows whose recorded state is `none` stay `none` under every trigger. Absence of
   evidence is not evidence, and no variant of `Plan` is constructed from it.

#### 8.13.6 Persistence boundary and competing writers (R2)

**Verified facts.**

* `connection.rs::configure:31-44` enables `foreign_keys`, sets a 5 s
  `busy_timeout`, and puts the on-disk database in WAL.
* `app_registry.rs::transition:195-230` reads the previous state at
  `app_registry.rs:202`, validates it at `:203`, and only then opens the
  transaction at `:214` with `Connection::transaction()`, which is **DEFERRED**.
* `AppRegistry` holds one `Connection` (`app_registry.rs:29-31`), and the UI
  serializes access through `RefCell<AppRegistry>`; the exposure is a **second
  connection**, in this process (the graphical suites already build a second
  `AppContext`) or in a second NEXUS process.
* `rusqlite` is 0.43.0 (`Cargo.lock`), which provides
  `Connection::transaction_with_behavior` and `TransactionBehavior::Immediate`.

**Strategy.** `commit_plan` takes the write lock *before* it reads:

```rust
pub fn commit_plan(&mut self, app_id: Uuid, steps: &[(AppState, Option<&str>)])
    -> Result<Committed>
{
    // An empty plan is an adoption/track-only decision.  It must perform no
    // write at all: no event, no `updated_at` touch (§8.13.9.1, §8.13.11.5).
    if steps.is_empty() {
        self.require_app(app_id)?;                    // missing → NotFound, no receipt
        return Ok(Committed::new(app_id, Vec::new())); // writer-minted, allocates nothing
    }

    let tx = self.connection
        .transaction_with_behavior(TransactionBehavior::Immediate)?;   // lock first
    self.require_app_in(&tx, app_id)?;                                 // NotFound → rollback
    let mut previous = LifecycleRepository::new(&tx).latest_state(app_id)?
        .unwrap_or(AppState::Installed);                               // read under the lock
    let mut committed = Vec::with_capacity(steps.len());
    for (to, details) in steps {
        previous.check_transition(*to)?;                               // Err → rollback
        LifecycleRepository::new(&tx).insert(&event(previous, *to, *details, now))?;
        previous = *to;
        committed.push((*to, details.map(str::to_string)));
    }
    let touched = AppRepository::new(&tx).touch(app_id, &now)?;        // non-empty plans only
    AppRepository::new(&tx).require_rowcount(touched, app_id, 1)?;     // deleted → rollback
    tx.commit()?;
    Ok(Committed::new(app_id, committed))
}
```

> **M1.2 corrections to this sketch.** Two facts about the current tree matter
> and are normative for M2:
>
> 1. `AppRepository::require_rowcount` **does not exist** (`repositories.rs:105`
>    has `touch`, which discards the affected-row count). The sketch above names
>    a method M2 must add, or `touch` must return `usize` so the writer can check
>    it. The check is required because `UPDATE ... WHERE id = ?1` on a deleted
>    row succeeds with 0 rows; without it a plan could be committed for an
>    application deleted by a competing writer.
> 2. The sketch had an unconditional `touch` and used `step.to` although the
>    signature in §8.5 passes `(AppState, Option<&str>)` tuples. Both are fixed
>    above. The empty-plan early return is the important one: it is what makes
>    tracked refusals and adoption decisions genuinely zero-write.


Why this and not "move the read inside the transaction":

| Approach | Serialization | Failure when a second writer commits first |
|---|---|---|
| today: read outside, then DEFERRED write | none | both validate against the same stale state and both write |
| read inside a DEFERRED transaction | none at read time | upgrade fails with `SQLITE_BUSY_SNAPSHOT`, which `busy_timeout` does **not** wait out — an opaque busy error, not a validation error |
| **`BEGIN IMMEDIATE`, then read** | OS file lock held for the whole read-validate-write | second writer waits up to 5 s, then validates against the committed state (correct `InvalidTransition`) or gets `SQLITE_BUSY` |

SQLite locks are OS-level file locks, so the same guarantee covers a second
NEXUS process. Nothing new is added: no application-level retry loop, no second
thread, no dependency. A `SQLITE_BUSY` that survives the 5 s timeout rolls back,
surfaces as an `Err` from `commit_plan`, and the coordinator reports it as a
`Problem` ("another NEXUS instance is writing"); it is not a lifecycle state and
is not retried automatically.

**Deterministic concurrency tests** (file-backed; `open_in_memory` cannot back
two connections):

```rust
// tests/registry_tests.rs or tests/database_tests.rs
#[test]
fn a_plan_is_validated_against_the_latest_committed_state() {
    let (root, path) = temp_db();
    let mut a = AppRegistry::new(database::open(&path)?, root.clone());
    let mut b = AppRegistry::new(database::open(&path)?, root.clone());
    let app = a.create_app("Mail", "https://mail.example", BrowserEngine::WebKit)?;
    a.transition(app.id, AppState::Launching, None)?;
    a.transition(app.id, AppState::Active, None)?;

    assert_eq!(b.state(app.id)?, AppState::Active);        // b has read the old row
    a.commit_plan(app.id, &[Unloading, Unloaded])?;        // a closes it

    let before = b.history(app.id)?.len();
    let error = b.commit_plan(app.id, &[Unloading, Unloaded]).unwrap_err();
    assert!(matches!(error, NexusError::InvalidTransition { .. }));
    assert_eq!(b.history(app.id)?.len(), before);          // nothing written
    assert_eq!(b.state(app.id)?, AppState::Unloaded);
}

#[test]
fn a_held_write_lock_makes_the_second_writer_wait_and_write_nothing() {
    // holder takes BEGIN IMMEDIATE; the second registry has a 50 ms busy timeout
    let error = second.commit_plan(app.id, &[AppState::Crashed]).unwrap_err();
    assert!(is_busy(&error));
    assert_eq!(history_len(&path, app.id), before);        // rolled back
    drop(holder_tx);
    second.commit_plan(app.id, &[AppState::Crashed]).unwrap();  // succeeds after release
}
```

> **Retired (M0-A.1).** The two tests above and the paragraph below are retained
> as the record of the first clarification. They are **not** the R2 regression
> test. The first is sequential: `a.commit_plan` runs to completion before
> `b.commit_plan` is called, so no lock is ever held across writer B's attempt
> and the two writers never contend. It proves that a plan re-reads the state,
> not that concurrent writers serialize. The second test is sound; it is kept
> below with a sharper rollback assertion.

The first test fails today at the *second* `transition` (it would be accepted,
producing a duplicate `Unloading` whose `previous_state` is `Active`), so it is
the regression test for R2. The second is deterministic: `BEGIN IMMEDIATE`
holds the `RESERVED` lock, so the second `BEGIN IMMEDIATE` cannot be granted and
returns `SQLITE_BUSY` when its short timeout expires — no timing race.

**Corrected competing-writer test (M0-A.1, operative).** Two independent
connections to one temporary **file** database. Writer A takes a
`BEGIN IMMEDIATE` transaction, reads and validates under the lock, and commits a
sequence that invalidates writer B's plan. B is held back by a barrier and
reports through its SQLite busy handler that it is blocked on A's lock, so the
ordering is proven rather than hoped for: channels and a barrier, no sleeps.

```rust
// tests/registry_tests.rs — requires a file-backed helper; see capability check
#[test]
fn a_competing_writer_validates_against_the_latest_committed_state() {
    let (root, path) = file_db("competing-writer");

    let mut registry = file_registry(&path, &root, Duration::from_secs(5));
    let app = registry
        .create_app("Mail", "https://mail.example", BrowserEngine::WebKit)
        .unwrap();
    registry.transition(app.id, AppState::Launching, None).unwrap();
    registry.transition(app.id, AppState::Active, None).unwrap();

    // ---- Writer A: an independent connection holding the write lock. ----
    let mut writer_a = Connection::open(&path).unwrap();
    writer_a.busy_timeout(Duration::from_secs(5)).unwrap();
    let mut tx = writer_a
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap(); // BEGIN IMMEDIATE: the lock is held from here

    // A reads and validates the very step B is about to try.
    let current: String = tx
        .query_row(
            "SELECT next_state FROM lifecycle_events\n              WHERE app_id = ?1 ORDER BY id DESC LIMIT 1",
            params![app.id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(current, "active"); // states are stored lowercase (as_str)
    AppState::parse(&current)
        .unwrap()
        .check_transition(AppState::Unloading)
        .unwrap();
    AppState::Unloading
        .check_transition(AppState::Unloaded)
        .unwrap();

    // ---- Deterministic rendezvous. ----
    //  gate:      B cannot attempt before A owns the lock.
    //  blocked:   B's busy handler proves B is inside its competing
    //             BEGIN IMMEDIATE, i.e. it has not read yet.
    //  release:   A is committed, B may retry.
    let gate = Arc::new(Barrier::new(2));
    let (blocked_tx, blocked_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let (result_tx, result_rx) =
        mpsc::channel::<(Result<Vec<AppState>, NexusError>, usize, AppState)>();

    let worker = {
        let gate = Arc::clone(&gate);
        let (path, root) = (path.clone(), root.clone());
        let id = app.id;
        thread::spawn(move || {
            // The test owns B's connection until AppRegistry takes it, so the
            // busy handler can be installed here.  It replaces the 5 s timeout
            // that database::open configured.
            let mut connection = database::open(&path).unwrap();
            let mut signalled = false;
            let mut release_rx = release_rx;
            connection
                .busy_handler(Some(move |_attempts: i32| {
                    if signalled {
                        return false; // second contention: fail loudly, never hang
                    }
                    signalled = true;
                    blocked_tx.send(()).ok();
                    release_rx.recv().is_ok() // wait for A's commit, then retry
                }))
                .unwrap();
            let mut b = AppRegistry::new(connection, root);

            gate.wait(); // B cannot reach commit_plan before A holds the lock
            let outcome = b.commit_plan(id, &[AppState::Unloading, AppState::Unloaded]);
            result_tx
                .send((outcome, b.history(id).unwrap().len(), b.state(id).unwrap()))
                .unwrap();
        })
    };

    gate.wait(); // A holds the lock
    blocked_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("writer B must reach the lock while writer A holds it");

    // A commits the sequence that makes B's first step invalid.  `updated_at`
    // gets a sentinel: timestamp_now() is second-granular, so only a value it
    // cannot produce makes the "B touched nothing" check exact.
    insert_event(&tx, app.id, Some("active"), "unloading");
    insert_event(&tx, app.id, Some("unloading"), "unloaded");
    tx.execute(
        "UPDATE applications SET updated_at = ?2 WHERE id = ?1",
        params![app.id.to_string(), "1999-01-01T00:00:00Z"],
    )
    .unwrap();
    tx.commit().unwrap(); // releases the lock
    release_tx.send(()).unwrap(); // B may retry

    let (outcome, history, state) = result_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("writer B must return after A commits");
    worker.join().unwrap();

    assert!(
        matches!(outcome, Err(NexusError::InvalidTransition { .. })),
        "B must validate against the committed state, got {outcome:?}"
    );
    assert_eq!(history, 4, "A wrote two events; B wrote none");
    assert_eq!(state, AppState::Unloaded);
    assert_eq!(
        updated_at(&path, app.id),
        "1999-01-01T00:00:00Z",
        "B must not touch updated_at"
    );
}
```

The `recv_timeout` calls are deadlock detectors, not coordination: the ordering
is carried by the barrier and the two channels, and no assertion depends on how
long anything takes. If B panics before reaching the lock, the test fails
instead of hanging; if everything is correct, both receives return immediately
after A's commit.

**Why this test fails under the original deferred read-then-write order.** With
`latest_state` read *before* `transaction()`, B's sequence is:

1. `SELECT ... ORDER BY id DESC LIMIT 1` returns `Active`. A WAL reader does not
   wait for A's `RESERVED` lock, so the read succeeds and is **stale**.
2. `Active → Unloading → Unloaded` validates in memory.
3. `BEGIN DEFERRED` succeeds; a deferred BEGIN takes no lock.
4. The first `INSERT` needs the write lock, is refused, and the busy handler
   fires. That is the signal the test waits on, and it proves B had already
   read before A committed — the ordering the old implementation depends on.
5. A commits and releases. B's retry now holds a read snapshot older than the
   WAL end, so the write upgrade fails with `SQLITE_BUSY_SNAPSHOT`, a distinct
   extended result code that SQLite does **not** pass to the busy handler.

The assertion is `Err(NexusError::InvalidTransition { .. })`; the old order
returns `Err(NexusError::Database(..))` with a snapshot/busy failure, so the test
fails at its first assertion. The other two hypotheses are also caught: if the
upgrade succeeded instead (a non-WAL or shared-cache configuration), B would
append a second `Unloading` whose `previous_state` is `Active`, so `history == 4`
fails; and if B had waited for the lock before reading, the busy handler could
not have fired at step 4, so the test would fail at the rendezvous instead of
silently passing.

**Held-lock timeout and rollback (kept).** Same two connections, opposite
question: a held lock must surface as a busy failure with no partial write, not
as a state verdict.

```rust
#[test]
fn a_held_write_lock_returns_busy_and_writes_nothing() {
    let (root, path) = file_db("held-lock");
    let mut registry = file_registry(&path, &root, Duration::from_secs(5));
    let app = registry
        .create_app("Mail", "https://mail.example", BrowserEngine::WebKit)
        .unwrap();
    registry.transition(app.id, AppState::Launching, None).unwrap();
    registry.transition(app.id, AppState::Active, None).unwrap();
    let before = registry.history(app.id).unwrap().len();
    let updated_before = registry.get_app(app.id).unwrap().unwrap().updated_at;

    let mut holder = Connection::open(&path).unwrap();
    let tx = holder
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();

    // B keeps the production path but a 50 ms timeout, so contention surfaces
    // as SQLITE_BUSY instead of waiting for A.  busy_timeout() takes &self, so
    // this needs no production change.
    let mut b = file_registry(&path, &root, Duration::from_millis(50));
    let error = b.commit_plan(app.id, &[AppState::Crashed]).unwrap_err();
    assert!(is_busy(&error), "expected SQLITE_BUSY, got {error:?}");
    assert_eq!(b.history(app.id).unwrap().len(), before, "no event was written");
    assert_eq!(b.state(app.id).unwrap(), AppState::Active);
    assert_eq!(
        b.get_app(app.id).unwrap().unwrap().updated_at,
        updated_before,
        "the rollback left updated_at untouched"
    );

    tx.rollback().unwrap();

    // The same plan succeeds once the lock is free: nothing was consumed.
    b.commit_plan(app.id, &[AppState::Crashed]).unwrap();
    assert_eq!(b.state(app.id).unwrap(), AppState::Crashed);
}

fn is_busy(error: &NexusError) -> bool {
    matches!(
        error,
        NexusError::Database(rusqlite::Error::SqliteFailure(code, _))
            if matches!(
                code.code,
                rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
            )
    )
}
```

The short timeout is the point: with the default 5 s, B would wait and then
succeed, which proves nothing about rollback. 50 ms of contention is not a
scheduling assumption — the holder is established before B is constructed and
released only after B has returned.

**Prerequisite check.** None is missing. Two `AppRegistry` values over two
`database::open` connections already compile and are used by
`tests/chromium_graphical.rs:213`; `transaction_with_behavior` exists in the
pinned rusqlite; WAL is already on. The tests must use a temp **file**, not
`open_in_memory`.

**Capability check for the corrected test (M0-A.1).** It needs no production
change, no new dependency and no thread inside the crate:

* `database::open(&path)` returns the `Connection` **before** it is moved into
  `AppRegistry::new` (`app_registry.rs:29-31`), and rusqlite 0.43.0's
  `Connection::busy_handler(&mut self, Option<F>) where F: FnMut(i32) -> bool`
  (docs.rs) is therefore installable by the test on writer B. `busy_timeout`
  takes `&self` (`connection.rs:34`), so the held-lock variant needs only the
  connection the test already holds.
* The threads are the test's own two threads; `std::sync::{mpsc, Barrier}` is
  std, already used by the graphical suites.
* New test-only helpers are required because `tests/common/mod.rs:18-23` is
  in-memory: `file_db(label)` (temp root, `database::open`, one
  `database::run_migrations`), `file_registry(path, root, busy)` returning an
  `AppRegistry`, plus two one-line helpers, `insert_event(&tx, id, prev, next)`
  and `updated_at(&path, id)`.
* Documents touching the same file (`-wal`, `-shm`) live under the temp root and
  disappear with the directory.
* One API detail is to be pinned when M2 writes the test: the docs.rs page for
  0.43.0 shows `F: FnMut(i32) -> bool` but truncates the remaining bounds
  (`Send + 'static` in practice). If a capturing closure is rejected, the
  fallback is a plain `fn` handler plus a `static` channel relay; the
  synchronization shape does not change.

#### 8.13.7 Startup reconciliation is an ordinary plan producer

Unchanged in substance from §8.8, restated in the clarified contract:

* one `Trigger::Reconcile` evaluation per row that claims a runtime
  (`Launching`, `Active`, `Idle`, `Recovering`, `Unloading`), probes read-only,
  decisions fixed before anything is written;
* it writes through the same `commit_plan`, so there is one persistence owner;
* it never spawns (§8.13.5); a live Chromium runtime is `Track`ed with a fresh
  token (allocated on acceptance, §8.13.10) so monitoring resumes, and this is
  what makes D1 unreachable;
* a live windowless Chromium runtime is recorded as `Idle`, never duplicated and
  never killed;
* missing evidence writes nothing and is logged as unclassified — a crash is
  never inferred from an absent probe;
* WebKit rows are left untouched (the runtime cannot outlive the process and
  NEXUS cannot distinguish its own exit from a crash).

#### 8.13.8 What the clarification does **not** change

* WebKit recovery rebuilds an embedded runtime; Chromium recovery adopts a
  surviving external runtime or spawns only once absence is established (§8.10).
* `Idle` Chromium with a live windowless process is not duplicated or killed
  (§8.9).
* Generations/tokens reject stale observations before any read or write (§8.6 as
  amended by §8.13.10: the coordinator allocates, the adapters only store).
* GTK/WebKit objects stay on the GLib main context; no Tokio; no new thread.
* No deep runtime trait: the coordinator interprets evidence, it does not wrap
  either engine (§7.3 stays rejected).
* No new lifecycle states and no removed edges; `Error → Launching` remains the
  only exit from `Error` and is always user-initiated.

#### 8.13.9 Test obligations added by this clarification

These extend §9.1 and are headless:

1. **Plan invariants.** `Nothing` writes nothing and consumes no generation;
   `Act` with empty transitions performs no write; `Refused` never yields a start
   action; `Refused.track` is `Some` only for a `Track` intent; every `Plan`
   variant is reachable only with the shape in §8.13.4.
2. **No partial plans.** A step list whose second step is invalid produces
   `Err(InvalidTransition)` and a history length unchanged by the call.
3. **Reconcile forbids spawn.** Every `(state, evidence)` pair evaluates to a
   decision whose intent is not `Spawn`, for all states and probes.
4. **Competing writer** and **held lock**, exactly as written in §8.13.6
   (M0-A.1) — the R2 regression tests.
5. **Single writer.** `AppRegistry::transition` is asserted to route through
   `commit_plan` (a fake/recording repository counts exactly one `commit_plan`
   per transition), so no second write path survives.
6. **Token purity and monotonicity.** Because `decide` is a free function it
   cannot mint; assert that `accept` allocates exactly one generation per
   token-bearing plan, that the value strictly increases, that `Nothing`, a
   non-tracking `Refused` and an `Err` consume none, and that after a
   re-allocation the previous token is rejected and the new one accepted.
7. **Receipt binding, in every build (§8.13.11.2–8.13.11.4).** A receipt whose
   states, `details` or `app_id` do not describe the presented decision returns
   `Err` and allocates nothing; `Intent::Spawn` with an empty receipt returns
   `Err`; the same assertions must hold under `--release`. A receipt is used at
   most once (not `Clone`, consumed by value).
8. **Empty plans are zero-write (§8.13.11.5).** `commit_plan(app, &[])` with an
   existing app returns `Ok`, leaves `history` length and `updated_at`
   bit-identical, and opens no write transaction; with a missing app it returns
   `Err(NotFound)` and still writes nothing. `accept` on the empty receipt then
   allocates exactly one generation for `Intent::Track` and none for
   `Intent::None`.
9. **The two disputed presence rows (§8.4, §M1.2-A).** For `Launching`,
   `Recovering`, `Installed`, `Unloaded` and `Error` with `LiveWindowless`, assert
   exact transitions, `Intent::Track`, the `WINDOWLESS_RUNTIME` problem, zero
   generation for the decision, one on acceptance, and a `Refused` plan that
   carries no start action. For WebKit, assert `UNSUPPORTED_EVIDENCE`,
   `Intent::None`, no transition and no token. The owning phase is M2.

#### 8.13.10 Token ownership and generation allocation (amends §8.6)

**The contradiction, exactly.** Three statements could not all hold:

| Source | Statement | Problem |
|---|---|---|
| §8.13.2 | `decide` is pure: no I/O, no clock, no registry | a counter is state |
| §8.13.3 (M0-A) | `Decision.action = Spawn { token }` / `Track { token }` | deciding requires a token |
| §8.6 | "the coordinator mints ... the host's monotonic counter" | two hosts, and no host exists at decide time |

A pure function cannot increment a counter, and a token minted by either engine
host cannot be the coordinator's authority: each host counter is per `Surface` /
`ChromiumHost` instance, starts at 0 in every build, and does not survive the
reconcile that adopts a surviving Chromium runtime.

**Chosen design: the obligation is pure, the identity is allocated.**

| # | Rule | Owner |
|---|---|---|
| 1 | Plan the required action as `Intent { None, Spawn, Track }` — no token, no counter, no clock. | `decide` (free function) |
| 2 | Commit the decision's transitions in one `BEGIN IMMEDIATE` transaction; an invalid step writes nothing. | `AppRegistry::commit_plan` |
| 3 | Allocate a generation **only after** the commit returned `Ok`, and only when the intent is `Spawn` or `Track`. | `LifecycleCoordinator::allocate` |
| 4 | Hand the token to the executable `Action`; the adapter stores it next to its runtime. | `accept`, adapter |
| 5 | Reject an observation whose token is not the app's current token, before any read or write. | `observe` |
| 6 | Mint nothing for `Nothing`, a non-tracking `Refused`, or an `Err`; a failed or empty plan consumes no generation. | `accept` |

**Why this is pure *and* monotonic.** Purity is structural: `decide` is a free
function over `(AppState, Engine, &Trigger)`, so it has no `&mut self`, no
registry and no counter to touch, and `Decision.intent` has no field that could
carry a token. Monotonicity belongs to one `u64` field on the coordinator,
incremented once per allocation, never reset, never derived from
`timestamp_now()` (`models/app.rs:124-126`, second-granular and repeating).

The counter is process-local and **not** persisted:

* tokens are never written to SQLite, so a persisted counter would add a second
  writer path with no reader;
* no runtime binding survives the process, so a token from a previous run must
  not validate — restarting at 0 is exactly right;
* a Chromium runtime that does survive a NEXUS restart is re-bound by
  `Trigger::Reconcile` with a freshly allocated token (§8.13.7), so the new
  process's generation space is self-consistent.

Monotonic *within* one coordinator instance is the whole requirement: stale
detection compares a token with the current one for the same app, never across
run boundaries.

**Adapter side (the only mechanical change, M3/M4).** `app_window.rs:323-324` and
`chromium/mod.rs:610-611` today increment a local `Cell<u64>` and store the
result as `Surface.generation` / `Runtime.generation`. Under this contract the
number comes from `token.generation`; the comparison that drops a stale callback
(`app_window.rs:335`, `mod.rs:870-885, 953-970`) is unchanged. One allocator,
one value per runtime, the same drop behaviour. An adapter may keep a purely
local filter provided it can only ever *drop* an event: authorization is the
coordinator's check, never the host's.

**Rejected alternatives.**

| Alternative | Why rejected |
|---|---|
| `decide` takes `&mut u64` (or an allocator closure) | purity becomes a convention; a `Refused` or an invalid plan could still advance the counter; §8.13.9's non-consumption test could not observe it |
| `Decision` carries a placeholder token filled in later | two token representations, and a reachable state where `Decision` holds a token that is not yet valid |
| The adapter mints and returns the token | two allocators (the two hosts), contradicting §8.6; a reconcile-adopted runtime's token would depend on which host built it |
| Persist the counter in SQLite | a second writer path that buys nothing, and a token from a previous process could validate against a fresh runtime |
| One `static AtomicU64` | state outside the coordinator; test order would set token values and make the monotonicity test order-dependent |

**Consistency after the change.** §8.13.2's diagram (`decide -> Decision`,
`commit_plan`, adapter performs the accepted `Action`), §8.13.3's types,
§8.13.4's token column, §8.13.5 (reconcile and observation never `Spawn`, so
they never allocate), §8.13.7 ("a fresh token" = allocated on acceptance),
§8.13.8 (stale rejection before any read or write), §8.13.9 (tests 1, 4 and 6)
and §8.6 (amended) now say the same thing. No operative statement in §8.13 mints
a token inside `decide`, and none gives the counter to an adapter; the two
retained M0-A blocks that did are marked superseded.

#### 8.13.11 Commit receipt and empty plans (M1.2)

**Why the seam must be structural.** M1's `coordinator.rs` proves the token is
allocated only after a commit by requiring a `Committed` value. It then left
that value constructible from every module in the crate (`pub(crate) fn new`,
`coordinator.rs:193`) and checked receipt/decision agreement with a
`debug_assert_eq!` (`coordinator.rs:242-250`). In a release build this is
accepted:

```rust
coordinator.accept(Committed::new(app, Vec::new()), spawn_decision)
// → Plan::Act { transitions: [], action: Action::Spawn { token } }
```

That starts a runtime with no `Launching` row written. A debug assertion is not
a contract, and `pub(crate)` is not a boundary. M2 introduces the only
legitimate producer, so this is the moment to close it.

**8.13.11.1 Receipt ownership.** `Committed` is defined in the module that owns
the writer (`core/app_registry.rs`, or a `core/commit.rs` used only by it), with
private fields and a constructor that is **not** `pub` and **not**
`pub(crate)`. Its only public surface is read-only: `app_id()`, `steps()`,
`into_states()`. The coordinator may name the type and consume it; no other
module can build one.

Consequences, both intentional:

* `Committed` is **not** `Clone` and is consumed by `accept`, so one receipt
  authorises at most one allocation. (M1 derives `Clone`; M2 removes it.)
* M1's `accept` tests that call `Committed::new` from `coordinator.rs` must move
  into the writer's module at M2, or use a `#[cfg(test)]` constructor defined
  there. This is a test-code change owned by M2, not by this amendment.

**8.13.11.2 Binding is to the immutable plan, not to a decision identity.**
`decide` is a pure free function over `(state, engine, trigger)` and `Decision`
carries no identity, no app id and no token; it cannot, without breaking
§8.13.10. So the receipt binds:

* `app_id` — the row it was written for; and
* the exact ordered sequence of committed `(AppState, Option<String>)` — states
  **and** `details`, because `details` is persisted with the event.

`accept` compares that sequence with `decision.transitions` structurally, in
every build. Two decisions with the same transition list are the same plan and
the same persisted effect, so accepting either is sound; a decision whose states
or reasons differ cannot match. Matching on `intent` is impossible and
unnecessary: `intent` never decides a write, and `Spawn` is guarded separately
(8.13.11.4).

**8.13.11.3 Failure behavior.** `accept` returns `Result<Plan>`. A mismatch, a
receipt for another application, or a receipt for a plan the writer rejected
returns a distinguishable error (§`NexusError::CommittedDecisionMismatch`) —
never a `Plan`, never a panic, never a token, never a `current` update. It must
be an `if`/`match`, not `debug_assert!`, and the M2 gate includes one
`--release` execution of the mismatch test.

**8.13.11.4 Ordering and generation rules (normative).**

1. `commit_plan` runs and returns `Ok(receipt)` or `Err`. `Err` means no
   receipt — the caller cannot reach `accept`.
2. `accept` first checks the receipt against the decision (8.13.11.2) and then
   checks `Intent::Spawn` implies at least one committed transition. Any failure
   returns `Err` before step 3.
3. Only then does `accept` call `allocate`. `Intent::None` and a `Spawn`
   downgraded by the `Spawn + problem` invariant allocate nothing.
4. Exactly one generation per token-bearing accepted plan; strictly increasing;
   process-local; never persisted; never derived from a clock.
5. `None`, non-tracking `Refused`, `Err`, and an empty `Nothing` plan consume no
   generation. A token-bearing plan with zero transitions (`Track`) consumes
   exactly one: the runtime exists and must be identified.
6. A replacement token inserted into `current` invalidates the previous one
   before any observation can use it.

**8.13.11.5 Empty-plan commit semantics (normative).** A plan with zero
lifecycle steps is what the two disputed presence rows and every adoption
produce. `commit_plan(app_id, &[])` must:

1. verify that the application row exists;
2. return a successful receipt for exactly that empty plan;
3. write no lifecycle event;
4. not update `updated_at`;
5. open no write transaction (nothing to serialize and nothing to write);
6. return `Err(NotFound)` when the row does not exist — no receipt, so no token
   can be minted for a deleted app;
7. allocate nothing by itself; allocation happens only in `accept`.

The existence check is not serialized against a concurrent delete, and does not
need to be: the receipt authorises no write, the row is unchanged, and the first
observation carrying the token fails closed on the
`lifecycle_events.app_id → applications.id` foreign key. This is recorded as a
trade-off, not an oversight: taking `BEGIN IMMEDIATE` to prove a negative would
serialize every adoption against every writer for no state change.

**8.13.11.6 What this does not change.** `Refused` still may carry committed
transitions (a crash discovered by a probe is recorded and the retry refused);
`Refused.track = Some` still means "observe, start nothing"; `Nothing` still
means nothing happened. WebKit remains unable to produce `LiveWindowless`: a
conforming adapter reports `NoRuntime`, and any other presence is the
`UNSUPPORTED_EVIDENCE` refusal with `Intent::None`, no transition and no token.

---

## 9. Proposed testing strategy

The strategy follows the shape of the design: the decision table is pure and
headless; the mechanical seam is graphical and few.

### 9.1 Headless — coordinator and table (no display, no browser)

1. **Transition validation, exhaustive.** For every
   (`AppState`, `Engine`, `Request`, `Presence`) and
   (`AppState`, `Engine`, `Observation`): the decision is either `None` or a
   sequence where every step is allowed from the simulated previous state and
   every non-empty sequence starts from the current state. This is the test that
   would have caught D2 before a release.
2. **Every decision writes exactly one event group.** A fake registry records
   calls; assert one `commit_plan` per decision, **no write when the plan's
   transitions are empty**, and no write after `Gone{clean: None}`. (Revised by
   M0-A: a `Refused` plan may carry committed transitions — §8.13.4 — so the
   assertion is on the transitions, not on the variant name.)
3. **Reconciliation matrix.** Fake probes per state:
   `Active + LiveWindow → Active` (no write, adopt),
   `Active + LiveWindowless → Idle`,
   `Active + Gone{clean:true} → Unloaded`,
   `Active + Gone{clean:false} → Crashed`,
   `Active + Gone{clean:None} → no write`.
4. **Token staleness.** A stale `RuntimeToken` produces no read, no write and no
   problem; a fresh one does. After a re-allocation the previous token is
   rejected and the new one accepted (§8.13.10).
5. **Failure injection.** Each `LaunchFailed`/`LoadFailed` from each state maps to
   the documented state or to a problem with no write; repeat for `Refused`.
6. **Startup reconciliation is read-only until decided.** Probe returns a live
   runtime for an `Active` row; assert the resulting history contains **no**
   `Crashed` (the D1 regression test).
7. **Idle entry.** `Idle + LiveWindowless` → no write, one report, runtime adopted;
   `Idle + NoRuntime(clean)` → `Unloading → Unloaded → Launching`;
   `Idle + NoRuntime(abrupt)` → `Crashed → Recovering`.
8. **Event-log consistency.** After each scenario, `AppRegistry::state` equals the
   last event, and the history parses and alternates `previous → next` (the
   existing `lifecycle_tests.rs` style, extended).

These run in the normal `cargo test` suite with an in-memory database
(`database::open_in_memory`, `src/database/connection.rs:27-31`).

### 9.2 Graphical — WebKit regression (8 existing + 2 new)

Existing (`tests/webkit_graphical.rs`, `#[ignore]`): persistence, isolation,
service worker, three independent windows, crash/recover, memory accounting.
New:

9. Close a window during `Recovering` → `Error` or `Unloading→Unloaded` (the fixed
   D3 behaviour), never a stuck `Recovering`.
10. Delete from the dashboard while the window is open → the window closes, the
    runtime is dropped, no event is written for the deleted row (D4).

### 9.3 Graphical — Chromium regression (10 existing + 4 new)

Existing (`tests/chromium_graphical.rs`, `#[ignore]`): attribution, Brave wrapper
identity, duplicate launch, crash classification, storage isolation, restart
adoption, idle, clean exit after idle, windowless non-duplication, delete keeps
the profile.
New:

11. **Restart adoption writes no crash:** reopen after a restart and assert the
    history contains `Active` only (no `Crashed`, no `Recovering`) — D1.
12. **Startup reconciliation:** start a second `AppContext` while a browser is
    alive; assert the row becomes/remains `Active` **before** any Open, and the
    monitor resumes (crash it afterwards and see `Crashed`).
13. **Windowless open:** Open an `Idle` app whose browser is windowless; assert
    `Idle` is unchanged, the runtime stays tracked, the browser is untouched, one
    dialog is requested, and a later clean exit still reaches `Unloaded` (D5).
14. **Startup timeout:** a launch that never produces a window ends `Error` (not
    `Crashed`, not stuck `Launching`) — D2. Requires a deliberately broken
    launch (e.g. a scripted browser that starts no window), not a 15 s wait.

Graphical tests use temporary `XDG_*` directories and dedicated profiles
(`tests/chromium_graphical.rs:194-240`); none touches the user's browser profile.

### 9.4 Race and duplicate tests

* Two queued Open calls in one process (already covered for Chromium; add the
  WebKit map assertion at the coordinator level).
* Two `AppContext`s on the same database (headless): both request Open for the
  same app; exactly one spawn action is planned per generation, and the singleton
  guard still refuses the second browser. This is the R2 regression test, marked
  `#[ignore]` if it needs a real browser.
* A scan observation arriving after a token replacement is dropped (already
  partially covered; add the coordinator-level assertion).

### 9.5 What remains UNKNOWN and needs a real session

* Native Wayland behaviour without XWayland (R6): the state consequence can only
  be observed on such a session.
* Slow browsers (window appears after 15 s): the D2 table is testable with a
  scripted launch, but the real-world timing distribution is not known.
* Two NEXUS instances writing concurrently: a stress test can show the read-outside-
  transaction window, but not prove its frequency.

---

## 10. Migration sequence for a future implementation phase

Each step is independently committable and leaves the tree green.

| Step | Change | Gate |
|---|---|---|
| **M0** | Commit the accepted Phases 2B.1, 2B.1.1, 2B.2, 2B.3, 2B.3.1 as atomic commits. No code change. | `git status` clean except this report; 117 headless tests pass |
| **M1** | Add `src/core/coordinator.rs` with `Engine`, `Presence`, `RuntimeToken`, `Request`, `Observation`, `Intent`, `Decision`, `Transition`, `Plan`, `Action`, `Problem`, the pure free `decide(state, engine, trigger)` table and `LifecycleCoordinator::accept`/`allocate` (§8.13.3, §8.13.10). Nothing calls it yet. | New headless table tests (9.1.1–9.1.4) and the token purity/monotonicity test (§8.13.9.6) pass; no behaviour change |
| **M2** | Add `AppRegistry::commit_plan` (**`BEGIN IMMEDIATE`**, `previous` read inside the lock, §8.13.6). Reimplement `AppRegistry::transition` on top of it so there is one writer. | All 117 tests still pass; the competing-writer and held-lock tests (§8.13.6) pass; R2 closed for every path |
| **M3** | Route `ChromiumHost::open`, `apply_launch`, `apply_launch_failure`, `apply_observation`, `fail` and `enforce_timeouts` through the coordinator. Fixes D1, D2, D5. Delete `entry_transitions` and the local decision map. | 10 existing Chromium graphical tests + 11–14; headless suite |
| **M4** | Route `app_window::{entry_state, handle_event, shutdown}` through the coordinator. Fixes D3. Delete the duplicate mapping. | 8 existing WebKit graphical tests + 9 |
| **M5** | Add `reconcile_all` to `AppContext::build`; adopt live Chromium runtimes at startup (R1). | New test 12; existing adoption test unchanged |
| **M6** | Coordinator-owned `delete`: close WebKit windows, drop Chromium tracking, keep profiles. Fixes D4. Remove the empty `on_deleted` callback. | New test 10; delete test unchanged |
| **M7** | Cleanup: remove the unused `_state` parameter of `app_window::build` (`app_window.rs:50`), the `running`/`crashed` misnamed flag, and any now-dead helper. | `cargo fmt --check`, `cargo clippy -- -D warnings`, `make check` |

M3 and M4 are the only steps that touch runtime behaviour; each is gated by the
graphical suite for its engine. If M3 regresses, M1–M2 remain useful and inert.

---

## 11. Scope compliance and working-tree integrity

### 11.1 Recorded before the audit

```
$ git rev-parse HEAD
44482a0db8d44de06b00e6c7c1132705542d121b
$ git rev-list --count HEAD
19
$ git status --porcelain=v1
 M docs/STATUS.md
 M nexus/Cargo.lock
 M nexus/Cargo.toml
 M nexus/README.md
 M nexus/docs/ARCHITECTURE.md
 M nexus/docs/DATABASE.md
 M nexus/docs/LIFECYCLE.md
 M nexus/src/application.rs
 M nexus/src/core/app_registry.rs
 M nexus/src/core/lifecycle.rs
 M nexus/src/database/migrations.rs
 M nexus/src/error.rs
 M nexus/src/lib.rs
 M nexus/src/models/app.rs
 M nexus/src/models/profile.rs
 M nexus/src/ui/app_window.rs
 M nexus/src/ui/components/app_list.rs
 M nexus/src/ui/dashboard.rs
 M nexus/src/ui/dialogs.rs
 M nexus/src/ui/mod.rs
 M nexus/tests/database_tests.rs
 M nexus/tests/lifecycle_tests.rs
 M nexus/tests/registry_tests.rs
?? nexus/data/migrations/002_profile_integrity.sql
?? nexus/data/migrations/003_profile_uniqueness.sql
?? nexus/research/phase-2a/
?? nexus/research/phase-2b.1.1/
?? nexus/research/phase-2b.1/
?? nexus/research/phase-2b.2/
?? nexus/research/phase-2b.3/
?? nexus/src/chromium/
?? nexus/src/profiles.rs
?? nexus/src/ui/launch.rs
?? nexus/src/webkit.rs
?? nexus/tests/chromium_graphical.rs
?? nexus/tests/chromium_tests.rs
?? nexus/tests/profile_tests.rs
?? nexus/tests/webkit_graphical.rs
?? nexus/tests/webkit_tests.rs
```

### 11.2 Recorded after the audit

```
$ git rev-parse HEAD
44482a0db8d44de06b00e6c7c1132705542d121b
$ git status --porcelain=v1
<the identical list above, plus one line>
?? nexus/research/phase-2b.4/
```

The two lists were compared line by line: the only difference is the new report
directory. `HEAD` is unchanged. No source, test, migration, dependency, UI or
prior phase report was edited. `Cargo.toml`/`Cargo.lock` and the other `M`
entries were already modified before the audit started (they are the uncommitted
Phases 2B.1–2B.3.1 recorded in `docs/STATUS.md`); the audit did not touch them.

### 11.3 Compliance with the phase restrictions

| Restriction | Status |
|---|---|
| Implementation of the coordinator | Not done |
| Refactor of existing backends | Not done |
| Lifecycle states/transitions changed | Not done |
| SQLite schema or migrations changed | Not done |
| Dependencies added | Not done |
| Chromium launch flags changed | Not done |
| WebKit session/profile behaviour changed | Not done |
| Automatic resource management/unloading | Not done |
| UI layout changed | Not done |
| Prior phase reports modified | Not done |
| One report added under `nexus/research/phase-2b.4/` | Done: `PHASE2B_4_ARCHITECTURE_AUDIT.md` |
| Commits, pushes, installs | None |
| Graphical/browser tests executed | None (skipped by default; not claimed) |
| Headless tests executed | Yes: 117 passed, 0 failed (`cargo test --locked`) |

---

## 12. Final recommendation

### 12.1 Is a coordinator justified?

**Yes — a thin one (Option 2).** The evidence is not "the code is messy"; it is
that the two backends already disagree about the same decision (D1: what an
`Active` row means after a restart) and have different holes in adjacent
decisions (D3, D4). Persistence and validation are already centralised; only the
decision layer is duplicated. Centralising that layer is the smallest change that
makes the demonstrated defects unrepresentable instead of fixed one by one.

A deep runtime abstraction (Option 3) is **not** justified: the engines do not
share close, recovery or observation mechanics, and forcing them into one trait
would either erase the distinction Phase 2B.3.1 exists to protect or need the
same engine-specific branches behind an interface.

### 12.2 Is implementation safe to begin?

**Not immediately.** Two preconditions:

1. **Commit the accepted work first (M0).** The tree carries five uncommitted
   phases across 23 modified files and 16 untracked paths. Refactoring the same
   modules on top of an uncommitted baseline would make the Phase 2B.1–2B.3.1
   review harder and any regression impossible to bisect. This audit does not
   authorise the commits; it records that they are the prerequisite.
2. **Adopt §8 unchanged.** The contract is deliberately narrow: no trait, no new
   thread, no new state, no new dependency. If implementation starts by widening
   it (a runtime trait, a scheduler, automatic recovery), the safety properties in
   §8.12 are lost.

After M0, the sequence in §10 is safe: M1–M2 are inert, M3 and M4 are each gated
by the graphical suite for one engine, and M5–M6 add behaviour that the current
suite can verify.

### 12.3 Verdict

**PROCEED** with Option 2, in the order M0 → M1…M7, with the §8 contract as the
review baseline.

Residual unknowns that this audit could not settle and that no amount of source
reading will: the real timing of Chromium window appearance on slow machines
(D2's 15 s), behaviour on a Wayland session without XWayland (R6), and the actual
frequency of concurrent NEXUS instances (R2). Each has a proposed test in §9.5
and must be recorded as a limitation until run.


---

## Addendum M5 — operative amendments to §8.4 and §8.13 (2026-12-11)

This addendum is additive. The M3.1 WebKit presence model and the M3.3 Chromium
ownership classification are the implemented contract; M4 audited them and M5
closed the bounded gaps. Nothing above is rewritten. Where this addendum and
§8.4 disagree, this addendum is operative.

### A. `Installed + LiveWindowless` is refused, not tracked

§8.4's row "*`Installed`, `Unloaded`, `Error` + `LiveWindowless` → `RefuseWindowless`:
`Intent::Track`*" is correct for `Unloaded`/`Error` and **superseded for
`Installed`**. `Installed` has no lifecycle claim to repair, and the table refuses
`Installed + LiveWindow`, so a token allocated here could never be used once the
window appeared. The operative row is:

| Current `S` | Probe `P` | Recorded states | Action |
|---|---|---|---|
| `Installed` | `LiveWindowless` | none | `Refused` (`WINDOWLESS_RUNTIME`); no token, process untouched |
| `Installed` | `LiveWindow` | none | `Refused` (`RUNTIME_NOT_ADOPTED`) |

`Unloaded`/`Error` + `LiveWindowless` still track and re-bind through §5.5 when
the window appears.

### B. Chromium end evidence across a genuine restart

`owner::inspect` maps the singleton-lock classification to the presence the
coordinator receives:

| Lock state (no verified owner) | Presence | Meaning |
|---|---|---|
| `Absent` | `NoRuntime` | established absence; a normal exit removed the lock |
| `DeadOwner` (absent PID) | `Gone { clean: Some(false) }` | the runtime ended without removing the lock: abrupt |
| `ReusedOwner` (start time differs from the verified sample) | `Gone { clean: Some(false) }` | the owner is verified dead and the PID was reused: abrupt |
| `Malformed`, `Unreadable`, `UnverifiedOwner` | `Uncertain` | no launch, adoption, token or retirement |
| zombie with readable start time linked to the lock identity | `DeadOwner` | owns nothing: verified dead |
| zombie without a readable start time | `Unreadable` | not proof of prior ownership |

Only a lock that does not exist is a clean end. The process identity is not
persisted across restarts, so the lock inside the application's dedicated profile
plus the durable row claiming a runtime is the end evidence available; NEXUS
never infers a crash from a missing PID alone.

### C. Adoption starts the worker

`ChromiumHost::bind` starts the single worker thread before monitoring begins,
and `request_scan` starts it idempotently if it is missing. A worker that cannot
start, or a dispatch that fails, is reported and retried on the next tick; it is
never represented as successful monitoring. `open`'s early return for a tracked
application is therefore no longer able to leave an adopted runtime unobserved.

### D. WebKit main-frame failure while `Active`

A `LoadFailed` observation is not runtime destruction. For `Active` + `LoadFailed`
the table records nothing, the live `WebView` stays visible, and the UI reveals a
non-blocking banner whose Reload action navigates the **same** runtime back to the
registered address. The status page with Retry remains only for a failure that
retired the token (`Error`). No second `WebView`, session or generation is
created.

### E. Coordinator authority (restated)

The operative statements in §8.13.1–§8.13.2 stand: the coordinator owns every
lifecycle decision and `commit_plan` is the only lifecycle writer; adapters
present engine-supported evidence and never call `AppRegistry::transition`.
`Uncertain` evidence allocates and retires nothing, and a terminal retirement is
bound to the exact generation that produced it.
