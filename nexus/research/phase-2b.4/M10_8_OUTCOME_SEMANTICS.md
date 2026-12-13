# NEXUS M10.8 — Download Outcome Semantics

Date: 2026-12-13
Companion to `M10_8_EXECUTION_REPORT.md`.

## 1. Navigation interruption is not a load failure

WebKit reports two different things with the same shape. A `web-process` load
failure is sent to `connect_load_failed`, and that signal carries a domain, a
code and a message.

- **A genuine failure** means the page could not be loaded: no answer, a broken
  response, a refused connection. The application has no page and the launch did
  not work.
- **An interruption** means the navigation was stopped on purpose. One cause is
  the download policy: NEXUS turns a non-displayable top-level response into a
  download with `decision.download()`, and WebKit then stops the navigation and
  reports `Frame load interrupted`.

Both arrive through the same handler, and before M10.8 both became
`Observation::LoadFailed` and `Error`. The message text alone cannot separate
them, because the text is produced by WebKit and is not a contract. M10.8 uses a
fact this runtime owns instead.

## 2. How a download is tied to an application and a runtime

There is no new identifier and no lookup table. The tie comes from where the code
lives:

1. Each application window owns one `WebRuntime`, and each `WebRuntime` builds one
   `WebView` with `build_view`.
2. The response-policy handler, the download tracker and the load-failure handler
   are all created inside that one `build_view` call. The policy handler sets a
   per-view `Cell<bool>` in the same statement that starts the download.
3. Every `WebEvent` leaves the view through the runtime's own callback, which
   carries the `RuntimeToken { app_id, generation }`. The window adapter runs an
   event only when `callback_is_current` accepts that token. `Coordinator::observe`
   checks it again and refuses a retired or replaced runtime with
   `StaleRuntimeToken`.
4. The download tracker writes only to the download directory of the application
   that owns the view, and `DownloadSaved` / `DownloadFailed` are emitted on that
   same callback.

So a download cannot be attributed to a different application, and an event from
an old runtime cannot reach a new one.

## 3. Classification rules

| Signal | Classified as |
|---|---|
| Load failure with the per-view download flag set | expected interruption; **no** observation, **no** banner |
| Load failure without the flag | `Observation::LoadFailed`; state `Error`, reason `the page failed to load` |
| `DownloadSaved` (the file was published at its final name) | `Observation::DownloadOutcome { saved: true }` |
| `DownloadFailed` (transfer error, incomplete response, publication error) | `Observation::DownloadOutcome { saved: false }` |
| Window close or orderly shutdown during a transfer | the runtime ends first; no download outcome is emitted; state `Error`, reason `the window closed before the launch completed` |

The flag is consumed by the first load failure (`replace(false)`), so it cannot
affect a later navigation on the same view.

`DownloadSaved` is emitted only after the file is complete and published under its
final name. A download that started is therefore never treated as a success; only
a published file is.

## 4. What the decision table does with the outcome

| State when the outcome arrives | `saved: true` | `saved: false` |
|---|---|---|
| `Launching` / `Recovering` | `Active`, reason `the launch saved a download` | `Error`, reason `the launch download failed` |
| `Active` | no change | no change |
| `Idle` | no change | no change |
| `Installed`, `Error`, `Unloaded`, `Unloading` | no change | no change |

The table does the work; the adapter has no special case for a running runtime.
This is why a download started from a loaded page keeps the page's state and only
changes the banner, exactly as in M9 and M10.6.

## 5. Stale events

Two independent checks already exist and both cover the new observation:

1. The window callback runs only for the current `(app_id, generation)` pair.
2. `Coordinator::observe` refuses a token that `accept_for` retired.

`accept_for` retires the token when a plan is terminal. A launch that ends in
`Error` or `Active` therefore retires the token of the runtime that produced it,
and a late `DownloadOutcome` from that runtime is dropped. Test 6 proves this with
a real second launch: generation 1 sends `DownloadOutcome { saved: false }` after
generation 2 started, `observe` returns `Err(StaleRuntimeToken)`, and both the
state and the history are unchanged.

## 6. Dashboard states users should expect

| Situation | Dashboard | Window |
|---|---|---|
| Start address returns a file, the file is saved | `Active` | banner `Saved <name> to <directory>` |
| Start address cannot be reached | `Error` | banner `The page could not be loaded` |
| Start address returns a file, the transfer fails | `Error` | banner `Download failed: <reason>` |
| Start address returns a file, the window is closed during the transfer | `Error` | window gone |
| Ordinary page | `Active` | the page |
| Web process crash | `Error` (unchanged) | banner with the crash reason |

The dashboard has one record per application and shows its lifecycle state; there
is no second error source to drift from it.

## 7. Known limitations

1. A cancelled direct download shows `Error`, with the reason `the window closed
   before the launch completed`. That is the existing rule for any launch that lost
   its window before a page appeared. Distinguishing "cancelled download" from
   "closed during launch" would need a new state or a post-close observation, both
   of which are outside this phase.
2. The interruption flag covers downloads this runtime starts from the response
   policy. A download WebKit starts by itself from a link inside a loaded page
   leaves the flag clear, but the application is `Active` then and the table
   records nothing for a load failure in that state.
3. A download that fails after a page has loaded is a banner fact only, not a
   lifecycle fact. Unchanged from M9/M10.6.
4. The downloaded file is reported with its directory in the banner, so the user
   sees where it went. The dashboard state says nothing about the file; the file
   is on disk and in the banner only.
