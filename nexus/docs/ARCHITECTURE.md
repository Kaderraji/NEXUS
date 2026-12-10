# Architecture

Phase 1 builds a modular Rust monolith: one process, one GLib main loop, one
SQLite file. No local server, no async runtime, no `unsafe`.

## Module responsibilities

| Module | Owns | Must not |
|---|---|---|
| `application` | XDG paths, logging init, database open, `AppContext`, theme | contain widget layout |
| `core::app_registry` | create/list/update/delete, transitions, history | know about GTK |
| `core::lifecycle` | state enum and transition table | touch the database |
| `core::events` | the persisted transition record | encode UI text |
| `core::window_manager` | one window per app, reuse, close tracking | read the database |
| `database::connection` | pragmas (foreign keys, WAL, busy timeout) | contain SQL statements for tables |
| `database::migrations` | versioned schema upgrades | be edited after release |
| `database::repositories` | prepared statements, row mapping | validate business rules |
| `models` | data types and input validation | perform I/O |
| `profiles` | profile paths, creation, inspection, `owner.json` | launch a browser engine |
| `webkit` | WebKitGTK session/view lifecycle, persistent storage, runtime events | write lifecycle rows, know about the dashboard |
| `chromium` | discovery, app-mode launch, `/proc` identity, X11 window attribution, runtime reconciliation | embed Chromium, write lifecycle rows, terminate a browser |
| `config` | path resolution, `settings.toml` | create browser profiles |
| `logging` | tracing subscriber | log secrets |
| `ui` | GTK widgets and callbacks | call SQL directly, build a second WebKit stack |
| `ui::launch` | the engine dispatch for Open (WebKit window vs external browser) | know browser details |

Two invariants keep this honest:

1. **UI → registry → repositories.** Widgets never see `rusqlite`.
2. **Validation before persistence.** `AppConfig::validate`/`normalized` run on
   create and update, and the schema repeats the engine constraint.

## Library and binary split

`src/lib.rs` exposes the modules and `src/main.rs` only maps the result to an
exit code. The reason is concrete: integration tests under `tests/` cannot
import a binary crate, and testing the database and lifecycle layers requires
the library target. `main.rs` stays four lines of glue.

## Ownership and the dashboard refresh hook

`AppContext` is shared with every window through `Rc`, so it must not own the
UI. It holds `dashboard: RefCell<Option<glib::WeakRef<adw::ApplicationWindow>>>`
and nothing stronger. The dashboard registers a `refresh` action on its own
window; `AppContext::refresh_dashboard()` upgrades the weak reference and
activates that action. Previously the context stored an `Rc<dyn Fn()>` that
captured the dashboard, which closed the cycle
`context → callback → dashboard → context`. The weak edge removes it, and a
dashboard that no longer exists is simply not refreshed.

The `window ↔ signal handler` edges remain (buttons capture `Rc<Dashboard>`).
That is the ordinary GTK pattern and is bounded: exactly one dashboard exists
per process, and it lives as long as the process does.

Borrow discipline matters in callbacks. A `RefMut` from `context.registry` must
be dropped before anything re-reads the registry — the dashboard reload does
exactly that. `match context.registry.borrow_mut().delete_app(id) { .. }` keeps
the guard alive for the whole `match`, including the arm that refreshes the
dashboard, and aborts with "RefCell already mutably borrowed". The delete
handler therefore binds the result first (`let deleted = ...; match deleted`).

Destructive confirmation uses `adw::AlertDialog` (callback-based `response`
signal); `adw::MessageDialog` is deprecated since libadwaita 1.6 and is no
longer used.

## Profile ownership

One application owns exactly one profile under
`~/.local/share/nexus/profiles/<profile-uuid>/`. Phase 2B.1 creates that
`0700` directory together with the application row, and writes `owner.json`
(`0600`) recording the application id, profile id and engine. An engine
subtree is created on first launch, never by application creation
(`webkit::ProfileStorage::prepare` for WebKit, `chromium::ChromiumProfile::prepare`
for Chromium), so an application that never ran an engine has no engine data.

`owner.json` exists so a directory can be identified as NEXUS-managed. Without
it, a mistaken `--user-data-dir` or a restored backup that happens to sit at the
expected path would be adopted and written into. `ProfileStore::inspect`
therefore distinguishes `Missing`, `Empty` (a crash between `mkdir` and the
owner write — adoptable), `Valid`, `Foreign` (non-empty, not ours) and
`Corrupt`; only `Missing`, `Empty` and an identical `Valid` may be created into.

Ownership is enforced by the database, not only by the registry: schema version 2
adds the foreign key, and version 3 adds a unique index on
`applications(profile_id)`, so two applications cannot share a profile even when
the insert bypasses `AppRegistry`. Profile data is never deleted implicitly.
Deleting an application removes its rows and lifecycle history but leaves the
profile row and directory; the foreign key additionally blocks deleting a
profile that an application still references. An engine change allocates a **new** profile and
leaves the old one on disk, because a WebKit `NetworkSession` directory is not a
Chromium `--user-data-dir` and no data can be carried across.

## WebKit runtime

The engine adapter is `src/webkit.rs`; the window glue is `src/ui/app_window.rs`.
There is no engine trait. A trait was rejected on purpose: the two engines have
different capabilities (an embedded view versus an external window NEXUS can only
observe), and the Chromium adapter was written against what Chromium actually
does rather than a lowest common denominator invented in advance. The shared
surface is the lifecycle table, not an interface.

```text
application (UUID)
  └─ profile (UUID) ── <profiles>/<uuid>/
                          ├─ owner.json             (Phase 2B.1)
                          └─ webkit/
                               ├─ data/            localStorage, IndexedDB, …
                               ├─ cache/           network cache
                               └─ cookies.sqlite   persistent cookie jar

WebRuntime
  ├─ NetworkSession ── WebsiteDataManager ── the directories above
  └─ WebView ───────── one WebKitWebProcess
```

