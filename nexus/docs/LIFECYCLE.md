# Lifecycle

The domain model is the single source of truth and is stored in
`lifecycle_events`. Two runtimes drive it: the embedded WebKitGTK view (Phase
2B.2) and an external Chrome/Brave window (Phase 2B.3). For WebKit, a finished
main-frame load makes an application Active and a web-process failure makes it
Crashed. For Chromium, `spawn()` means nothing — only an attributed window makes
an application Active.

Since M3 the decision is **coordinator-owned**: both adapters present evidence to
the pure table in `src/core/coordinator.rs`, the registry commits the accepted
plan in one transaction, and only then does the adapter act. No adapter writes a
lifecycle row directly. The engine filter rejects an observation the engine
cannot produce before any decision is taken.

Since M7 the registry writes lifecycle rows through `AppRegistry::commit_plan`;
`transition` is the single-state helper, not a general writer. A plan is
validated and committed under one transaction, so a rejected step writes nothing
and allocates no token.

## Single NEXUS instance

`Application::run()` in `src/application.rs` is the ownership boundary. After
`adw::init()`, the process creates the `adw::Application`, calls `register()`, and
checks `is_remote()` **before** it opens the database, builds `AppContext`,
reconciles persisted applications, probes or adopts a Chromium runtime, creates a
worker, or accepts a lifecycle request.

- A **primary** process logs `primary NEXUS instance acquired`, then acquires the
  database ownership lock and builds the context.
- A **secondary** process logs `another NEXUS instance is primary`, calls
  `run()` only to forward activation to the primary, and exits. It never builds a
  runtime-owning context and writes no lifecycle row.

The application id (`io.github.kaderraji.Nexus`) is registered with the session
bus, so the name is released when the primary process exits. A later process can
then register as primary. A delay or failure in primary initialisation does not
make a secondary process primary: the bus name is held for the primary's whole
lifetime.

### Database ownership lock

The bus name only serialises processes on one D-Bus session. Two sessions can
each own the name while pointing at the same XDG data directory, so the primary
must also own `nexus.owner.lock` in the canonical data directory. The actual
order is:

1. `register()` and `is_remote()` (session-bus gate).
2. `InstanceLock::acquire(data_dir)` — one open descriptor, `try_lock`,
   non-blocking. The path is canonicalised first.
3. The startup test gate.
4. `AppContext` and the database open, migrations, registry and Chromium
   reconciliation.

Contention is checked and fail-closed: the loser logs `this NEXUS instance will
not manage runtimes` and exits successfully without opening the database,
reconciling, starting a worker or writing a row. A permission or I/O failure is
an ordinary startup error. The lock is held until the process exits, and the
operating system releases it on normal exit and on `SIGKILL`; the file is never
deleted and never reclaimed by PID or timestamp. A second context in one process
shares the already-held claim, which keeps the in-process restart fixtures
valid.

The guarantee covers a local filesystem and a data directory that another
process does not modify. Network filesystems are not supported, and deleting the
lock file while NEXUS runs is outside the trust boundary (the lock is attached
to the inode). No path alias, symlink or D-Bus session can bypass it.

A GTK call still precedes registration because GTK must be initialised before an
`adw::Application` can be created. That call neither reads the database nor
touches runtime state.

## Runtime mapping

| Runtime observation | Transition |
|---|---|
| Window opens on a fresh/unloaded/errored app | `→ Launching` |
| Window opens while the row says Active/Idle (the old runtime is gone) | `Unloading → Unloaded → Launching` (a clean end is recorded first) |
| Main `http`/`https` frame finished loading | `Launching/Recovering → Active` |
| Main-frame load failed during launch/recovery | `Launching/Recovering → Error` |
| Main-frame load failed while `Active` | nothing recorded; the live runtime keeps its view and a Reload banner is offered |
| Web process crashed or hit its memory limit | `Active/Idle → Crashed`; `Launching/Recovering → Error` |
| User clicks Recover | `Crashed → Recovering → Active` (session and view rebuilt) |
| User clicks Retry after an error | `Error → Launching` (URL re-read from the database) |
| Window closed while Active/Idle | `Unloading → Unloaded` |
| Window closed before the first load finished | `Launching → Error` |

