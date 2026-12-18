# NEXUS

A native Linux application manager for independent web applications. NEXUS keeps
one native window per web app, isolated profile metadata per app, and an explicit
lifecycle record — without forcing every site into one renderer.

**Phase 2B.3 status: WebKitGTK 6 + external Chromium.** An application registered
with the WebKit engine opens in a real native window with its own
`WebKitNetworkSession`, persistent profile, cookie jar and web process. An
application registered with the Chromium engine opens in an installed Google
Chrome or Brave window (`--app`, `--ozone-platform=x11`) with its own
`--user-data-dir`, and NEXUS attributes that window through X11 and tracks its
lifecycle. Website data is isolated per application and survives restarts in both
engines. Load failures, web-process crashes and browser crashes are recorded in
the lifecycle and recover explicitly. Chromium is never embedded, its profile is
never the user's, and NEXUS never terminates a browser. There is no suspension.

## Why it is not a "memory saver"

Phase 0.5 measured a native GTK4 + WebKitGTK 6 host at **1439 MiB** mean PSS for
five apps against Chrome's **968 MiB**. WebKitGTK is heavier here, not lighter.
The value of NEXUS is *control*: per-app engine choice, isolated storage, and an
on-demand unload that reclaims ~82 % of an app's memory at the cost of a full
reload. The research record is in `../nexus/research/` and is not modified.

## Architecture

```
src/
  main.rs         thin binary; all logic lives in the library
  lib.rs          module tree (library target, so tests can import it)
  application.rs  startup, AppContext, theme
  core/           registry, lifecycle state machine, events, window manager
  database/       connection, migrations, repositories
  models/         AppConfig, Profile, AppPreferences, validation
  config/         XDG paths, settings.toml
  logging/        tracing to stderr and a log file
  profiles.rs     profile layout, owner.json, permissions, inspection
  webkit.rs       WebKitGTK session/view, persistent storage, runtime events
  chromium/       discovery, app-mode launch, /proc identity, X11 attribution
  ui/             dashboard, browser window, settings, add dialog, components
data/migrations/  embedded SQL migrations
tests/            database, lifecycle, profile, webkit and graphical tests
```

GTK objects never leave the GLib main context; there is no async runtime and no
`unsafe`. See `docs/ARCHITECTURE.md` for the boundaries and `docs/DATABASE.md`
and `docs/LIFECYCLE.md` for the model.

## Prerequisites

Verified on Ubuntu 26.04.1:

- `rustc` / `cargo` 1.93.1 (distribution package, no rustup)
- GTK 4.22.4 and libadwaita 1.9.1 development files
- WebKitGTK 6 (2.52.6) development files
- SQLite 3.46.1 development files (the system library is used; no bundled build)
- `x11-utils` (`xwininfo`, `xprop`) for Chromium window attribution
- optionally Google Chrome or Brave Browser, already installed; NEXUS never
  installs, updates or downloads a browser

```bash
sudo apt install rustc cargo libgtk-4-dev libadwaita-1-dev libwebkitgtk-6.0-dev libsqlite3-dev x11-utils
```

## Build, run, test

```bash
cargo build --locked            # debug build
cargo run --locked              # launch the application
cargo test --locked             # 117 headless unit + integration tests
cargo build --release --locked  # optimised binary
```

Graphical integration tests need a display and are opt-in:

```bash
DISPLAY=:98 GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1 \
  cargo test --test webkit_graphical -- --ignored --test-threads=1 --nocapture
DISPLAY=:98 \
  cargo test --test chromium_graphical -- --ignored --test-threads=1 --nocapture
```

From the repository root, `make check` runs the research harness build as well
as this application's build and tests. `cargo fmt --check` and `cargo clippy`
are part of the gate; the distribution toolchain does not install them, so
`make check` prints an explicit skip when they are absent.

## Data locations

| Path | Contents |
|---|---|
| `~/.local/share/nexus/nexus.db` | SQLite database |
| `~/.local/share/nexus/profiles/<uuid>/` | Per-application profile (`owner.json`, plus `webkit/` or `chromium/` engine data) |
| `~/.local/share/nexus/logs/nexus.log` | Structured log |
| `~/.config/nexus/settings.toml` | Startup intent, theme, log level |
| `~/.cache/nexus/` | Cache directory |

`RUST_LOG` overrides the stored log level.

## Current limitations

- `Auto` resolves to WebKit at launch; the Chromium engine must be chosen
  explicitly per application.
- Chromium runs externally: window attribution needs X11/XWayland and `x11-utils`,
  native Wayland windows cannot be attributed, and NEXUS cannot close, focus or
  terminate a browser window. Permissions and popups follow that browser's own
  settings for the profile.
- WebKit permissions, popups, downloads and file uploads are refused by policy.
  There is no permission or download UI.
- No automatic unloading, scheduler or resource policy. Closing a WebKit window
  is the only unload path; a Chromium window that closes while its browser keeps
  running is `Idle`, and deleting a Chromium application does not close its
  window.
- No profile deletion, backup, restore or cross-engine migration.
- Service-worker registration persistence and isolation are verified for WebKit;
  offline interception and Chromium service workers are not.
- Startup restoration is a stored preference that nothing acts on yet.

## Licence

MIT — see `LICENSE`.
