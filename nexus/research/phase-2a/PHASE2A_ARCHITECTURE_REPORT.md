# NEXUS Phase 2A — Browser Runtime Architecture and Integration Feasibility

**Phase:** 2A (investigation and architecture) — no implementation
**Branch:** `feat/phase-1-foundation` (unchanged)
**Date:** 2026-12-10
**Verdict:** see §12.

This report designs the runtime layer that Phase 2B will implement. All API
claims below were checked against the machine that will run NEXUS; the commands
are listed in §12.6. Anything that could not be verified is marked
**UNVERIFIED** and collected in §11.

---

## 1. Executive summary

NEXUS can host both engines, but not symmetrically, and the difference is larger
than "embedded vs external window".

**WebKitGTK 6 (2.52.6, `webkit6` 0.6.1)** is fully viable as an embedded runtime.
`WebKitNetworkSession` is the isolation unit and it works: a cookie written into
session A was invisible to session B, and — after configuring the cookie
manager's persistent storage — survived a full process restart while still
staying invisible to B. That second half is the important correction:
**a persistent `NetworkSession` alone does not persist cookies.** Without
`CookieManager::set_persistent_storage`, the probe lost every cookie at exit and
the profile directory contained only `storage/salt` and `mediakeys/`. Any
Phase 2B implementation that skips this call silently logs the user out of
every application on every restart.

**Chromium-family (Chrome 158.0.8127.107, Brave 158.1.100.62)** is viable as an
external runtime with a concrete identity model that Phase 0.5 did not have.
Two disposable app-mode launches, each with its own `--user-data-dir`, produced:

```
WM_CLASS = "google-chrome (/tmp/nexus-2a/p3)", "nexus-probe"
_NET_WM_PID = 1043585  →  /opt/google/chrome/chrome --app=… --user-data-dir=/tmp/nexus-2a/p3 …
```

Brave behaves identically with `"brave-browser (<profile dir>)"`,
`"Brave-browser"`. So a window can be tied to a NEXUS application through the
profile path *without* `--class` and without a debugging port. The same probe
confirmed the Phase 0.5 process-tracking rule: 14–17 processes carry the
`--user-data-dir` marker, and the launched `/usr/bin/google-chrome` is a wrapper
whose child, not itself, is the browser. Killing the browser removed the window,
and relaunching the same profile worked despite a stale `SingletonLock`.

**What this means architecturally.** The engine abstraction should be a thin
adapter boundary over two runtimes that share almost nothing: one produces a GTK
widget inside the NEXUS process, the other produces a foreign process and a
foreign window that NEXUS can only observe. Modelling that as one fat trait with
default methods would produce a fiction. The design below therefore splits

- **domain types** (engine-free, GTK-free): `EngineKind`, `EngineCapabilities`,
  `EngineProbe`, `RuntimeStatus`, `ProcessIdentity`, `EngineError`;
- **an adapter trait** that is allowed to hand back a `gtk::Widget`;
- **engine-local code** where every `webkit6` type stays inside one module.

Six findings should change what Phase 2B builds, compared with the Phase 1 plan:

1. **Cookie persistence is opt-in** (verified). `set_persistent_storage` must be
   called per session, or logins do not survive a restart. This is a correctness
   requirement, not an optimisation.
2. **`set_memory_pressure_settings` is process-global**, not per session: the C
   signature is `webkit_network_session_set_memory_pressure_settings(WebKitMemoryPressureSettings *)`,
   with no session argument, and the binding exposes it as an associated
   function. Per-application pressure tuning is therefore impossible; the
   Phase 0.5 hope of tuning memory per app is closed.
3. **A Chromium window is identifiable on X11/XWayland** through `_NET_WM_PID`
   plus the profile path in `WM_CLASS`, but **not** through any supported
   Wayland API. Running the fallback under XWayland (`--ozone-platform=x11`) is
   a deliberate, documented trade-off, not a detail.
4. **The 1:1 app↔profile model in Phase 1 is right, but the schema is not
   ready**: `applications.profile_id` has no foreign key, there is no
   `profiles.app_id`, and profile rows are never deleted. Engine data on disk
   makes those three facts load-bearing (§6).
5. **The lifecycle table needs one new edge**, `Error → Launching`, or a failed
   launch can only be retried by deleting the application. Everything else maps
   without new states (§7).
6. **No suspension API exists**; `Idle` may only mean "still running, not in the
   foreground", and `Unloaded` remains destructive for both engines.

No production code, dependency, schema or migration was touched. The report is
the only artifact; two disposable probes were built under `/tmp` (§12.6).

---

## 2. Existing architecture assessment

### 2.1 What Phase 1 actually provides

| Layer | File | What Phase 2A can rely on |
|---|---|---|
| Bootstrap | `src/application.rs` | One `adw::Application`, one GLib main context, `AppContext` shared by `Rc`, shutdown hook `connect_shutdown` |
| Domain state | `src/core/lifecycle.rs` | `AppState` (9 states), `allowed_next()` table, `check_transition()` |
| Registry | `src/core/app_registry.rs` | `create_app` writes profile + app + preferences in one transaction; `transition()` validates then appends an event |
| Persistence | `src/database/repositories.rs`, `data/migrations/001_initial.sql` | prepared statements, `PRAGMA user_version` migrations, WAL, foreign keys |
| Windows | `src/core/window_manager.rs` | one `adw::ApplicationWindow` per app, reuse on second open, removal on close |
| Paths | `src/config/settings.rs` | `profiles_dir()` already exists and is created by `Paths::ensure()` |
| UI | `src/ui/*` | dashboard, add dialog, placeholder app window, settings |

The invariants worth preserving: **UI → registry → repositories** (no SQL in
widgets), **validation before persistence**, and **everything on the GLib main
context** with no async runtime.

### 2.2 The specific gaps Phase 2B must fill

| Gap | Location | Consequence today |
|---|---|---|
| `BrowserEngine::Auto` has no meaning | `src/models/app.rs` | "Automatic (not decided)" is stored and displayed; nothing resolves it |
| Profile is metadata only | `src/models/profile.rs`, `AppRegistry::create_app` | no directory is created; `storage_path` is a prediction |
| No engine abstraction | `docs/ARCHITECTURE.md` "Deliberate omissions" | the placeholder window is the only runtime |
| `AppState` never changes after creation | no caller of `AppRegistry::transition` outside tests | state is a record, not an observation |
| `WindowManager` owns the window only | `src/core/window_manager.rs` | nothing owns a process, a view or a session |
| `NexusError` has no engine variant | `src/error.rs` | engine failures would have to be stringly-typed `Config` errors |
| `applications.profile_id` has no FK | `001_initial.sql` | an application can reference a profile that does not exist |

### 2.3 What must **not** change

- The event-log-as-truth model. Engine state transitions are appended, never
  stored as a column.
- The transaction in `create_app`. A profile row and its directory must be
  created together with the application, or not at all.
- The single-threaded ownership model. Both engines fit it: WebKit is
  main-context-bound by contract, and Chromium is observed through a
  `glib::timeout_add_seconds` poll of `/proc`, which is cheap enough to run on
  the main thread at 1–2 s intervals.
- The window-per-application UI. An external runtime does not get a NEXUS
  window, and must not be faked with one.

---

## 3. Engine abstraction proposal

### 3.1 Shape

Three layers, deliberately separated by what they are allowed to mention.

```
┌──────────────────────────────────────────────────────────────────────┐
│ core::engine  — no gtk, no webkit                                     │
│   EngineKind, EngineProbe, EngineCapabilities, EngineError,           │
│   RuntimeStatus, RuntimeHandle, ProcessIdentity, CloseMode            │
├──────────────────────────────────────────────────────────────────────┤
│ engine::adapter — may mention gtk::Widget; must not mention webkit6   │
│   trait EngineAdapter { kind, probe, capabilities, profile_layout,    │
│                         open(OpenRequest) -> Box<dyn Runtime> }       │
│   trait Runtime { handle, status, widget, reload, terminate_page,      │
│                   navigate, close }                                   │
│   trait RuntimeEvents { on_loaded, on_load_failed, on_crashed,        │
│                         on_terminated_by_request, on_exited,          │
│                         on_permission_requested, on_new_window }       │
├──────────────────────────────────────────────────────────────────────┤
│ engine::webkit    — the only file allowed to `use webkit6::*`          │
│ engine::chromium  — the only file allowed to build browser argv        │
└──────────────────────────────────────────────────────────────────────┘
```