The internal `about:blank` load of a new view does not count as "finished": only
an `http`/`https` main-frame load moves an application to Active. No signal is
interpreted after its runtime has been replaced (a generation counter drops it),
so a stale callback cannot corrupt the state of the new view.

Failure presentation is generation-bound too. Starting a fresh runtime hides the
previous runtime's banner before the new `WebView` is built
(`clear_banner` in `src/ui/app_window.rs`), and a callback from an older
generation is dropped before it can reveal the banner again. A navigation
failure on the current live runtime still shows the non-blocking Reload banner;
a terminal launch/recovery failure keeps its status page and is not mixed with
that banner.

### Coordinator ownership, uncertainty and end evidence

Every request and observation carries the evidence that produced it
(`Presence`). The table in `src/core/coordinator.rs` is total:

| Evidence | Meaning |
|---|---|
| `NoRuntime` | No owned runtime exists. For Chromium this is also a clean end: the singleton lock is absent, as a normal exit leaves it. |
| `LiveWindow { windows }` | A positively attributed runtime owns at least one window. |
| `LiveWindowless` | A positively attributed Chromium runtime owns no window (the `Idle` runtime). |
| `Gone { clean: Some(true) }` | A runtime ended cleanly. The Chromium scan produces this when the verified process is dead and the singleton lock is absent. The owner probe does not construct it. |
| `Gone { clean: Some(false) }` | A runtime ended abruptly: Chromium's lock still names an owner that is verified dead (absent PID, a changed start time from a verified sample, or a linked zombie), or the process ended with a failed child. This is the only `Presence::Gone` the Chromium owner probe constructs. |
| `Gone { clean: None }` | The runtime ended but the evidence cannot say how (malformed/unreadable lock, unverified zombie). Nothing is written. No adapter constructs this `Presence`; the WebKit adapter uses the equivalent `RuntimeEnded { clean: None }` observation when the synchronous runtime build failed. |
| `Uncertain { reason }` | Ownership or absence could not be established (incomplete `/proc`, unverified singleton owner, failed X11 enumeration, conflicting identity). Never absence, never permission to launch, adopt, allocate or retire. |

A clean shutdown removes Chromium's `SingletonLock`; an abrupt end leaves it in
place. The startup probe therefore maps a dead lock owner to
`Gone { clean: Some(false) }`, so a browser killed while NEXUS was offline is
recorded as `Crashed` rather than a clean `Unloaded`. A zombie is dead only when
its PID and start time link it to the lock identity it holds; an unreadable
start time is uncertain. NEXUS does not persist process identity across restarts,
so the lock plus the durable row that claims a runtime is the end evidence
available; a missing lock is never invented as a crash.

Tokens are generation-bound. A terminal plan retires exactly the generation that
produced it; a stale callback cannot retire or mutate a newer generation. On
`Error` the callback authority is retired while the verified identity is retained
as `LastKnownRuntime`, so a later request can re-adopt the live process with a
fresh generation. A failed commit allocates and retires nothing and keeps the
existing entry.

## External Chromium runtime

| Observation | Transition |
|---|---|
| Open on Installed/Unloaded/Error with no runtime | `→ Launching` |
| Open on Crashed with no runtime | `→ Recovering` |
| Open while the row says Active with no runtime and a clean end | `Unloading → Unloaded → Launching` |
| Open while the row says Active with no runtime and an abrupt end | `→ Crashed`; the user recovers explicitly |
| Open while the row says Idle with no runtime | clean end: `Unloading → Unloaded → Launching`; abrupt end: `Crashed → Recovering` |
| Open while a verified live runtime exists (Active/Idle/Unloaded/Error) | the runtime is adopted; no process is started, and `Active` needs no write |
| Open on `Uncertain` evidence | nothing recorded; no launch, adoption, token allocation or retirement |
| A window is attributed to the verified browser process | `Launching/Recovering/Idle → Active` |
| Browser exits before a window appears | `Launching/Recovering → Error` |
| No attributable window within 15 s of a **spawn** | `Launching → Error` (process left running); an adopted windowless runtime is `Idle` and has no deadline |
| Startup reconciliation finds one uniquely verified owner | tracked: a window makes it `Active`, a windowless process is `Idle`; no process is started |
| Startup reconciliation is ambiguous (`MultipleCandidates`) | nothing recorded; retried 12 times at 500 ms with fresh evidence, then reported; no adoption, spawn or token allocation |
| Window gone, browser main process still alive | `Active → Idle` (runtime still tracked, same PID and profile) |
| A window is attributed again while idle | `Idle → Active` |
| Browser shuts down cleanly after the window is gone | `Idle → Unloading → Unloaded` |
| Browser ends abruptly after the window is gone | `Idle → Crashed` |
| Window gone and browser gone in the same scan | `Active → Unloading → Unloaded` or `Active → Crashed` |
| An `Installed` row finds a live window | nothing tracked; `RUNTIME_NOT_ADOPTED` is reported |
| An `Installed` row finds a live windowless runtime | nothing tracked; the process is left alone and reported once |
| User asks to recover | `Crashed → Recovering → Active/Error` |

