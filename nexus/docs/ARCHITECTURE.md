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
| `database::connection` | pragmas (foreign keys, WAL, busy timeout), schema acceptance | contain SQL statements for tables |
| `database::migrations` | versioned schema upgrades, downgrade guard | be edited after release |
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

## Startup and single-instance ownership

`src/application.rs` starts in this order:

1. Resolve XDG paths, load `settings.toml`, install logging.
2. Initialise GTK/libadwaita (`adw::init`).
3. Build the `adw::Application` and call `register()`.
4. Check `is_remote()`. A remote process forwards activation through `run()`
   and exits; it does not build `AppContext`.
5. Acquire the database ownership lock: `InstanceLock::acquire(data_dir)`
   (`src/core/instance_lock.rs`).
6. Run the startup test gate.
7. Only the process that holds the lock builds `AppContext` (which opens the
   database and reconciles persisted applications), applies the theme, connects
   `activate`/`shutdown` and calls `run()`.

The database open fails closed: `database::connection::open` reads
`PRAGMA user_version` and refuses a database newer than this build supports
before any pragma with a side effect, any migration and any lifecycle write. A
refused database is left unchanged and the process exits with the reason on
stderr (M10.1). `docs/DATABASE.md` has the version table.

Steps 3–4 are the session-bus single-instance gate: the name is held for the
primary's lifetime and released on exit, so a later process can become primary.
A secondary that is remote forwards activation and exits.

Step 5 closes the cross-session gap. The GApplication name only serialises
processes on one D-Bus session; two sessions (for example two
`dbus-run-session` environments) can each own the name while pointing at the
same XDG data directory. `nexus.owner.lock` in the canonical data directory is
locked with `std::fs::File::try_lock` and held through one open descriptor for
the whole process life. It is acquired before the startup barrier and before
`AppContext::build_with_ownership` (the lock-taking constructor is private; the
public `AppContext::build` also acquires). Contention is checked and
fail-closed: the process logs that it will not manage runtimes and exits with
`SUCCESS` before opening the database. Permission or I/O failures remain
ordinary startup errors. The file is never deleted and never reclaimed by PID
or timestamp; the operating system releases the lock on normal exit, on a
crash and on `SIGKILL`, and a stale file is harmless. The data directory is
canonicalised first, so a symlinked `XDG_DATA_HOME`, a relative path or a
symlinked parent resolves to the same lock file.

A second context for the same domain in one process shares the already-held
claim through a static `Weak` registry instead of opening a second descriptor.
Ownership is process-held by design; the in-process restart fixtures rely on
this and production has one context.

The ownership guarantee covers a local filesystem and a data directory that
another process does not modify. Network filesystems are not supported. Deleting
or replacing `nexus.owner.lock` while NEXUS runs is outside the trust boundary:
the lock is attached to the file inode, so a same-user process that does this
could create a second domain. NEXUS never deletes or renames the file, and no
path alias or D-Bus session can bypass the check.

`AppContext::build` also calls `ChromiumHost::reconcile`; this is safe because a
secondary process never reaches it and a process that loses the lock exits
before it.

The two-process regression
(`a_second_nexus_process_cannot_own_the_primary_runtime` in
`tests/chromium_graphical.rs`) starts two real `nexus` binaries against one
database and one private D-Bus session. Three M8.2 regressions
(`a_separate_dbus_session_cannot_own_the_same_database`,
`a_database_owner_crash_releases_the_lock_and_a_race_has_one_winner`,
`a_symlinked_data_path_cannot_bypass_database_ownership`) use separate private
D-Bus sessions. They prove that a cross-session loser opens no database, writes
no row, starts no worker and creates no duplicate browser; that `SIGKILL`
releases the claim; that a race has exactly one winner; and that a symlinked data
path cannot bypass the owner.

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

`WebRuntime` reports `WebEvent`s on the main context; `ui::app_window` presents
them to the pure coordinator, which decides what they mean for
`lifecycle_events`. Active is reached only when the main frame finishes an
`http`/`https` load — the internal `about:blank` load every new view performs is
ignored. A main-frame failure during launch records `Error` and shows a Retry
page. A main-frame failure while `Active` records nothing: the live view stays
visible and a Reload banner navigates the same runtime back to the registered
address. A web-process termination records `Crashed` (or `Error` if the first
load never finished) and shows a Recover page. Recovery **rebuilds** the session
and view; the old process is terminated and a generation counter discards any
callback queued by the replaced view. Retry re-reads the application row, so an
edited URL is used without reopening the window. Window close records
`Unloading → Unloaded` (or `Error` when closed before the first load) and drops
the runtime.

