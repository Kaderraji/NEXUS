# NEXUS

A native Linux application manager for independent web applications. NEXUS keeps
one native window per web app, isolated profile metadata per app, and an explicit
lifecycle record — without forcing every site into one renderer.

**Phase 1 status: native foundation only.** There is no browser engine, no
website loading, no URL installation workflow, and no suspension. The windows
are native placeholders that display stored metadata.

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
  ui/             dashboard, app window, settings, add dialog, components
data/migrations/  embedded SQL migrations
tests/            database, lifecycle and registry integration tests
```

GTK objects never leave the GLib main context; there is no async runtime and no
`unsafe`. See `docs/ARCHITECTURE.md` for the boundaries and `docs/DATABASE.md`
and `docs/LIFECYCLE.md` for the model.

## Prerequisites

Verified on Ubuntu 26.04.1:

- `rustc` / `cargo` 1.93.1 (distribution package, no rustup)
- GTK 4.22.4 and libadwaita 1.9.1 development files
- SQLite 3.46.1 development files (the system library is used; no bundled build)

```bash
sudo apt install rustc cargo libgtk-4-dev libadwaita-1-dev libsqlite3-dev
```

## Build, run, test

```bash
cargo build --locked            # debug build
cargo run --locked              # launch the application
cargo test --locked             # 21 integration tests + unit tests
cargo build --release --locked  # optimised binary
```

From the repository root, `make check` runs the research harness build as well
as this application's build and tests.

`cargo fmt --check` and `cargo clippy` are part of the Phase 1 acceptance gate
but **cannot run on this machine**: the distribution toolchain ships neither
`rustfmt` nor `clippy`.

## Data locations

| Path | Contents |
|---|---|
| `~/.local/share/nexus/nexus.db` | SQLite database |
| `~/.local/share/nexus/profiles/` | Reserved for future engine profiles (not created per app) |
| `~/.local/share/nexus/logs/nexus.log` | Structured log |
| `~/.config/nexus/settings.toml` | Startup intent, theme, log level |
| `~/.cache/nexus/` | Cache directory (empty in Phase 1) |

`RUST_LOG` overrides the stored log level.

## Current limitations

- No WebKitGTK and no Chrome/Brave launching. `BrowserEngine` is metadata only.
- No installation from a URL beyond storing a validated `http`/`https` address.
- No suspension, unloading or resource scheduling: the state machine exists and
  is tested, but nothing drives it automatically.
- No notifications, media, downloads or clipboard integration.
- Startup restoration is a stored preference that nothing acts on yet.

## Licence

MIT — see `LICENSE`.