`Idle` is the state that keeps the model honest: the window is gone, but the
process, its profile and its singleton lock are not, so nothing was unloaded and
the runtime stays tracked. Only evidence that the process ended moves the row to
`Unloaded` or `Crashed`.

A runtime that NEXUS adopts after a genuine process restart is monitored by the
new process: binding a runtime starts the single worker that probes, launches and
scans, and a scan-dispatch failure is reported instead of dropped.

Each tracked runtime records `RuntimeOrigin::{Spawned, Adopted}`: `spawn()` sets
`Spawned`; `bind()` on a verified live owner sets `Adopted`. The 15 s startup
deadline applies only to `Spawned + Launching`. An adopted runtime with no
attributed window is `Idle`, never `Launching`, so a live browser NEXUS did not
start is not failed for lacking a window; a later window moves it to `Active`.

Startup reconciliation is bounded, not automatic retrying. It adopts only a
uniquely verified owner, never spawns, and cancels its retry as soon as a
tracked runtime or an in-flight probe exists. The retry is excluded from the
15 s deadline logic: it is a probe of a persisted row, not a launch. The exact
transient Chrome two-main condition was not reproduced deterministically; the
retry policy, the no-adoption rule and real unique-owner adoption are tested
separately. `Installed` is
the one state with no lifecycle claim to repair, so an external windowless
runtime is refused rather than tracked: tracking it would allocate a generation
that the table could never use once a window appeared.

### Worker and scan recovery

The monitor uses one worker thread for probes, launches and scans. A scan is
identified by a monotonic `scan_id`; only that id can clear the `in_flight`
slot, so a late result from a superseded dispatch cannot clear a newer scan. A
second scan request while one is in flight is ignored, so scans never overlap.

The host detects worker loss on three paths: a finished thread is joined and
detached (`reap_finished_worker`), a closed response channel releases the
in-flight scan (`drain_responses`), and a failed dispatch detaches the channels
(`send`). In every path `in_flight` is cleared, so the host cannot stay stuck.
The next monitor tick calls `ensure_worker`, which starts a replacement only
when no request channel exists. Worker recovery does not change a tracked
runtime's PID, profile, generation or token.

### Monitor failure episodes

Monitor-dispatch failures are reported once per application, title and failure
**episode**. The episode starts at 0 and is advanced by every completed scan that
includes the application (`confirm_monitor_success`). A repeated identical
failure inside one episode is suppressed; the same failure after a confirmed
recovery is reported again. Ordinary problems use episode 0 and are deduplicated
per application and title. The map is bounded by the tracked applications and is
cleared when a deleted application stops being tracked, so no unbounded history
is kept.