The `gtk::Widget` in `Runtime::widget()` is the one UI type that crosses the
boundary. That is a decision, not an oversight: the product is a GTK
application, and the alternative — returning `Box<dyn Any>` and downcasting in
the UI — hides the same dependency behind worse code. Everything engine-specific
(`WebView`, `NetworkSession`, `CookieManager`) stays inside `engine::webkit`.

### 3.2 Domain types

```rust
pub enum EngineKind { WebKit, Chromium }

pub struct EngineProbe {
    pub kind: EngineKind,
    pub available: bool,
    pub version: Option<String>,     // "2.52.6" or "158.0.8127.107"
    pub executable: Option<PathBuf>, // None for the in-process engine
}

pub struct EngineCapabilities {
    pub embedded_view: bool,        // can render inside a GTK window
    pub external_process: bool,     // owns a process outside NEXUS
    pub per_app_profile: bool,
    pub process_identity: bool,     // can NEXUS observe liveness directly?
    pub terminate_page: bool,       // destructive unload supported
    pub crash_signal: bool,         // engine reports its own crash
    pub permission_host: bool,      // needs/accepts a host permission prompt
    pub downloads: bool,
    pub notifications: bool,
    pub drm: bool,
}

pub enum RuntimeOp { Reload, TerminatePage, Navigate, OpenDownload, EnterFullscreen }

impl EngineCapabilities {
    pub fn supports(&self, op: RuntimeOp) -> bool { /* table, not defaults */ }
}

pub enum RuntimeStatus {
    Starting,
    Running,
    PageTerminated,   // process alive, page destroyed (WebKit only)
    Exited { code: Option<i32>, signal: Option<i32> },
    Crashed { reason: CrashReason },
}

pub struct RuntimeHandle {
    pub app_id: Uuid,
    pub engine: EngineKind,
    pub profile_id: Uuid,
    pub pid: Option<u32>,      // browser process for Chromium; unused for WebKit
    pub started_at: String,
}

/// Absolute profile path; the only accepted process identity for Chromium.
pub struct ProfileMarker(PathBuf);

pub struct ProcessIdentity {
    pub marker: Option<ProfileMarker>, // None for WebKit (in-process)
    pub pids: Vec<u32>,                // refreshed by the poller
}

pub enum CloseMode { Graceful, Force }

pub struct OpenRequest<'a> {
    pub app: &'a AppConfig,
    pub profile: &'a Profile,
    /// Window the embedded engine fills; `None` for external runtimes.
    pub container: Option<&'a adw::ApplicationWindow>,
    pub events: Rc<dyn RuntimeEvents>,
}
```

`RuntimeOp` plus `EngineCapabilities::supports` is how unsupported operations
degrade: the caller asks the capability table, the UI disables the action, and a
call that bypasses the check returns
`EngineError::Unsupported { kind, op }`. There is no trait method whose default
body silently does nothing — that pattern turns a missing feature into a bug
that looks like success.

### 3.3 Responsibilities

| Concern | Engine adapter | NEXUS core |
|---|---|---|
| Create/initialise runtime objects | **yes** | — |
| Profile directory layout for its engine | **yes** (`profile_layout`) | decides *which* profile |
| Launch | **yes** | validates state and records `Launching` |
| Window ownership | **yes** (embedded view or foreign window) | supplies the parent window and reuses it |
| Navigation | **yes** | validates the URL again before passing it |
| Close / shutdown | **yes** (implement the mechanism) | decides policy and records the state |
| Crash detection | **yes** (observe and report) | decides whether to offer recovery |
| Recovery | **yes** (recreate view/process) | drives `Crashed → Recovering → Active` |
| Health / process identity | **yes** (`ProcessIdentity`) | polls it, logs it, never guesses |
| Capabilities | **yes** (static table) | renders the UI from it |
| Persistence | **never** | all SQL, all events |

The arrow is one-way: an adapter emits `RuntimeEvents`; it never writes to the
registry, never opens the database, and never constructs a `NexusError`
directly — it returns `EngineError`, which core maps to `NexusError::Engine`.

### 3.4 Engine selection

`BrowserEngine::Auto` must stop being a stored question. Two options were
considered:

1. **Resolve at creation** and persist the concrete engine (schema value becomes
   `webkit` or `chromium`; `auto` stays accepted for old rows but is never
   written again). Predictable, visible in the database, and the profile engine
   matches the application engine forever.