`WebRuntime` never writes lifecycle rows and `app_window` never calls SQL; it
presents evidence to the coordinator and commits through
`AppRegistry::commit_plan`. This keeps the engine replaceable and the state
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
termination path at all.

### Spawned versus adopted runtimes

Every tracked runtime records `RuntimeOrigin::{Spawned, Adopted}`. `spawn()`
sets `Spawned`; `bind()` sets `Adopted` from a verified live owner. The 15 s
startup deadline applies only to `Spawned + Launching`. An adopted runtime with
no attributed window is `Idle`, never `Launching`, so a live browser that NEXUS
did not start is not failed merely because it has no window. A later attributed
window moves `Idle → Active`; a verified dead process still produces the normal
`Crashed` or `Unloaded` end evidence, and uncertain evidence produces nothing.

### Startup reconciliation

`reconcile()` at startup adopts a uniquely verified owner and never spawns. When
`owner::inspect` returns `Uncertain { MultipleCandidates }` (Chrome briefly
exposes a second main process), no adoption, spawn or token allocation happens.
The ambiguity is retried on the main context: 12 attempts, 500 ms apart, with a
fresh `/proc` enumeration, X11 evidence and singleton-lock read on every
attempt. A tracked runtime, an in-flight probe, a user `open()`, deletion or host
destruction cancels the retry; the callback holds only a `Weak` handle and
`Drop` removes the GLib source. After the twelfth attempt, NEXUS reports the
ambiguity and waits for the user to open the application. A second
reconciliation cannot replace a tracked or probing runtime, so it cannot
allocate a second generation.

Each retry is a synchronous probe on the main context, the same shape as the
original startup pass; the total startup delay is bounded by the attempt budget
plus probe time. The exact transient Chrome two-main condition was not
reproduced deterministically; the retry policy, the no-adoption rule and real
unique-owner adoption are covered by tests instead.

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

## WebKit downloads

A download belongs to the runtime that started it, and to no lifecycle row. The
`download-started` signal keeps the `Download` object; `decide-destination`
supplies the server's suggested name, which is treated as untrusted text:

1. Keep only the last `/` or `\` component, replace control and
   Windows-invalid characters with `_`, trim whitespace and dots, cut to 180
   UTF-8 bytes but keep a short extension. An unusable name becomes `download`.
2. Create the application directory `<data>/downloads/<app-id>/` with mode
   `0700`. A symlink in its place is refused; the capability never writes
   through it.
3. Reserve `<name>.part` with `create_new` and give that path to WebKit. A name
   that is already taken, or whose final file exists, moves to `name (1)`, then
   `name (2)` and so on.
4. On `finished`, compare the saved size with the declared `Content-Length` (a
   truncated connection still reports `finished`). Publish with an exclusive
   hard link, which refuses to replace an existing file, then remove `.part`.
   On failure or cancellation, remove `.part`.

Dropping the runtime cancels its downloads, which is what both a window close
and a NEXUS shutdown do. A callback after that point sees a closed tracker and
writes nothing. The result is reported through `WebEvent::DownloadSaved` or
`DownloadFailed` and shown in the window banner; the coordinator is never
called. Chromium is unchanged.

Limits: publication needs a filesystem with hard links (tested on ext4/tmpfs);
a response without `Content-Length` cannot be checked for completeness; a crash
can leave a `.part` file, which is never published or presented as a download.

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
manager, history, resume or automatic opening, and no profile
deletion/backup/migration. Popups and file-chooser requests are refused by
policy in WebKit; permission requests are denied by default there. WebKit
downloads are limited to the flow below. Those are explicit limitations, not
features that silently do nothing.

## Database choice

`rusqlite` links the system SQLite 3.46.1 because the development files are
present (`pkg-config --modversion sqlite3` succeeds). Bundling would add ~1 MB of
C to compile for no portability gain on the target platform.
