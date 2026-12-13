# NEXUS M10.1 — Execution Report

Date: 2026-12-12
Phase: Ubuntu 24.04 compatibility, database downgrade protection, desktop
integration.
Authorization: bounded remediation and documentation. No `.deb`, no package
installation, no system package on the host, no commit.

## 1. Initial Git state

Recorded before any change:

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| `git status --porcelain` entries | 48 |
| Staged files | 0 |
| Host | Ubuntu 26.04.1 LTS, x86_64 |
| rustc / cargo | 1.93.1 |
| Docker | available (`/var/lib/docker` on a separate 62 GB filesystem) |

The reported state matched. Every pre-existing modified and untracked file was
kept.

## 2. GTK / libadwaita feature-floor investigation

### 2.1 What set the old floors

`nexus/Cargo.toml` requested `gtk4` with feature `v4_18` and `libadwaita` with
feature `v1_9`. The `*-sys` crates turn those features into `pkg-config`
requirements:

| Crate | Feature | `pkg-config` requirement |
|---|---|---|
| `gtk4-sys` 0.11.5 | `v4_18` | `gtk4 >= 4.18` |
| `libadwaita-sys` 0.9.2 | `v1_9` | `libadwaita-1 >= 1.9` |

The feature is chained (`v4_18` implies `v4_16` …); nothing in the source used
`gtk::` APIs newer than 4.14, but the manifest made the build fail on Noble.

### 2.2 Measured proof that the old floors blocked Noble

In a real Ubuntu 24.04 container with GTK 4.14.5 and libadwaita 1.5.0:

```
error: failed to run custom build command for `gdk4-sys v0.11.5`
  Package 'gtk4' has version '4.14.5', required version is '>= 4.18'
...
error: failed to run custom build command for `libadwaita-sys v0.9.2`
  Package 'libadwaita-1' has version '1.5.0', required version is '>= 1.9'
```

Both requirements were real; lowering one alone is not enough.

### 2.3 Lowest defensible floors

| Test on Noble packages | Result |
|---|---|
| `v1_5` | compiles |
| `v1_4` | fails: `adw::Dialog`, `adw::AlertDialog`, `adw::PreferencesDialog` are not in the binding |
| `v4_14` | compiles |
| `v4_12` (with `v1_5`) | compiles |

- **libadwaita 1.5 is genuinely required.** The source uses `adw::Dialog`,
  `adw::AlertDialog` and `adw::PreferencesDialog`, all 1.5 APIs.
- **GTK 4.14 is not required by the source**, but it is the version Noble ships
  and therefore the supported floor. It is set deliberately: a lower floor would
  advertise compatibility with distributions this project does not support.

## 3. Manifest change

Two lines in `nexus/Cargo.toml`, both the normal and the dev-dependency block:

```diff
-gtk = { ..., features = ["v4_18"] }
-adw = { ..., features = ["v1_9"] }
+gtk = { ..., features = ["v4_14"] }
+adw = { ..., features = ["v1_5"] }
```

The comment above the block now states why. `nexus/Cargo.lock` is unchanged
(`git diff --stat nexus/Cargo.lock` is empty); no dependency version moved.

## 4. Noble build environment and evidence

Ubuntu 24.04 container, packages from the Noble archive:

| Component | Version |
|---|---|
| GTK 4 | 4.14.5 |
| libadwaita | 1.5.0 |
| WebKitGTK 6.0 | 2.52.6 |
| Rust | 1.93.1 (rustup, `rust-version = 1.92`) |

Noble's packaged `rustc` (1.75) is too old for `rust-version = 1.92`, so rustup
was used inside the container. This is a toolchain requirement for building, not
for running.

| Command | Result |
|---|---|
| `cargo check --locked --all-targets` | pass (1 m 10 s) |
| `cargo build --locked` | pass (57 s) |
| `cargo test --locked --lib --test database_tests --test registry_tests --test profile_tests --test lifecycle_tests --test webkit_tests` | 159 + 27 + 8 + 5 + 15 + 8 passed |
| `cargo test --release --locked` (same targets) | 158 + 27 + 8 + 5 + 15 passed |
| `cargo test --locked --test chromium_tests` | 6 of 8 passed; the 2 failures are host-tool tests that need Chrome/Brave installed, which the container does not have. Both pass on the development host. |

The graphical suites (`webkit_graphical`, `chromium_graphical`) were **not** run
on Noble: they need a live X display, which the container does not have.

## 5. Native dependency verification