2. **Resolve at launch** from a policy (for example "Chromium for known-calling
   apps").

Option 1 is recommended: per-app engine selection is a user decision, and a
silent switch to a different engine at launch would silently point at a profile
that does not exist for that engine. Resolution for `auto` is
`webkit` until a product rule exists — and the report explicitly does **not**
invent a compatibility heuristic.

### 3.5 Component diagram

```
┌──────────────────────────────── NEXUS process ─────────────────────────────────┐
│                                                                                │
│  GLib main context                                                             │
│   ┌──────────────┐    events     ┌───────────────────┐    SQL    ┌──────────┐   │
│   │ ui::app_window│◀────────────▶│ core::runtimes    │─────────▶│ AppRegistry│ │
│   │ ui::dashboard │               │ (RuntimeManager)  │          │ lifecycle │ │
│   └──────┬───────┘               └─────────┬─────────┘          └──────────┘   │
│          │ gtk::Widget / present()          │ OpenRequest                        │
│          ▼                                  ▼                                    │
│   ┌──────────────────────────────────────────────────┐                          │
│   │ engine::adapter  (trait objects, one per app)     │                          │
│   ├─────────────────────────┬────────────────────────┤                          │
│   │ engine::webkit          │ engine::chromium       │                          │
│   │ WebView in GtkWindow    │ gio::Subprocess        │                          │
│   └───────────┬─────────────┴───────────┬────────────┘                          │
└───────────────┼─────────────────────────┼───────────────────────────────────────┘
                │ in-process              │ fork/exec
                ▼                         ▼
     libwebkitgtk-6.0 (2.52.6)      /usr/bin/google-chrome  or  brave-browser
     WebKitWebProcess × N           browser + zygote + gpu + renderers
     WebKitNetworkProcess (shared)  (all sharing one --user-data-dir marker)
```

The adapter boundary is what keeps `webkit6` out of core: core sees a
`RuntimeHandle`, a `RuntimeStatus` and a `gtk::Widget`, never a `WebView`.

## 4. WebKitGTK 6 API verification

### 4.1 Installed versions (verified)

```
$ pkg-config --modversion webkitgtk-6.0        → 2.52.6
$ pkg-config --modversion javascriptcoregtk-6.0 → 2.52.6
$ pkg-config --modversion gtk4                → 4.22.4
$ pkg-config --modversion libadwaita-1        → 1.9.1
$ pkg-config --modversion webkit2gtk-4.1      → not found (only 6.0 is installed)
```

Rust bindings already present in the local registry, from the Phase 0.5 harness:
`webkit6 0.6.1`, `webkit6-sys 0.6.0`, `javascriptcore6 0.6.0`. The Phase 0.5
harness (`research/phase-0.5/harness/src/main.rs`) compiled and ran against
these, which is the strongest form of availability proof: it is not a
recollection of documentation, it is code that executed on this machine.

### 4.2 Session model: `NetworkSession` is the isolation unit

The headers confirm what Phase 0.5 discovered by compiling:

```c
WebKitNetworkSession *webkit_network_session_new            (const char *data_directory,
                                                             const char *cache_directory);
WebKitNetworkSession *webkit_network_session_new_ephemeral   (void);
WebKitWebsiteDataManager *webkit_network_session_get_website_data_manager (…);
WebKitCookieManager *webkit_network_session_get_cookie_manager           (…);
void webkit_network_session_set_memory_pressure_settings (WebKitMemoryPressureSettings *settings);
```

Note the last signature: **no session argument**. The function is global to the
WebKit network process, and `webkit6` exposes it as the associated function
`NetworkSession::set_memory_pressure_settings(settings: &mut MemoryPressureSettings)`.
Per-application memory-pressure tuning is therefore not expressible through this
API. `MemoryPressureSettings` itself has `memory_limit`, `poll_interval`,
`conservative_threshold`, `strict_threshold`, `kill_threshold` — a global tool,
not a per-app one.

There is **no** `webkit_web_view_new_with_network_session` in 2.52.6. The only
constructor in `WebKitWebView.h` is `webkit_web_view_new(void)`; sessions are
attached through the construct property, which the Rust binding models as
`WebView::builder().network_session(&session)` (verified: the Phase 0.5 harness
built exactly this, and `WebViewBuilder::network_session` exists at
`webkit6-0.6.1/src/auto/web_view.rs:141`).

### 4.3 Isolation — measured, not assumed

A disposable probe (`/tmp/nexus-2a/cookie-probe`, source in §12.6) created two
persistent sessions on separate directories and wrote one cookie into session A:

```
mode=write
A ephemeral=false data=Some("/tmp/nexus-2a/cookie-store/app-a")
B ephemeral=false data=Some("/tmp/nexus-2a/cookie-store/app-b")
add_cookie(A) = ok
A sees: ["Some(\"nexus_probe\")@Some(\"example.com\")=Some(\"value-from-a\")"]
B sees: []
```

Two facts are established here: sessions with different directories are
independent (B cannot see A's cookie), and `base_data_directory()` reports the
directory that was requested, so the mapping is explicit rather than internal.

### 4.4 The persistence trap (this changes Phase 2B)

The first run of the probe did **not** call `set_persistent_storage`. The restart
check then returned:

```
mode=write → A sees: [nexus_probe…]      B sees: []
mode=read  → after restart A sees: []   after restart B sees: []
```

and the profile directory contained only:

```
/tmp/nexus-2a/cookie-store/app-a/storage/salt
/tmp/nexus-2a/cookie-store/app-a/mediakeys/v1/salt
```

No cookie file. After adding

```rust
manager.set_persistent_storage(&format!("{dir}/cookies.sqlite"),
                               webkit6::CookiePersistentStorage::Sqlite);
```

the same two-process experiment produced:

```
after restart A sees: ["Some(\"nexus_probe\")@Some(\"example.com\")=Some(\"value-from-a\")"]
after restart B sees: []
```

and both directories contained a `cookies.sqlite`.

**Design consequence:** the WebKit adapter's profile initialisation is not
"create two directories". It is, at minimum: create `data/` and `cache/`, create
the session with `is_ephemeral(false)`, then attach persistent cookie storage
inside the profile. `WebKitCookiePersistentStorage` has two values (`TEXT`,
`SQLITE`); SQLite is the one to use, matching Mozilla's current format.
Whether localStorage, IndexedDB and service-worker registrations also need
explicit opt-in is **UNVERIFIED** — Phase 0.5 observed the directories
`data/storage`, `data/mediakeys`, `cache/{CacheStorage,HSTS,WebKitCache}` being
created automatically, which suggests they are handled by the session, but this
is an inference and is listed in §11.

### 4.5 Runtime lifecycle and what survives

| Event | API | Verified |
|---|---|---|
| Web content process dies | `WebView::connect_web_process_terminated(WebProcessTerminationReason)` | signal exists in binding; reasons `Crashed`, `ExceededMemoryLimit`, `TerminatedByApi` |
| Destructive unload | `WebViewExt::terminate_web_process()` | executed by Phase 0.5; −82 % PSS measured |
| Navigation failure | `connect_load_failed`, `connect_load_failed_with_tls_errors` | used by Phase 0.5 harness |
| Load progress/finish | `connect_load_changed` (`LoadEvent::Finished`) | used by Phase 0.5 harness |
| Responsiveness | `is_web_process_responsive()` | binding present; not exercised |
| Close interception | `try_close()` | binding present; not exercised |
| Recreate the view | create `WebView` from the same `NetworkSession` | Phase 0.5 reloaded after terminating; view object itself survived |

What survives a web-process death: the `NetworkSession`, its on-disk data, the
NEXUS window and the GTK widgets. What does not: every byte of page state —
scroll position, form contents, open WebSockets, media playback, an in-progress
call. There is no API that preserves that; the unload experiment measured the
memory recovery (−82 %) and the reload cost (YouTube 4.4–6.2 s).

What survives a **view** replacement: the session and disk data. What is lost:
session-history items and current navigation entry, because those live in the
`WebView`. So `Unloaded` can be implemented as either "terminate the page, keep
the view" or "destroy the view, keep the session"; the former is cheaper and
preserves the widget tree.

There is **no** API to obtain the web process PID. `WebView::page_id()` returns a
page identifier, not a PID. Process-level accounting must therefore use the
NEXUS process tree (`/proc/<nexus>/…`), which is what Phase 0.5 did.

### 4.6 Native integration capability classification

| Capability | Class | Evidence |
|---|---|---|
| Embed a web view in a GTK4 window | **Verified supported** | Phase 0.5 harness: `gtk::Window::set_child(Some(&view))` |
| Main-context-only operation | **Verified supported** | harness is single-threaded, no `unsafe` |
| Per-application data isolation | **Verified supported** | §4.3 cookie probe |
| Persistent cookies across restart | **Supported with implementation work** | requires `set_persistent_storage` (§4.4) |
| Crash detection | **Verified supported (API)**, behaviour untested | `web-process-terminated` |
| Destructive unload | **Verified supported** | Phase 0.5 measurement |
| Navigation failure reporting | **Verified supported (API)** | `load-failed` |
| Downloads | **Supported with work** | `NetworkSession::download_started` + `Download::decide_destination`/`set_destination`; untested |
| File chooser | **Supported with work** | `run-file-chooser` must be answered; untested |
| Permission requests (camera, mic, notifications, clipboard) | **Supported with work** | `permission-request` → `PermissionRequest::allow/deny`; untested |
| Notifications | **Limited** | `show-notification` signal exists; NEXUS must implement presentation; no verified action/expand support |
| Clipboard | **Limited-to-supported** | GTK clipboard works; async clipboard permission request type exists |
| Media playback | **Supported with work**, codec support unverified | `enable_media`, `enable_media_stream`; Phase 0.5 did not test H.264/AAC |
| Camera / microphone | **Supported with work** | `enable_media_stream` + permission requests |
| Fullscreen | **Supported with work** | `enable_fullscreen`; `enter-fullscreen`/`leave-fullscreen` signals; window-state handling is the app's job |
| New windows / popups | **Limited** | `create` signal yields a `WebView`; NEXUS must decide policy; WebKit does not manage the window |
| Context menus | **Supported (default)**, customising is work | `context-menu` signal; default menu is provided |
| DRM (Widevine) | **Unsupported** | Phase 0.5 verified absence in WebKitGTK |
| Persisting a live page (suspension) | **Unsupported** | no API; §4.5 |
| Per-app memory pressure tuning | **Unsupported** | global API only (§4.2) |
| Website data deletion | **Supported with work** | `WebsiteDataManager::clear(types, timespan)` / `remove(...)` — async, callback-based; `WebKitWebsiteDataTypes` covers cookies, local storage, IndexedDB (`INDEXEDDB_DATABASES = 1<<5`), service workers (`SERVICE_WORKER_REGISTRATIONS = 1<<10`), caches, and `ALL = (1<<12)-1` |

`WebsiteDataManager::clear`/`remove` are hand-written in the crate
(`webkit6-0.6.1/src/website_data_manager.rs`) and are **async only**. A future
"clear this app's data" action must therefore drive a callback, not block the
main loop; the natural place is a small `glib::MainContext::spawn_local` helper
or a callback that records the result in `lifecycle_events.details`.

### 4.7 Concrete per-application session ownership model

```
Profile root (from profiles.storage_path)
  └─ webkit/
       ├─ data/        → NetworkSession::new(data, cache).data_directory
       ├─ cache/       → .cache_directory
       └─ cookies.sqlite → CookieManager::set_persistent_storage

Ownership:  AppRuntime (one per open app) owns 1 NetworkSession, 1 WebView,
            1 GtkWindow. Session is created lazily on first launch, dropped
            when the last view for that app is destroyed.
```

Multiple views per session are supported (Phase 0.5 ran one session per view,
but the API permits a session to serve several views; a popup child view must
share its opener's session or it would get a different cookie jar — that is the
only correctness rule). One session per application, never one session shared
by two applications.

---

## 5. Chromium-family fallback design

### 5.1 Verified inventory on this machine

| Browser | Path | Version | Notes |
|---|---|---|---|
| Google Chrome | `/usr/bin/google-chrome` → `/opt/google/chrome/google-chrome` (wrapper) → `/opt/google/chrome/chrome` | **158.0.8127.107** | `.deb` install |
| Brave | `/usr/bin/brave-browser` → `/opt/brave.com/brave/brave` | **158.1.100.62** | wrapper + real binary |
| Chromium | — | absent | Phase 0.5 verified `apt-cache policy chromium` has no candidate |

A Brave instance with the user's real profile (`--profile-directory=Default`) was
running during the probe. That is the normal case and the reason a dedicated
`--user-data-dir` is mandatory: a second launch with a different data directory
starts a **separate instance** instead of handing the URL to the user's browser.

### 5.2 Discovery

Probe order, each candidate validated by executing `--version` (2 s timeout) and
parsing `\d+\.\d+\.\d+\.\d+` — not by `stat()`, because a `.desktop` stub or a
snap shim can exist without a usable browser behind it:

```
$NEXUS_CHROMIUM_BIN                      explicit override
/usr/bin/google-chrome-stable
/usr/bin/google-chrome
/usr/bin/brave-browser
/opt/brave.com/brave/brave               verified real binary on this host
chromium, chromium-browser               PATH (absent here)
/snap/bin/chromium                       absent here
```

Brave is reachable through `/usr/bin/brave-browser` on this machine, but Phase
0.5 found an install where only `/opt/brave.com/brave/brave` existed, so both
must be probed. `--version` for Brave prints `Brave Browser 158.1.100.62 unknown`;
the parser must take the first four-part number, not the last token.

### 5.3 Launch contract (verified)

```
<executable>
  --app=<validated https/http URL>
  --user-data-dir=<profile root>/chromium
  --class=nexus-<app-uuid>
  --no-first-run
  --no-default-browser-check
  --ozone-platform=x11            # see §5.5 (window association)
```

Verified effects of each flag that matters:

- `--app=` produces a window without tab strip or omnibox, for both browsers.
- `--user-data-dir` is honoured and fully contains the profile (the probe's
directory held `Default/`, `Local State`, caches).
- `--class=` sets the WM_CLASS **class** component; the instance component is
  set by Chromium to `"<binary name> (<user-data-dir>)"` regardless.
- `--no-first-run` / `--no-default-browser-check` suppress onboarding; without
  them a fresh profile shows first-run UI instead of the app.

Flags that must **not** be added: `--no-sandbox`, `--disable-web-security`,
`--remote-debugging-port`, `--disable-features=…` security flags, and any flag
that weakens site isolation. `--password-store=basic` is a security-relevant
trade-off (unencrypted cookie store) and is deliberately not part of the default
contract; if Chromium's keyring integration turns out to block headless CI, it
belongs in test setup only, never in the product path.

### 5.4 Process ownership and identity (measured)

Both browsers were launched on a nested X server with a throwaway profile.
Observations:

```
launcher pid 1035797      ← /usr/bin/google-chrome (shell wrapper)
  └ browser pid 1033655   ← /opt/google/chrome/chrome … --user-data-dir=/tmp/nexus-2a/p3
       zygotes (×3), gpu-process, utility (×2), renderers (×6–8)
       total processes carrying the profile marker: 14–17
```

Consequences:

1. **Do not trust the spawned PID.** The wrapper is not the browser; use the
   `--user-data-dir` marker as the identity.
2. **Track by scanning `/proc/*/cmdline` for the absolute profile path**, as
   Phase 0.5 established. A parent-PID walk misses re-parented renderers.
3. **A `gio::Subprocess` wait is still useful** as a fast hint (the wrapper's
   child is watched only if the wrapper execs), but liveness is decided by the
   `/proc` marker count.

Polling cadence: 1–2 s on the main context, reading only `cmdline` files whose
process count is small. This is the same order of cost as the dashboard refresh
and requires no thread.

### 5.5 Window association (verified on X11/XWayland)

```
$ xprop -id 0x200002 WM_CLASS _NET_WM_PID
WM_CLASS(STRING) = "google-chrome (/tmp/nexus-2a/p3)", "nexus-probe"
_NET_WM_PID(CARDINAL) = 1043585
$ tr '\0' ' ' < /proc/1043585/cmdline
/opt/google/chrome/chrome --app=about:blank --user-data-dir=/tmp/nexus-2a/p3 …
```

Brave, without `--class`:

```
WM_CLASS = "brave-browser (/tmp/nexus-2a/b1)", "Brave-browser"
_NET_WM_PID = 1051206 → /opt/brave.com/brave/brave --app=… --user-data-dir=/tmp/nexus-2a/b1
```

So the association chain is: NEXUS window list → `_NET_WM_PID` → `/proc/<pid>/cmdline`
→ contains `--user-data-dir=<this app's profile>`. It works for both browsers and
does not depend on `--class` (which is still useful for the taskbar/WM identity).

The window **title** is not usable for identification: it is the page title, and
before navigation it is `"New Tab - Google Chrome"` / `"New Tab - Brave"`.

**The limit is Wayland.** There is no supported compositor API for enumerating
foreign surfaces or reading their app id from another process; GNOME exposes
nothing equivalent to `_NET_WM_PID` for Wayland clients. Under a Wayland session
Chromium defaults to Wayland surfaces, and the identification chain above does
not exist. Two options:

| Option | Consequence |
|---|---|
| Launch with `--ozone-platform=x11` (recommended for 2B) | windows appear under XWayland, association works, slight platform-fidelity cost (XWayland scaling/IME) |
| Accept Wayland surfaces | association degrades to process tracking only; NEXUS cannot tell which window belongs to which app, and cannot focus it |

This report recommends XWayland for the external runtime **and states it in the
UI/known-limitations documentation**, because the alternative silently breaks
the per-app window contract. It must be re-evaluated if GNOME ever ships a
foreign-surface identification API.

### 5.6 Startup, shutdown, crash (measured where possible)

| Behaviour | Result |
|---|---|
| First window after launch | ~0.5–2 s observed; **not precisely measured** |
| Second launch, same profile | **same browser instance, second app window** (process count unchanged; new window appeared) — Chromium's singleton handoff |
| Second launch, different profile | separate instance (required for isolation) |
| `kill -9` browser process | window disappears; 2 helper processes linger briefly; `SingletonLock` stays pointing at the dead PID |
| Relaunch after crash | **works**; Brave replaced the stale lock and opened the window (14 processes) |
| Graceful shutdown | `Subprocess::send_signal(SIGTERM)` then `force_exit()` after a timeout; `Download`/profile flush happen inside the browser |
| Exit code | available via `Subprocess::exit_status()` once the *launched* process exits — not authoritative for the browser (§5.4) |

Because Chromium keeps a browser process alive while any window exists, "last
window closed" does **not** necessarily mean "process gone". Whether closing the
only app window exits the process was **not tested**; Phase 2B must test it and
treat "window gone, processes alive" as `Idle`, not `Unloaded`.

### 5.7 What NEXUS can and cannot promise about an external window

Can: launch it, know its profile, observe liveness by process marker, associate a
window on X11/XWayland, request termination, detect that the process died,
relaunch after a crash.

Cannot: embed it, style it, read its contents, know which tab/page state it has,
prevent the user from moving it between workspaces, or guarantee that closing it
terminates the browser. Any UI copy implying otherwise is wrong.

### 5.8 UX and lifecycle difference between the two engines

| Dimension | WebKitGTK app | Chromium-family app |
|---|---|---|
| Window | NEXUS `adw::ApplicationWindow`, themed, integrated | foreign browser window, browser chrome-less |
| Icon / WM identity | NEXUS app id | `nexus-<uuid>` class, browser icon unless a `.desktop` is generated |
| Crash detection | signal from WebKit | process marker disappears |
| Granular failure | web process only; window survives | whole browser tree; window disappears |
| Unload | `terminate_web_process()`, window stays, reload restores page | terminate process; window disappears; relaunch recreates it |
| Recovery | reload same view/session | relaunch process, re-open URL |
| State loss on unload | page state | page state **and** window geometry/placement |
| Data location | `<profile>/webkit/` | `<profile>/chromium/` |
| Multi-instance | n/a (in-process) | one instance per app profile; second launch joins it |

These differences are user-visible and must be reflected in the UI: an external
app cannot show "Unload" as if it were a soft action, because the window vanishes.

## 6. Profile and storage model

### 6.1 What exists today

```sql
profiles(id TEXT PK, engine TEXT, storage_path TEXT, created_at TEXT)
applications(…, profile_id TEXT NOT NULL, …)   -- no REFERENCES
```

The Phase 1 decision to keep profile rows after an application is deleted was
correct and should stay: deleting a registry row must not delete a user's website
data. The missing foreign key is a different matter — it now protects data on
disk.

### 6.2 Ownership model

**One application → exactly one profile; one profile → at most one application.**
The relationship stays single-sourced in `applications.profile_id`. A reverse
`profiles.app_id` column was considered and rejected: it duplicates the same edge,
can drift, and adds nothing that a join cannot answer.

```
applications ──1..1──▶ profiles ──1──▶ storage_path
     │                     │                 │
     │                     │                 ├─ webkit/{data,cache,cookies.sqlite}
     │                     │                 └─ chromium/            (--user-data-dir)
     └─ app_preferences, lifecycle_events (CASCADE on app delete)

profiles are never cascade-deleted. An orphan profile (no application points at
it) is retained data, listed only in an explicit maintenance view.
```

Engine binding: `profiles.engine` must equal `applications.engine`. Data is
engine-specific and **cannot be migrated** — a Chromium cookie store is not a
WebKit cookie store. Changing an application's engine therefore:

1. creates a **new** profile row and directory,
2. leaves the old row and directory untouched (orphaned, restorable by switching
   back),
3. records the change in `lifecycle_events.details` (`engine change: webkit → chromium; old profile <uuid>`),
4. never copies, converts or deletes the old data.

### 6.3 Storage paths

`Paths::profiles_dir()` already exists (`src/config/settings.rs`) and is created
by `Paths::ensure()`. The per-profile layout is the engine's concern, exposed as
`EngineAdapter::profile_layout(root)`:

| Engine | Directory | Owned by |
|---|---|---|
| WebKit | `<root>/webkit/data`, `<root>/webkit/cache`, `<root>/webkit/cookies.sqlite` | adapter creates; WebKit populates |
| Chromium | `<root>/chromium/` (entire `--user-data-dir`) | Chromium populates; adapter creates the parent and the marker file |

NEXUS should also drop a small `owner.json` in each profile root:

```json
{ "app_id": "…", "profile_id": "…", "engine": "webkit",
  "created_by": "nexus/0.1.0", "schema": 1 }
```

This is the only reliable way to detect a profile directory that exists but was
not created by NEXUS (a mistaken `--user-data-dir`, a restored backup, a
half-deleted profile), and it makes corruption recovery diagnosable without
opening the engine's own databases.

### 6.4 Creation, permissions, cleanup

| Step | When | Rule |
|---|---|---|
| Create profile root | atomically with the app row (`AppRegistry::create_app` transaction) | if the directory cannot be created, the transaction rolls back — no app without storage |
| Create engine layout | first launch, in the adapter | failure → `EngineError::ProfileUnavailable`, state `Error` |
| Permissions | on create | directory `0700`; files NEXUS writes `0600`; verify with `fs::set_permissions`, do not trust umask |
| Delete app | user action | **keep** profile row and directory by default; offer an explicit destructive "also delete website data" with a second confirmation |
| Delete profile data | explicit maintenance action only | engine runtime must be stopped first; WebKit `WebsiteDataManager::clear(ALL)`, Chromium directory removal |
| Orphan GC | never automatic | a maintenance view lists orphans (`LEFT JOIN applications … WHERE a.id IS NULL`) with size and last-modified |

`0700` is not cosmetic: a Chromium profile holds live session cookies, which are
credentials. A world-readable `--user-data-dir` is a privilege escalation between
local users (and `~/.local/share` is already `0700` on this host, but NEXUS must
not depend on that).

### 6.5 Corruption and recovery

| Symptom | Detection | Response |
|---|---|---|
| Missing directory | `stat` fails at launch | recreate empty layout (non-destructive), log |
| Missing `owner.json` | file absent | treat as foreign data: refuse to use, offer "adopt" or "choose another" |
| Chromium `SingletonLock` points at a dead PID | readlink PID not alive | **do nothing** — Chromium replaces it (verified in §5.6) |
| Chromium profile locked by a live instance | marker processes exist while NEXUS believes the app is stopped | refuse to launch, report "already running outside NEXUS", offer reattach |
| WebKit cookie DB corrupt | cookie operations error | quarantine (`cookies.sqlite.corrupt-<ts>`), start empty, tell the user they are signed out |
| Storage quota / ENOSPC | write errors | surface as `Error` with the path; never delete data to recover space automatically |

### 6.6 Backup and restore

Not implemented in 2B, but the layout must not prevent it: profile roots are
directory-copyable while the runtime is stopped. Lock files
(`SingletonLock`, `SingletonSocket`, `SingletonCookie*`) must be excluded from a
restore, because they encode a hostname and PID. The WebKit cookie SQLite file
is a normal SQLite database; copying it while WebKit is running can produce a
torn file, so "backup" means "copy while unloaded".

### 6.7 Schema recommendation (not executed)

The only structural change needed is the missing foreign key:

```sql
-- 002_profile_integrity.sql  (planned, NOT applied)
CREATE TABLE applications_new (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    url TEXT NOT NULL,
    engine TEXT NOT NULL CHECK (engine IN ('webkit', 'chromium', 'auto')),
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    background_enabled INTEGER NOT NULL DEFAULT 0,
    keep_alive INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
INSERT INTO applications_new SELECT id, name, url, engine, profile_id,
       background_enabled, keep_alive, created_at, updated_at FROM applications;
DROP TABLE applications;
ALTER TABLE applications_new RENAME TO applications;
CREATE INDEX idx_applications_name ON applications(name);
```

Two operational details that matter:

1. **Pre-flight check** — abort the migration if orphans exist:
   `SELECT count(*) FROM applications a LEFT JOIN profiles p ON a.profile_id = p.id WHERE p.id IS NULL;`
2. **Foreign keys during a table rebuild** — `PRAGMA foreign_keys = OFF` is a
   no-op inside a transaction, and `database::migrations::run` wraps every
   migration in one. Two workable options: extend the migration entry with a
   `pre_sql` executed before `transaction()` starts, or use
   `PRAGMA defer_foreign_keys = ON` at the top of the migration and let the
   checks run at commit. The first is explicit and matches SQLite's documented
   12-step rebuild; the second is smaller. Phase 2B should take the `pre_sql`
   route and test the failure path (orphan present → version unchanged).

`applications.profile_id` stays `NOT NULL`; `ON DELETE` behaviour on the child
side is irrelevant (deleting an application never deletes a profile). A
`RESTRICT`-style effect appears automatically: a profile row cannot be deleted
while an application references it, which is exactly the desired protection.

---

## 7. Lifecycle and process ownership

### 7.1 The five things that can be alive

| # | Layer | Exists for WebKit | Exists for Chromium |
|---|---|---|---|
| 1 | NEXUS process | yes | yes |
| 2 | Browser engine process | network process (shared) | browser process (per profile) |
| 3 | Web content process | one per view | renderers inside the browser tree |
| 4 | GTK window | owned by NEXUS | foreign, owned by the browser |
| 5 | Page JavaScript state | in WebProcess | in renderer |

A failure at layer 3 does not necessarily kill layer 4; a failure at layer 2 kills
layers 3–5 for every view attached to it; a failure at layer 1 leaves 2–4 alive
for Chromium and leaves orphaned WebKit helper processes to be reaped by the OS.

### 7.2 State meanings per engine

| State | WebKit | Chromium |
|---|---|---|
| `Launching` | session created, view created, `load_uri` issued | process spawned, window not yet associated |
| `Active` | first `LoadEvent::Finished` on the main frame | window associated via `_NET_WM_PID` + profile marker |
| `Idle` | window hidden or unfocused; **page still alive** | window unfocused or hidden; **process still alive** |
| `Unloading` | `terminate_web_process()` issued, signal not yet received | `SIGTERM` sent, marker still present |
| `Unloaded` | `web-process-terminated(TerminatedByApi)` received | marker count 0 after requested shutdown |
| `Crashed` | `Crashed`/`ExceededMemoryLimit` reason | marker count 0 without a shutdown request |
| `Recovering` | reload the same view, or rebuild the view in the same session | relaunch with the same profile |
| `Error` | session/view creation or navigation failed terminally | executable missing, profile locked, launch timeout |

Two corrections to the Phase 1 model are required:

1. **`Unloading` records intent and is written when the request is issued;
   `Unloaded` is written only when the engine confirms.** Writing both
   synchronously would record an unload that may still fail.
2. **`Idle` must only be driven by an explicit user action** (window hidden, app
   backgrounded by the user). There is no activity-detection API — Phase 0.5
   verified no call detection — so a timer that guesses idle would break calls
   and is out of scope.

### 7.3 The one transition that needs adding

The table in `src/core/lifecycle.rs` makes `Error` terminal. With real runtimes,
`Error` becomes reachable for recoverable causes (browser not installed, launch
timeout, profile locked). A terminal state would force the user to delete and
recreate the application to retry.

Recommended: add `Error → Launching` to `allowed_next()` (one line, one test),
and keep the *event history* honest by writing `details` with the failure cause.
Alternative (no table change): perform a **pre-flight** probe before writing
`Launching` and show a dialog without any transition for "browser missing". That
covers the missing-binary case but not launch timeout, which happens after
`Launching`.

### 7.4 Launch and activation

```
        ┌──────────────┐   pre-flight probe fails (missing binary)
        │  Installed   │──────────────────────────────▶ dialog, no transition
        └──────┬───────┘
               │ launch request (validated, engine resolved)
               ▼
        ┌──────────────┐   engine reports failure
        │  Launching   │──────────────────────────────▶ Error ──┐
        └──────┬───────┘                                        │
               │ first finish / window associated               │ retry (new edge)
               ▼                                                │
        ┌──────────────┐ ◀──────────────────────────────────────┘
        │    Active    │
        └──┬────┬───┬──┘
           │    │   │
   unfocus │    │   │ unload requested          engine death
           ▼    │   ▼                                │
      ┌──────┐  │ ┌────────────┐                    │
      │ Idle │──┘ │ Unloading  │                    │
      └──┬───┘    └─────┬──────┘                    │
         │ confirm      │ confirmed                │
         │              ▼                          ▼
         │        ┌───────────┐               ┌─────────┐
         │        │ Unloaded  │               │ Crashed │
         │        └─────┬─────┘               └────┬────┘
         │              │ launch                   │ recover
         │              └──────────▶ Launching     ▼
         └───────────────────────────────▶  Recovering ──▶ Active | Error
```

### 7.5 Failure matrix

| Failure | Detected by | Reported as | Recovery | Ends in |
|---|---|---|---|---|
| WebKit web process crashes | `web-process-terminated(Crashed)` | event + toast, window stays | reload same session | `Crashed → Recovering → Active` |
| WebKit web process OOM | reason `ExceededMemoryLimit` | as above, with cause | reload; if repeated, suggest Chromium | `Crashed` |
| WebKit network process dies | `load-failed` on every view | engine-wide error | recreate sessions (app restart) | `Error` |
| Chromium renderer crashes | **not observable** | page shows Chromium's crash UI | user reloads inside the browser | stays `Active` (documented blind spot) |
| Chromium browser process dies | marker count 0, window gone | `Crashed` + window vanished | relaunch, URL re-opened | `Crashed → Recovering → Active` |
| Chromium window closed by user | window gone, processes may remain | `Idle` (if processes) / `Unloaded` (if none) | reopen | `Idle` or `Unloaded` |
| NEXUS exits cleanly | shutdown hook | lifecycle event per app policy | on next start: reattach or reconcile | `Unloaded`/`Idle` per policy |
| NEXUS crashes | nothing internal | — | on next start, states `Active`/`Idle` with no runtime are corrected | `Crashed` (details: "nexus restarted") |
| User closes the WebKit app window | `close-request` | confirm if unload is destructive | close = destroy view = page gone | `Unloaded` |
| Page load fails (DNS, TLS) | `load-failed` | in-window error page or status | retry | stays `Launching` → `Error` after retries |

Responsibility split: the **adapter** detects (signals, `/proc`, X properties) and
reports; **core** decides the transition and records it; **UI** presents the
cause. No layer guesses.

### 7.6 Shutdown policy

`connect_shutdown` currently calls `WindowManager::close_all()`. For engines the
decision is not symmetric:

| Runtime | On NEXUS exit | Rationale |
|---|---|---|
| WebKit | destroy views → web processes exit | they are children of NEXUS; nothing survives |
| Chromium | **leave running**, record `Active` with `details = "nexus exited while running"` | killing the user's visible windows on a NEXUS crash is worse than an orphan; reattach on next start by profile marker |

Reattach is only possible because of the profile marker (§5.4) — this is the
concrete payoff of that design choice.

---

## 8. Security analysis

### 8.1 Guarantees vs best effort

| Claim | Status |
|---|---|
| Two applications never share a WebKit cookie jar / storage directory | **Verified** (§4.3) |
| Cookies persist across restarts within one application | **Verified** with `set_persistent_storage` (§4.4) |
| Two applications never share a Chromium `--user-data-dir` | **Verified structurally** (separate directories, separate instance) |
| NEXUS never touches the user's real browser profile | **Design rule**, enforced by always passing a profile path under `profiles/`; the probe confirmed a separate instance is started |
| A compromised renderer cannot read another application's data | **Best effort** — same OS user; WebKit sessions live in one process, Chromium relies on its own site isolation and the OS |
| A local attacker cannot read profile data | **Best effort** — `0700` directories; nothing prevents the same user from reading them |
| Browser sandbox remains enabled | **Design rule** — no `--no-sandbox`, ever |
| No remote debugging surface | **Verified** — no `--remote-debugging-port` in the launch contract, and none was used in the probes |

Isolation here is *data* isolation between applications, not a security boundary
against a compromised engine or a hostile local user. That distinction must
appear in user-facing documentation.

### 8.2 Boundaries and threats

| Threat | Boundary | Control |
|---|---|---|
| Malicious website escapes the engine | engine sandbox | untouched; NEXUS adds no relaxation |
| Website reads another app's cookies | session/profile separation | separate `NetworkSession` / `--user-data-dir`; never share a session |
| URL argument injection into Chromium | argv construction | URL parsed with `url::Url`, restricted to `http`/`https`; passed as a single `--app=<url>` argv element; no shell, no string concatenation, no `sh -c` |
| Flag injection through the app name | argv construction | the app name never becomes an argv element; `--class` is derived from the UUID, not the name |
| Killing the wrong browser | process ownership | terminate only PIDs whose `cmdline` contains this app's absolute profile path **and** no `--type=` argument; never match on process name |
| File chooser reads arbitrary files | WebKit `run-file-chooser` | NEXUS answers with a GTK `FileDialog`; the user chooses; no path is synthesised |
| Downloads write anywhere | `Download::decide_destination` | default to `Paths::downloads_dir()`; ask on conflict; never auto-open, never chmod +x |
| Camera/mic without consent | `permission-request` | deny by default; prompt per application; persist the decision per app (future column) |
| Notification spam / phishing | `show-notification` | map to a desktop notification titled with the NEXUS app name; respect `app_preferences.notifications_enabled` |
| Secrets in logs | logging | log scheme + host only, never query strings, fragments or `Cookie`/`Set-Cookie` values; never log profile file contents |
| Environment leakage to the browser | child process env | inherit deliberately: `DISPLAY`, `WAYLAND_DISPLAY`, `DBUS_SESSION_BUS_ADDRESS`, `XDG_*`, `HOME`, locale. Do **not** pass `NEXUS_*` secrets (there are none today) and do not strip `LD_PRELOAD`-class variables silently — document the inherited set instead |
| Profile readable by other users | filesystem | `0700` on the profile root, `0600` on `owner.json` and NEXUS-written files |

### 8.3 URL validation is not optional at the engine edge

`AppConfig::new` already restricts schemes to `http`/`https` and requires a host
(`src/models/app.rs`). The adapter must **re-validate** before handing the URL to
an engine, because a database written by a corrupt or older process is not
trusted input: `Url::parse`, scheme check, host check, and rejection of embedded
newlines/NUL (which `url` normalises, but the check is cheap).

### 8.4 What must never be built

- A local HTTP server or a WebSocket bridge into the page.
- A remote-debugging port, even "temporarily".
- `--disable-web-security`, `--no-sandbox`, or `webkit_settings.disable_web_security(true)`.
- Cookie/credential export of any kind.
- Automatic deletion of profile data to reclaim disk space.

## 9. Resource and performance implications

### 9.1 What Phase 0 and 0.5 actually measured

| Finding | Value | Confidence |
|---|---|---|
| WebKitGTK 6 vs Chrome, 1 app (PSS) | 727.9 vs 718.1 MiB (+1.4 %) | measured, one machine |
| WebKitGTK 6 vs Chrome, 3 apps | 1161.9 vs 899.2 MiB (+29.2 %) | measured |
| WebKitGTK 6 vs Chrome, 5 apps | 1439.3 vs 967.6 MiB (+48.8 %) | measured |
| Marginal cost per view, WebKit | 139–217 MiB | measured |
| Marginal cost per view, Chrome | 34–91 MiB | measured |
| Processes per WebKit view | ~4 | measured |
| Unload recovery | −82 % PSS, then back to baseline on reload | measured |
| Reload cost | YouTube 4.4–6.2 s; Reddit 0.4–0.5 s | measured |
| Brave's apparent advantage | 341–433 MiB total | **inconclusive** — content blocking, not engine efficiency |
| Suspension API | none | verified against bindings |
| `MemoryPressureSettings` | exists, **global only** | verified in headers (§4.2) |

### 9.2 What that means for the architecture

1. **The engine choice is a compatibility choice, not a memory choice.** The
   measured direction is that WebKit uses more, and the gap widens with app
   count. Any UI text that implies "WebKit is the light option" is false on this
   evidence.
2. **`Unloaded` must be presented as destructive for both engines.** The only
   measured memory lever destroys page state; there is no soft suspension.
3. **Chromium's lower marginal cost is partly throttling.** Chromium freezes
   background windows; that is also why a Chromium app may not process a
   WebSocket or notification promptly. The lifecycle manager must expose the
   trade-off, not hide it.
4. **Per-app `MemoryPressureSettings` is impossible** (new finding). Tuning it
   would be a single global decision for the WebKit network process, whose effect
   is still unmeasured. It must not be sold as a per-app feature.
5. **Do not design around "unload everything idle".** No activity detection
   exists for calls; the Phase 0.5 safe default — unknown activity ⇒ no automatic
   unload — remains binding.

### 9.3 Measurement plan for Phase 2B

No number in this section is a prediction; these are procedures.

**Method**

- PSS from `/proc/<pid>/smaps_rollup` summed over the process tree, identified by
  the profile marker for Chromium and by the NEXUS subtree for WebKit, plus the
  NEXUS process itself.
- Sample every 2 s; report the median of 3 runs, with min/max; discard the first
  10 s after a load completes (layout/GC tail).
- Same machine, same session, one application open at a time unless the scenario
  says otherwise; no other browser running; screen kept awake.
- Cold launch = browser/NEXUS fully stopped, OS page cache not dropped (desktop
  reality), first load of the day measured separately if needed.
- Warm launch = process alive, window re-presented.

**Scenarios**

| Scenario | Measure | Why |
|---|---|---|
| Cold launch, 1 app, authenticated | time to `Active`, PSS at 10 s / 60 s | baseline for the app |
| Warm reopen | time to window present | real user action |
| Idle 30 min, window hidden | PSS drift | throttling behaviour, no unloading |
| 1 / 3 / 5 apps | total PSS, per-app PSS | reproduce Phase 0.5 shape |
| Switch between apps | focus latency, PSS delta | Chromium freeze/thaw cost |
| Unload → reload (WebKit) | PSS before/after, reload time | reproduce −82 % and the cost |
| Kill web process / browser process | detection latency, state recorded | recovery path |
| Long session, 8 h | PSS trend, leak shape | unattended reliability |

**Acceptance criteria for 2B (testable, not aspirational)**

- Unload recovers ≥ 70 % of the app's PSS on this hardware (Phase 0.5 measured
  82 %), and the app returns to `Active` after reload in ≤ 15 s for a text site.
- A crashed WebKit web process is detected and recorded within 2 s of the signal.
- A dead Chromium process is detected within one poll interval (≤ 2 s).
- No scenario leaves more than one browser tree per application profile.
- Total PSS for 3 WebKit apps stays within 10 % of the Phase 0.5 figure on the
  same machine; a larger gap is a regression to investigate, not to explain away.

---

## 10. Phase 2B implementation plan

Sequenced so each step is reviewable and testable on its own. Steps 1–2 are
headless; 3 onward require a display.

### Step 1 — Schema v2 and profile lifecycle (headless)

Files: `data/migrations/002_profile_integrity.sql`, `src/database/migrations.rs`
(`pre_sql` hook), `src/core/app_registry.rs`, `src/models/profile.rs`.

Acceptance:
- migration applies to a v1 database with rows; version becomes 2;
  `PRAGMA foreign_key_check` empty; a v1 database with an orphan application
  aborts the migration and stays at version 1;
- `create_app` still writes profile + app + preferences in one transaction;
- engine change creates a new profile and leaves the old row orphaned;
- 5 new tests (migration up, orphan abort, engine change, orphan query, FK
  rejection on bad `profile_id`).

### Step 2 — Engine domain types and pure functions (headless)

Files: `src/engine/mod.rs`, `src/engine/probe.rs`, `src/engine/argv.rs`,
`src/error.rs` (`NexusError::Engine`).

Produces: `EngineKind`, `EngineCapabilities`, `EngineProbe`, `RuntimeStatus`,
`RuntimeHandle`, `ProcessIdentity`, `EngineError`, plus two pure functions:
`resolve_engine(requested, probes)` and `chromium_argv(&LaunchSpec) -> Vec<String>`.

Acceptance:
- argv is a `Vec<String>`; no shell; a URL with spaces/quotes/`&`/newlines is
  rejected or passed as one element, never split;
- a name containing `--foo` never reaches argv;
- capability table is data, and `supports(op)` is covered for both engines;
- 8+ unit tests, no GTK required.

### Step 3 — WebKit adapter, profile initialisation

Files: `src/engine/webkit.rs` (the only `use webkit6`), `Cargo.toml`
(`webkit6 = { version = "0.6", features = ["gtk_v4_18", "v2_42"] }`).

Acceptance (graphical):
- opening an app creates `webkit/{data,cache}` and `cookies.sqlite`;
- a cookie set in app A is invisible in app B and survives a NEXUS restart
  (port of the probe in §12.6 as an integration test);
- closing the window destroys the view and the web process disappears from
  `pgrep -P` of NEXUS within 5 s.

### Step 4 — WebKit lifecycle wiring

Files: `src/core/runtimes.rs` (new `RuntimeManager`), `src/ui/app_window.rs`,
`src/core/lifecycle.rs` (the `Error → Launching` edge if approved).

Acceptance:
- `Launching → Active` on first finished load, not before;
- `kill -9 <webkit web process>` produces `Crashed` within 2 s and a working
  "Recover" action that ends in `Active`;
- `Unload` produces `Unloading → Unloaded` only after `TerminatedByApi`;
- `/proc` shows the web process gone after unload and back after reload.

### Step 5 — Chromium adapter

Files: `src/engine/chromium.rs`, `src/engine/track.rs` (poller).

Acceptance:
- discovery finds Chrome and Brave on this machine, and reports `NotInstalled`
  cleanly when `$NEXUS_CHROMIUM_BIN` points at a non-executable;
- launch produces exactly one window whose `_NET_WM_PID` cmdline contains the
  profile path;
- a second launch of the same app reuses the instance (no second process tree);
- `kill -9` of the browser is detected as `Crashed` within 2 s and relaunch works
  with the stale `SingletonLock` present;
- graceful close leaves no process carrying the marker.

### Step 6 — UI integration and capability gating

Files: `src/ui/app_window.rs`, `src/ui/components/app_list.rs`, docs.

Acceptance: an app window either hosts a live view or is **not shown at all** for
external runtimes (no fake placeholder); actions the engine cannot perform are
disabled with a tooltip; the lifecycle state in the dashboard matches the
engine's real state after every step above.

### Step 7 — Shutdown, reattach, reconciliation

Acceptance: NEXUS exit leaves Chromium apps running and records that fact; next
start reattaches a running app (state `Active`, window still exists) instead of
launching a second instance; stale `Active` states with no process become
`Crashed` with an explanatory detail.

### Step 8 — Evidence pass

Run §9.3, write `research/phase-2b/PHASE2B_IMPLEMENTATION_REPORT.md`, with the
same evidence discipline as this report (raw command output, no invented numbers).

Explicitly **out** of 2B: automatic unloading, schedulers, resource monitoring,
DRM workarounds, notification centre, download manager UI, profile backup UI.

---

## 11. Risks, unresolved questions, assumptions

### 11.1 Risks

| # | Risk | Impact | Mitigation |
|---|---|---|---|
| R1 | WebKit storage types other than cookies do not persist without extra configuration | logins survive, app state does not | first graphical test in 2B (§10 step 3) |
| R2 | Chromium on Wayland has no window association | broken per-app identity | launch with `--ozone-platform=x11`, document the trade-off |
| R3 | Closing the last Chromium window may not exit the process | stale "running" state, wrong unload semantics | measure in 2B; treat window-gone + processes as `Idle` |
| R4 | WebKit reload after a crash may not respawn the web process | recovery is a lie | test with `kill -9`; fallback is destroy-and-rebuild the view |
| R5 | The user's own browser shares the binary; a mistaken process match could kill it | data loss for the user | termination requires the profile marker **and** absence of `--type=`; unit-tested matcher |
| R6 | Migration 002 rebuild drops indexes/triggers if it drifts from 001 | silent performance/correctness loss | test compares `sqlite_master` against expected schema |
| R7 | XWayland fidelity (scaling, IME) for external apps | UX papercut | flag is per-app switchable later; measure before deciding |
| R8 | No call detection | automatic unload would break calls | keep "unknown ⇒ never unload"; no scheduler in 2B |

### 11.2 Unresolved questions (each has an owner step)

1. Do localStorage, IndexedDB and service-worker registrations persist across a
   restart with a persistent session and `set_persistent_storage`? (Only cookies
   were proven.) → step 3.
2. Does `reload()` on a crashed WebKit view actually respawn the web process, or
   must the view be rebuilt? → step 4.
3. Does closing the only Chromium app window terminate the browser process? →
   step 5.
4. Does a Chromium app window opened by a *second* launch of the same profile
   still carry `_NET_WM_PID` of the original browser process? (Observed window
   appeared; PID not checked.) → step 5.
5. Does WebKit honour `--class`-equivalent app identity for the taskbar/icon, and
   what does NEXUS need to generate (`.desktop` file) for a native-looking icon?
   → step 6.
6. What is the real effect of global `MemoryPressureSettings` on the Phase 0.5
   baseline? → measurement pass, only if the memory story is revived.
7. Does Widevine work in a fresh Chromium profile without user interaction?
   (Phase 0.5 found none in WebKit; Chromium's component may need a download.) →
   only if DRM apps are in scope.

### 11.3 Assumptions

1. GTK 4.22.4 and libadwaita 1.9.1 stay fixed for 2B; `webkit6` 0.6.x remains
   compatible with `gtk4` 0.11 (it is the combination Phase 0.5 compiled).
2. The user runs a desktop session with a window manager and a D-Bus session bus
   (needed for notifications and for Chromium's integration).
3. Chrome and Brave remain the only Chromium-family candidates on this host.
4. One NEXUS process manages all applications; no per-app NEXUS processes.
5. The user accepts a single 1:1 app↔profile model with no profile sharing.

---

## 12. Final recommendation and gate verdict

### 12.1 Recommendation

Proceed to Phase 2B with the design in §3–§7 and this order:

1. schema v2 + profile lifecycle (no engine code yet),
2. engine domain types + argv builder (headless, fully tested),
3. WebKit adapter with the cookie/persistence test ported as an integration test,
4. WebKit lifecycle (launch, crash, unload, recover),
5. Chromium adapter with process/window tracking,
6. UI integration with capability gating,
7. shutdown/reattach/reconciliation,
8. measurement + report.

Two decisions need explicit sign-off before step 5/6, because they are
user-visible and not reversible by a code change alone:

- **D1: run external Chromium apps under XWayland** (`--ozone-platform=x11`) so
  window↔application association works. Without it, NEXUS cannot focus or track
  a specific external window.
- **D2: add `Error → Launching`** to the lifecycle table, so a failed launch can
  be retried without deleting the application.

### 12.2 Gate criteria

| Criterion | Result | Evidence |
|---|---|---|
| Architecture grounded in the actual Phase 1 code | **Met** | §2 cites `application.rs`, `app_registry.rs`, `window_manager.rs`, `001_initial.sql`, `settings.rs` |
| WebKitGTK 6 APIs verified against installed versions | **Met** | 2.52.6 headers + `webkit6` 0.6.1 sources + compiled Phase 0.5 harness + runtime probes |
| Per-application isolation technically credible | **Met for cookies**, structural for other storage | §4.3, §4.4, §11.2 Q1 |
| Chromium fallback has a concrete process and profile model | **Met** | §5.3–§5.6, measured `_NET_WM_PID`/`WM_CLASS`/`/proc` evidence |
| Engine abstraction avoids leaking engine-specific types | **Met** | §3: `webkit6` confined to `engine::webkit`; domain types are GTK-free |
| Lifecycle and process ownership coherent | **Met** | §7 state table, failure matrix, shutdown policy |
| Security boundaries explicit | **Met** | §8 guarantees vs best effort, threat table, argv and process rules |
| 2B has a sequenced plan with testable acceptance criteria | **Met** | §10, §9.3 |
| No unauthorized implementation changes | **Met** | §12.5 |

### 12.3 Verdict

**CONDITIONAL — recommended for Phase 2B, not a clean PASS.**

The condition is the one the gate defines: several important *behaviours* are
identified but not yet verified on this machine. None of them is an unsupported
API, and none invalidates the design; all of them are the first tests of 2B
(§11.2). The architecture itself depends on nothing that does not exist:

- cookies are isolated and persist (measured),
- Chromium windows are identifiable and processes trackable (measured),
- WebKit crash/unload signals exist in the installed headers and bindings,
- and the missing pieces are storage-type persistence, crash recovery semantics
  and Chromium window-exit semantics — all observable in a test, not assumptions
  in the design.

A clean PASS would require those three behaviours measured now, which would mean
implementing runtime code in a phase that forbids it. Reporting PASS on the
strength of the document alone would be exactly the failure mode the gate
warns about.

### 12.4 Files changed

| Path | Change |
|---|---|
| `nexus/research/phase-2a/PHASE2A_ARCHITECTURE_REPORT.md` | new (this report) |

No source file, `Cargo.toml`, `Cargo.lock`, migration, database, UI file or
Phase 0 / 0.5 / 1.1 research document was modified. `git status` was clean apart
from this untracked report; no commit was created.

### 12.5 Confirmation that no implementation work was started

- No `webkit6` dependency added; no `use webkit6` anywhere in `src/`.
- No engine module, trait, adapter or process-spawning code exists in the tree.
- No Chrome or Brave process was launched by NEXUS; the only browser launches
  were two disposable probes under `/tmp` with throwaway profiles, killed and
  deleted afterwards (verified: no process carries the probe markers).
- No migration was written or applied; the live database was not opened.
- No GTK UI code was touched.

### 12.6 Verification evidence (commands actually run)

```bash
# versions
pkg-config --modversion webkitgtk-6.0 javascriptcoregtk-6.0 gtk4 libadwaita-1 sqlite3
# → 2.52.6, 2.52.6, 4.22.4, 1.9.1, 3.46.1

# headers
grep -E '^webkit_network_session_|^webkit_website_data_manager_' \
  /usr/include/webkitgtk-6.0/webkit/WebKitNetworkSession.h \
  /usr/include/webkitgtk-6.0/webkit/WebKitWebsiteDataManager.h
grep -rn 'webkit_web_view_new_with' /usr/include/webkitgtk-6.0   # → no matches

# bindings (already on disk from Phase 0.5)
ls ~/.cargo/registry/src/*/webkit6-0.6.1/src/auto/web_view.rs
# Session/WebView construct properties, signals, capability methods listed in §4

# runtime isolation probe (WebKitGTK 6, two sessions)
cd /tmp/nexus-2a/cookie-probe && cargo build --offline
DISPLAY=:99 ./target/debug/cookie-probe write   # A sees cookie, B sees []
DISPLAY=:99 ./target/debug/cookie-probe read    # after restart A sees cookie, B sees []

# Chromium app-mode probe (throwaway profile, nested X server)
google-chrome --app=about:blank --user-data-dir=/tmp/nexus-2a/p3 --class=nexus-probe \
  --no-first-run --no-default-browser-check --ozone-platform=x11
xprop -id 0x200002 WM_CLASS _NET_WM_PID
# → "google-chrome (/tmp/nexus-2a/p3)", "nexus-probe"; 1043585
# → /proc/1043585/cmdline contains --user-data-dir=/tmp/nexus-2a/p3
# 14–17 processes carry the profile marker; kill -9 → window gone, stale SingletonLock;
# relaunch on the same profile → window back (14 processes)

# cleanup verification
pgrep -af 'Xephyr|user-data-dir=/tmp/nexus-2a'   # → nothing
```

Probe sources are outside the repository at `/tmp/nexus-2a/cookie-probe` (Rust)
and `/tmp/nexus-2a/probe.sh`; they are disposable and were not committed.

---

## Appendix A — Mapping of the Phase 2A brief to this report

| Brief section | Where |
|---|---|
| 4 Engine abstraction | §3 |
| 5 WebKitGTK 6 feasibility | §4 |
| 6 Chromium fallback | §5 |
| 7 Profile architecture | §6 |
| 8 Lifecycle and process ownership | §7 |
| 9 Security | §8 |
| 10 Resource and performance | §9 |
| 11 Testing strategy | §9.3, §10 |
| 12 Deliverables | this document |
| 13 Authorization boundaries | §12.4, §12.5 |
| 14 Gate criteria | §12.2, §12.3 |

