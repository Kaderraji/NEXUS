# Lifecycle

The domain model is the single source of truth and is stored in
`lifecycle_events`. Two runtimes drive it: the embedded WebKitGTK view (Phase
2B.2) and an external Chrome/Brave window (Phase 2B.3). For WebKit, a finished
main-frame load makes an application Active and a web-process failure makes it
Crashed. For Chromium, `spawn()` means nothing — only an attributed window makes
an application Active. No transition is ever written outside `AppRegistry`.

## Runtime mapping

| Runtime observation | Transition |
|---|---|
| Window opens on a fresh/unloaded/errored app | `→ Launching` |
| Window opens while the row says Active/Idle (previous process) | `→ Crashed → Recovering` (the old runtime is gone) |
| Main `http`/`https` frame finished loading | `Launching/Recovering → Active` |
| Main-frame load failed during launch/recovery | `Launching/Recovering → Error` |
| Web process crashed or hit its memory limit | `Active/Idle → Crashed`; `Launching/Recovering → Error` |
| User clicks Recover | `Crashed → Recovering → Active` (session and view rebuilt) |
| User clicks Retry after an error | `Error → Launching` (URL re-read from the database) |
| Window closed while Active/Idle | `Unloading → Unloaded` |
| Window closed before the first load finished | `Launching → Error` |

The internal `about:blank` load of a new view does not count as "finished": only
an `http`/`https` main-frame load moves an application to Active. No signal is
interpreted after its runtime has been replaced (a generation counter drops it),
so a stale callback cannot corrupt the state of the new view.

## External Chromium runtime

| Observation | Transition |
|---|---|
| Open on Installed/Unloaded/Error | `→ Launching` |
| Open on Crashed | `→ Recovering` |
| Open while the row says Active (no runtime in this process) | `→ Crashed → Recovering` |
| Open while the row says Idle (no runtime in this process) | nothing recorded; the launch reconciles the process first |
| A window is attributed to the verified browser process | `Launching/Recovering/Idle → Active` |
| Browser exits before a window appears | `Launching/Recovering → Error` |
| No attributable window within 15 s | `Launching/Recovering → Error` (process left running) |
| Window gone, browser main process still alive | `Active → Idle` (runtime still tracked, same PID and profile) |
| A window is attributed again while idle | `Idle → Active` |
| Browser shuts down cleanly after the window is gone | `Idle → Unloading → Unloaded` |
| Browser ends abruptly after the window is gone | `Idle → Crashed` |
| Window gone and browser gone in the same scan | `Active → Unloading → Unloaded` or `Active → Crashed` |
| User asks to recover | `Crashed → Recovering → Active/Error` |

`Idle` is the state that keeps the model honest: the window is gone, but the
process, its profile and its singleton lock are not, so nothing was unloaded and
the runtime stays tracked. Only evidence that the process ended moves the row to
`Unloaded` or `Crashed`.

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

`AppRegistry::transition` runs in one transaction:

1. read the current state from the newest event,
2. validate the transition,
3. insert the event (`previous_state`, `next_state`, `event_time`, `details`),
4. touch `applications.updated_at`.

The history is the source of truth. `DELETE` of an application removes its
history by cascade; there is no other way to lose it.

## Unloading and process exit

`Unloading` is not implemented as a user action in this phase; the only paths are
window closure (WebKit, which destroys the page) and an external browser process
exiting (Chromium, where a missing window alone is `Idle`). Closing NEXUS closes
every WebKit window, drops every WebKit runtime and terminates every web process.
External browser windows outlive NEXUS: the next run adopts them. If the NEXUS
process is killed instead, the last persisted state can still say `Active`; the
next open detects that no runtime exists and records `Crashed → Recovering`
before reusing the same profile.

## Not implemented

- No scheduler, timers or inactivity detection.
- No active-call detection (the API does not exist), so automatic unloading must
  default to "unknown activity ⇒ never unload".
- No restoration of transient page state — it cannot be preserved.
- No automatic retry after an error; only the user can trigger `Error → Launching`.
- No close or focus action for an external Chromium window, and no `Idle` for it:
  the browser window cannot report focus changes to NEXUS without polling the X
  server.