`ldd` on the Noble-built binary: every library resolves, **0 "not found"**.
Direct requirements include `libwebkitgtk-6.0.so.4`, `libgtk-4.so.1`,
`libadwaita-1.so.0`, `libsoup-3.0.so.0`, `libsqlite3.so.0`, `libglib-2.0.so.0`.
The highest `GLIBC_` symbol version is **2.39**, which is Noble's glibc.

Host release binary after the change: 2,745,408 bytes, stripped, PIE.

## 6. Database downgrade protection — design

`src/database/migrations.rs`:

- `SUPPORTED_SCHEMA_VERSION` is derived from the `MIGRATIONS` list in a `const
  fn`, so appending a migration raises the floor automatically.
- `verify_supported(connection)` reads `PRAGMA user_version` and returns
  `SchemaTooNew` when it is greater than the supported version, and
  `SchemaUnreadable` when it is negative or cannot be read.
- `run()` calls `verify_supported` first, so a raw connection is refused too.

`src/database/connection.rs`:

- `open()` now verifies the schema **before** `PRAGMA foreign_keys`,
  `busy_timeout` and `journal_mode`. WAL is persistent, so switching it on a
  database from a newer build would already change the file. Reading
  `user_version` does not.

`src/error.rs`: two new variants with user-facing text that names both versions
and tells the user what to do. `main.rs` already prints any `NexusError` to
stderr; no new UI path was added.

Nothing is deleted, recreated or downgraded. Directories (`profiles/`,
`downloads/`, `icons/`, `logs/`) are still created by `Paths::ensure()` before
the database is opened; this does not touch the database.

## 7. New database tests

Ten tests were added to `nexus/tests/database_tests.rs` (file now 27 tests):

| Requirement | Test |
|---|---|
| fresh database | `a_fresh_database_has_version_zero_and_migrates_to_the_supported_version` |
| current schema accepted | `a_database_at_the_supported_version_is_accepted_unchanged` |
| older schema migrates | `an_older_supported_schema_migrates_normally_from_disk` |
| newer schema refused | `a_newer_schema_is_refused_before_any_migration` (open **and** `run_migrations` on a raw connection) |
| byte-for-byte unchanged | `a_newer_schema_is_left_byte_for_byte_unchanged` (also asserts no `-wal`/`-shm`) |
| no writes on refusal | `a_refused_newer_schema_records_no_version_or_tables` |
| corrupt metadata | `an_unreadable_schema_version_is_reported_explicitly` |
| negative version | `a_negative_schema_version_is_refused_as_unreadable` |
| retry after replacement | `a_supported_database_replaced_after_a_refusal_opens_normally` |
| floor follows the list | `the_supported_schema_version_follows_the_migration_list` |

### End-to-end check with the real release binary

- Newer database (version 4): exit 1, message
  `database schema version 4 is newer than version 3, ... The database was not
  modified.`, SHA-256 of the file identical before and after, no `-wal`/`-shm`.
- Fresh database: migrations 1, 2, 3 applied, `schema_version=3`, process kept
  running until the timeout killed it.
- Corrupt file: exit 1, `database schema version cannot be read: file is not a
  database; NEXUS did not modify the database`, file bytes unchanged.

## 8. Desktop integration resources

| File | Purpose |
|---|---|
| `nexus/data/desktop/io.github.kaderraji.Nexus.desktop` | launcher entry |
| `nexus/data/desktop/io.github.kaderraji.Nexus.metainfo.xml` | AppStream metadata |
| `nexus/data/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg` | application icon |

- ID `io.github.kaderraji.Nexus` equals the GApplication ID in
  `src/application.rs`, so GNOME matches window and launcher.
- `Exec=nexus`, `Terminal=false`, `Categories=Utility;`, `StartupNotify=true`.
  No working directory, no relative path.
- Single instance is handled by GApplication (`register()`/`is_remote()`), not by
  the desktop entry; no `DBusActivatable` is declared because there is no D-Bus
  service file.
- The icon is original vector artwork: a rounded plate with a window frame, a
  title bar and one loaded pane. No third-party asset is used.
- Metainfo: id, name, summary, description, `developer` (the same
  `io.github.kaderraji` namespace as the ID), `project_license` MIT (from
  `nexus/LICENSE`), launchable, `provides` binary, categories, keywords, one
  release entry. No publisher, website or contact address was invented.

## 9. Resource validation

| Check | Result |
|---|---|
| `desktop-file-validate` | passes, no output |
| `appstreamcli validate --no-net` | XML valid; one **warning**: `url-homepage-missing` (exit 3) |
| SVG XML well-formedness | passes |
| SVG rendering (librsvg) | renders at 128 px and 16 px; both were inspected and are legible |
| Icon discovery after installation | **not verified** — needs an installed package |
| Launcher behaviour independent of the repo | **not verified** — needs an installed package |