Every application gets its **own** `NetworkSession` and `WebView`; nothing is
shared, so cookie jars, `localStorage`, IndexedDB and service-worker
registrations cannot cross an application boundary. `ProfileStorage::open_session`
configures the data and cache directories, `is_ephemeral(false)`, and calls
`CookieManager::set_persistent_storage(…, Sqlite)`. The last call is not optional:
a non-ephemeral session alone kept cookies in memory and lost them on restart
(Phase 2A finding, reproduced and fixed here).

`BrowserEngine::Auto` is resolved to WebKit at launch without rewriting the
stored preference. A Chromium application is launched externally and never opens
a WebKit session, and a WebKit application never gets a `--user-data-dir`; the
engine directories are disjoint. A missing or half-created profile root is
recreated empty; a foreign, corrupt or reassigned root is an error and is left
untouched. There is no ephemeral fallback.

### Events and lifecycle

`WebRuntime` reports `WebEvent`s on the main context; `ui::app_window` decides
what each means for `lifecycle_events`. Active is reached only when the main
frame finishes an `http`/`https` load — the internal `about:blank` load every new
view performs is ignored. A main-frame failure during launch records `Error` and
shows a Retry page. A web-process termination records `Crashed` (or `Error` if
the first load never finished) and shows a Recover page. Recovery **rebuilds**
the session and view; the old process is terminated and a generation counter
discards any callback queued by the replaced view. Retry re-reads the application
row, so an edited URL is used without reopening the window. Window close records
`Unloading → Unloaded` (or `Error` when closed before the first load) and drops
the runtime.

`WebRuntime` never writes lifecycle rows and `app_window` never calls SQL; it
goes through `AppRegistry`. This keeps the engine replaceable and the state
machine the single source of truth.

## Chromium runtime (external)

Chromium cannot be embedded in a GTK widget, so NEXUS launches the installed
browser as an external process and observes it. `src/chromium/mod.rs` owns a
`ChromiumHost` per process; `src/ui/launch.rs` sends Open to it instead of
opening a NEXUS window.

```text
application (UUID)
  └─ profile (UUID) ── <profiles>/<uuid>/chromium/
                          ├─ browser.json         brand, executable, version (0600)
                          └─ Default/…            Chromium's own profile files

external process tree
  └─ chrome|brave --user-data-dir=<…>/chromium --app=<url> …   ← the marker
        └─ X11 window  (_NET_WM_PID = main pid, WM_CLASS, type NORMAL)
```

The child PID from `spawn()` is not the runtime: Brave's wrapper is a bash script
that stays alive, and Chrome's wrapper may exit early. Identity is the exact
`--user-data-dir` value in the raw `/proc/<pid>/cmdline`, the executable behind
`/proc/<pid>/exe`, and the process start time (PID-reuse defence); zygotes,
renderers and crashpad are excluded by `--type=` and by the executable name.

Windows are attributed with `xwininfo`/`xprop` subprocesses rather than Xlib.
The reason is failure containment: Xlib's error handler is process-global, so a
window vanishing between two queries would deliver `BadWindow` to the default
handler and kill NEXUS. A helper process can fail harmlessly. The cost is a
runtime dependency on `x11-utils`, documented as such.

The runtime is reconciled on the main context from worker events: `Launching`
until a window is attributed, `Active` only then, `Idle` when the window is gone
but the browser process is not, `Unloaded` only when the browser ended cleanly,
`Crashed` for an abrupt end, `Error` when no window appears before the deadline.
An `Idle` runtime stays tracked, so the browser's later exit is still classified;
the process, its profile and its singleton lock are never touched. There is no
automatic retry and no termination path at all.

## Threading

Everything runs on the GLib main context. `Rc`/`RefCell` are safe because there
is exactly one thread touching them; no GTK or WebKit object is sent anywhere.
GTK also *rejects* use from another thread, which is why the graphical test
harness (`tests/webkit_graphical.rs`, `harness = false`) initialises GTK on the
process main thread and runs its tests sequentially there instead of using
libtest's per-test worker threads.

One background thread exists: the Chromium worker (`nexus-chromium`) performs
discovery, `spawn`, `/proc` reads and X11 queries. It communicates with the main
context only through mpsc channels carrying plain data (`Scan`, `Launched`,
observations, errors), and the main context drains them on a 250 ms timer that
also requests a scan about once a second while a runtime is tracked. No widget,
`RefCell` guard, `WebRuntime` or Chromium handle crosses the boundary.

## Errors

`NexusError` is the single error type (`database`, `io`, `config`, validation,
invalid transition, not found, data integrity, profile). Layers propagate with
`?`; the UI reports user-facing failures in-place (dialog error label, status
page) and logs the rest with `tracing::error!`. Startup failures abort with a
non-zero exit code instead of continuing with a half-initialised database. Runtime
failures never delete profile data: the profile is retained and recovery opens it
again. Logged URLs are reduced to their origin so query strings cannot leak
tokens into the log file.

## Deliberate omissions

No embedded Chromium, no window-close or focus action for external browsers, no
scheduler, no automatic unloading, no memory-pressure policy, no
permission-management UI for Chromium (its own settings apply), no download
support, and no profile deletion/backup/migration. Popups, downloads and
file-chooser requests are refused by policy in WebKit; permission requests are
denied by default there. Those are explicit limitations, not features that
silently do nothing.

## Database choice

`rusqlite` links the system SQLite 3.46.1 because the development files are
present (`pkg-config --modversion sqlite3` succeeds). Bundling would add ~1 MB of
C to compile for no portability gain on the target platform.
