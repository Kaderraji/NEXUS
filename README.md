# NEXUS

NEXUS is a native Linux desktop application manager for independent web
applications. It gives each application one window and its own profile, and it
records an explicit lifecycle instead of forcing every site into one renderer.

**Project status: release-candidate engineering, not a published release.**
There is no published package, no APT repository and no release download. See
[Installation status](#installation-status) and [Release notes](CHANGELOG.md).

## Runtime architecture

NEXUS is a Rust application with a GTK4 + libadwaita shell and a SQLite
database. It runs as a single instance per data directory and keeps a lifecycle
history for every application.

Each application is registered with one engine:

- **WebKitGTK 6 (embedded).** NEXUS opens a native window with its own
  `WebKitNetworkSession`, `WebView`, persistent profile, cookie store and web
  process. The engine module reports load and process events to the lifecycle
  coordinator. There is no suspend-with-state operation: the only way to reclaim
  a WebKit runtime is to end its web process, which loses page state until a
  reload.
- **Chromium family (external).** NEXUS launches an installed Google Chrome or
  Brave with `--app` and a dedicated `--user-data-dir`, then observes the window
  through X11 (`xwininfo`/`xprop`). It never embeds Chromium, never opens the
  user's normal browser profile and never terminates a browser. Window
  attribution needs an X11 session and `x11-utils`; native Wayland windows are
  not attributed.

`Auto` resolves to WebKit at launch. The Chromium brand is chosen explicitly per
application and is not silently replaced.

## Profile isolation

Every application has its own profile directory with `0700` permissions and its
own engine data layout. WebKit and Chromium data directories are not
interchangeable and are never shared between applications. Website data
(cookies, `localStorage`, IndexedDB) is isolated per application and persists
across restarts in both engines. User data lives under `$XDG_DATA_HOME/nexus`
(`~/.local/share/nexus` by default); removing the package does not touch it.

## Platform boundaries

The supported target is Ubuntu on x86_64 with:

- Ubuntu 24.04 LTS (Noble): package build, install, launch and lifecycle
  verified in clean Noble containers and in the hosted compatibility job.
- Ubuntu 26.04: development, unit tests and graphical test host, and a hosted
  CI runner.

The graphical tests and the package lifecycle run on X11 (Xvfb or a live X
display). GNOME Shell integration, the application grid, icon association and
native Wayland window attribution are **unverified**. Other distributions,
architectures and desktop environments are untested.

There is no memory-saving claim. Phase 0.5 measured the native WebKitGTK host as
heavier than Google Chrome at the same number of applications (1439 MiB vs
968 MiB mean PSS at five apps). The value of NEXUS is control: per-application
engine choice, isolated storage and an explicit lifecycle.

## Installation status

Nothing is published or distributed. To try the code, build it from a checkout:

```sh
# Development packages for Ubuntu 24.04 / 26.04
sudo apt-get install build-essential pkg-config libgtk-4-dev libadwaita-1-dev \
    libwebkitgtk-6.0-dev libsqlite3-dev libx11-dev

# Build, unit tests and release-tooling tests
make check
```

The package builder and the release tooling are documented in
[nexus/packaging/README.md](nexus/packaging/README.md). Two candidate versions
exist only as local engineering artifacts:

- `0.1.0-5` is a local, unsigned test candidate. It is not published, has no
  public artifact and was built on Ubuntu 26.04.
- `0.1.0-4` is an earlier, historical release candidate with tag `v0.1.0-4`.
  It is not published either.

A package upload, repository, signing key and release authorization do not
exist yet. Do not expect a download link.

## Project maturity and governance

The runtime, packaging and CI work is tested, but this repository has not
completed an independent review or a public release. Pull request #1 remains
open and unmerged. The standing rule is no merge without an independent review;
a single-maintainer exception has not been granted.

Continuous integration has five jobs: `lint`, `unit`, `packaging`,
`noble-compatibility` and `graphical-webkit`. See
[docs/STATUS.md](docs/STATUS.md) for the current evidence and open blockers, and
[docs/MEMORY.md](docs/MEMORY.md) for engineering handoff notes.

## License

MIT. See [LICENSE](LICENSE).