The missing homepage URL is a project-identity decision, not a packaging step.
This report does not invent one.

## 10. Filesystem and data-preservation findings

- Paths come from the `directories` crate and the XDG variables; no absolute
  path and no `current_dir()`/`current_exe()` call exists in `src/`.
- Database, profiles, downloads, icons and logs live under
  `$XDG_DATA_HOME/nexus`; settings under `$XDG_CONFIG_HOME/nexus`; cache under
  `$XDG_CACHE_HOME/nexus`.
- Nothing is written beside the executable or into the working directory. This
  was re-confirmed by the release-binary runs above, which created files only
  under the redirected XDG roots.
- No user data was relocated and the data model did not change.
- No violation was found, so no architectural stop was needed.

## 11. Runtime regression

| Suite | Where | Result |
|---|---|---|
| headless: 159 lib + 8 chromium + 27 database + 8 registry + 5 profile + 15 lifecycle + 8 webkit | Ubuntu 26.04 host | all pass (230) |
| `make check` | Ubuntu 26.04 host | exit 0; `fmt`/`clippy` skipped (not installed), script lint OK |
| `webkit_graphical --ignored` | host, `DISPLAY=:0` | 25 test(s) passed |
| `chromium_graphical --ignored` | host, `DISPLAY=:0` | all tests passed; no stray browser left |
| headless suites | Ubuntu 24.04 container | pass (above) |
| graphical suites | Noble | not run (no display) |

Single-instance ownership, coordinator-only persistence, receipts, tokens,
WebKit isolation, Chromium attribution and download cancellation were not
touched; their tests are in the suites above and pass.

## 12. Remaining packaging blockers

1. No `debian/` directory; the `.deb` is not generated (out of scope here).
2. No clean Noble install; icon discovery and launcher behaviour stay unverified
   until then.
3. AppStream warning `url-homepage-missing`.
4. Building needs Rust 1.92+, not the Noble package.
5. No release build of the graphical suites on Noble.

## 13. Final Git state

| Item | Initial | Final |
|---|---|---|
| Branch | `feat/phase-1-foundation` | same |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` | same |
| Staged files | 0 | 0 |
| Worktree entries | 48 | 59 |

Modified by this phase: `nexus/Cargo.toml`, `nexus/src/database/migrations.rs`,
`nexus/src/database/connection.rs`, `nexus/src/database/mod.rs`,
`nexus/src/error.rs`, `nexus/tests/database_tests.rs`,
`nexus/docs/DATABASE.md`, `nexus/docs/ARCHITECTURE.md`, `docs/STATUS.md`.
New: the three desktop resources, `M10_1_EXECUTION_REPORT.md`,
`M10_1_DISTRIBUTION_READINESS.md`.

Nothing was staged, committed, pushed, stashed, reset, rebased or rewritten. The
user's real database was not opened.

One untracked directory is **not** from this phase: an `audit/` folder with 18
Markdown files appeared at the repository root at 10:11 while this work was
running. It was not created, modified or removed here and is left in place. This
report does not describe its author or contents.

## 14. Verification map

**Verified on Ubuntu 24.04 (container, real Noble packages):** `check
--all-targets`, `build`, headless tests in debug and release, `ldd` resolution,
the old floors failing and the new floors compiling.

**Verified on Ubuntu 26.04 (development host):** `make check`, 230 headless
tests, 25 WebKitGTK graphical tests, the full Chromium graphical suite, the
desktop/AppStream/icon validation tools, and the end-to-end database behaviour
of the release binary.

**Verified only on the development machine:** everything listed in the previous
paragraph that needs a display or a browser.

**Not verified:** `.deb` build and install, launcher and icon discovery after
installation, graphical suites on Noble, AppStream without the homepage warning.

## 15. Gate verdict

**CONDITIONAL.**

Noble compatibility is demonstrated with real Noble packages, not inferred. The
downgrade protection is implemented, tested and confirmed end-to-end on the
shipped binary. The desktop resources exist and the desktop entry validates.

The gate is not READY because two specific gaps remain: `appstreamcli` still
reports `url-homepage-missing`, and nothing in this phase proves that the
installed launcher, icon and AppStream data behave correctly in a real GNOME
session — that needs the `.deb` and a clean install, which this phase forbids.
Both gaps are bounded and belong to packaging.

## 16. Environment note

The host `/tmp` is a 2 GB tmpfs and was full at the start of the phase, which
broke the command broker. Space was freed by truncating an old build log and by
removing a temporary copy; the build then ran inside Docker on its own
filesystem. No project file was affected.
