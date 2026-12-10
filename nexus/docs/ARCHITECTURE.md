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
| `config` | path resolution, `settings.toml` | create browser profiles |
| `logging` | tracing subscriber | log secrets |
| `ui` | GTK widgets and callbacks | call SQL directly |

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

## Threading

Everything runs on the GLib main context. `Rc`/`RefCell` are safe because there
is exactly one thread touching them; no GTK object is sent anywhere. If Phase 2
adds background work, it must return plain data and marshal results back to the
main context — never move a widget or a `RefCell` guard across threads.

## Errors

`NexusError` is the single error type (`database`, `io`, `config`, validation,
invalid transition, not found, data integrity). Layers propagate with `?`; the
UI reports user-facing failures in-place (dialog error label, status page) and
logs the rest with `tracing::error!`. Startup failures abort with a non-zero exit
code instead of continuing with a half-initialised database.

## Deliberate omissions

No engine adapter, no `webkit6` dependency, no process launching, no scheduler,
no resource monitor, no compatibility detection. These are Phase 2+ and the code
contains no placeholders that pretend otherwise.

## Database choice

`rusqlite` links the system SQLite 3.46.1 because the development files are
present (`pkg-config --modversion sqlite3` succeeds). Bundling would add ~1 MB of
C to compile for no portability gain on the target platform.
