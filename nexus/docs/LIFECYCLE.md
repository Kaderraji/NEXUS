# Lifecycle

Phase 1 implements the **domain model** only. No engine runs, so no transition is
triggered automatically; the table is exercised by tests and stored in
`lifecycle_events` when the application calls the registry.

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
| `Error` | Terminal failure for this attempt. |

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
| Error | — (terminal) |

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

## Not implemented

- No scheduler, timers or inactivity detection.
- No active-call detection (the API does not exist), so automatic unloading must
  default to "unknown activity ⇒ never unload".
- No restoration of transient page state — it cannot be preserved.