A clean shutdown removes Chromium's `SingletonLock`; an abrupt end leaves it in
place, and that difference distinguishes `Unloaded` from `Crashed` when the exit
status is unavailable (Brave's wrapper masks it with `|| true`). Accurate
"did the window close or did it die" is what keeps a crash from being recorded as
a routine unload.

A failed *attempt* on an `Idle` application (for example: the browser is alive
without an attributable window, so the launch refuses to duplicate it) reports the
problem and leaves the row `Idle`; the state machine has no `Idle → Error` edge
because that would assert something about a process NEXUS cannot see.

The browser is never terminated by NEXUS and never restarted automatically, so a
`Crashed`/`Error` row reflects reality until the user acts. Deleting an
application stops tracking but leaves both the browser and its profile alone.

## States

| State | Meaning |
|---|---|
| `Installed` | Recorded, never launched. The initial state. |
| `Launching` | A launch is in progress. |
| `Active` | Running and in use. |
| `Idle` | **Still running**, merely not in the foreground. |
| `Unloading` | An unload is in progress; nothing has been freed yet. |
| `Unloaded` | The page was destroyed to reclaim memory. Its state is gone. |
| `Crashed` | The application died unexpectedly. |
| `Recovering` | A crashed application is being brought back. |
| `Error` | The attempt failed. The only way out is a user-requested retry. |

`Unloaded` is deliberately **not** called "suspended". WebKitGTK 6 exposes no
API that suspends a live page while preserving it; the only lever measured was
`terminate_web_process()`, which destroyed the page and reclaimed 82 % of memory.
Restoring it requires a full reload and does not restore transient website state.
Any future UI text must say "unloaded" and must warn that the page will reload.

## Transitions

| From | To |
|---|---|
| Installed | Launching |
| Launching | Active, Error |
| Active | Idle, Crashed, Unloading |
| Idle | Active, Crashed, Unloading |
| Unloading | Unloaded, Error |
| Unloaded | Launching |
| Crashed | Recovering |
| Recovering | Active, Error |
| Error | Launching (explicit retry only) |

`Error` is not terminal. A failed launch may be retried by the user, and that
retry is an ordinary `Error → Launching` transition: validated, persisted and
ordered like any other. Nothing retries automatically — NEXUS never loops a
failing launch, and the failure cause stays in the event's `details`.

`AppState::check_transition` rejects anything else with
`NexusError::InvalidTransition { from, to }`, and a rejected transition writes no
event: the history and the derived state are unchanged.

Self-transitions are rejected. A caller that wants to re-assert the current state
must not do it through the lifecycle API.

## Persistence

`AppRegistry::commit_plan` runs in one transaction. It validates and writes every
step of an ordered plan, so a rejected step writes nothing. The one-step
wrapper is `AppRegistry::transition`:

1. read the current state from the newest event,
2. validate the next step (a plan validates every step against the one before),
3. insert each event (`previous_state`, `next_state`, `event_time`, `details`),
4. touch `applications.updated_at`.

The history is the source of truth. `DELETE` of an application removes its
history by cascade; there is no other way to lose it.

## Unloading and process exit

`Unloading` is not implemented as a user action in this phase; the only paths are
window closure (WebKit, which destroys the page) and an external browser process
exiting (Chromium, where a missing window alone is `Idle`). Closing NEXUS closes
every WebKit window, drops every WebKit runtime and terminates every web process.
External browser windows outlive NEXUS: the next run probes, adopts a live one and
monitors it. If the NEXUS process is killed instead, the last persisted state can
still say `Active`; the next NEXUS reads the evidence at startup and records the
end it can prove — `Unloading → Unloaded` for a clean exit, `Crashed` when the
lock's owner is verified dead, and nothing at all when the evidence is uncertain
— before reusing the same profile. If the start-up evidence is ambiguous (two
verified main processes), NEXUS retries 12 times at 500 ms with fresh evidence,
then reports the ambiguity and waits for an explicit open. It does not adopt from
ambiguity and does not fail the row.

## Not implemented

- No scheduler, timers or inactivity detection.
- No active-call detection (the API does not exist), so automatic unloading must
  default to "unknown activity ⇒ never unload".
- No restoration of transient page state — it cannot be preserved.
- No automatic retry after an error; only the user can trigger `Error → Launching`.
- No download manager or download UI. A WebKit download is saved to
  `<data>/downloads/<app-id>/` and reported in the window banner; it changes no
  lifecycle state, token or history row. Closing the window or NEXUS cancels the
  runtime's downloads. Permission requests are still denied by policy; Chromium
  follows its own settings.
- No close or focus action for an external Chromium window. `Idle` exists (the
  browser is alive without a window); focus changes are not observed, because the
  browser cannot report them without polling the X server.
