# Phase 0.5 — Toolchain Report

Facts about the Rust toolchain and the exact crate graph that was actually
built. All versions below are from `cargo build` output and `rustc --version`,
not from documentation.

---

## 1. Compiler

| Item | Value |
|---|---|
| `rustc` | 1.93.1 (01f6ddf75 2026-02-11), Ubuntu source-tarball build |
| `cargo` | 1.93.1 (083ac5135 2025-12-15) |
| Edition used | 2021 |
| Toolchain source | Ubuntu 26.04 repository (`rustc-1.93`, `cargo-1.93`) |
| `rustup` | not installed, not used |

The distro toolchain was sufficient. No rustup, no nightly, no toolchain switch.

---

## 2. Resolved dependency graph (actual build)

From `cargo build --release`:

| Crate | Resolved version |
|---|---|
| `gtk4` | **0.11.5** |
| `libadwaita` | 0.9.2 (declared in Phase 0 plan; **not used** by the harness) |
| `webkit6` | **0.6.1** |
| `glib` | **0.22.11** |
| `gio` | **0.22.11** |
| `gtk4-sys` | 0.11.5 |
| `gdk4` / `gsk4` | 0.11.5 |
| `pango` / `cairo-rs` / `gdk-pixbuf` | 0.22.x |
| `soup3` | 0.9.0 |
| `javascriptcore6` | 0.6.0 |
| `serde_json` | 1.x |

`libadwaita` was intentionally left out of the harness: the brief permits it
"if needed", and a benchmark window needs no Adwaita widgets. Production NEXUS
will need it.

---

## 3. Three concrete API/version problems found while building

These are real integration findings, relevant to Phase 1.

### 3.1 `webkit6` needs a GTK version feature, or it will not compile

First build failed:

```
error[E0425]: cannot find type `Accessible` in crate `gtk`
  --> webkit6-0.6.1/src/auto/web_view.rs:27
```

Cause: `gtk::Accessible` is gated behind gtk4's `v4_10` feature:

```rust
#[cfg(feature = "v4_10")]
mod accessible;
pub use self::accessible::Accessible;
```

`webkit6` declares `@implements gtk::Accessible` unconditionally, so building
it against a `gtk4` with only default features fails.

**Fix applied:** enable a GTK version feature on both crates:

```toml
gtk    = { package = "gtk4", version = "0.11", features = ["v4_18"] }
webkit6 = { version = "0.6", features = ["gtk_v4_18"] }
```

`v4_18` is safe here because the system GTK is 4.22.4.

**Phase 1 implication:** the `Cargo.toml` in the Phase 0 brief as written will
**not compile**. It needs `features = ["v4_18"]` on `gtk4` (or whichever GTK
version feature the project targets) and the matching `webkit6` feature.

### 3.2 `gtk::main` / `gtk::main_quit` do not exist in gtk4-rs

```
error[E0425]: cannot find function `main_quit` in crate `gtk`
error[E0425]: cannot find function `main` in crate `gtk`
```

gtk4-rs has no `gtk::main()`. The GLib loop must be driven explicitly:

```rust
let main_loop = glib::MainLoop::new(None, false);
glib::timeout_add_seconds_local_once(hold, move || { /* ... */ l.quit(); });
main_loop.run();
```

(or use `gtk::Application::run`, which the harness avoided to keep window
creation explicit for measurement).

**Phase 1 implication:** the event-loop bootstrap must be written against
`glib::MainLoop` / `gtk::Application`, not ported from GTK3 examples.

### 3.3 `WebContext` is not the storage-isolation unit in WebKitGTK 6

`WebContextBuilder` exposes **only** `memory_pressure_settings` and
`time_zone_override`. There is no `website_data_manager` setter, and
`WebContext::new()` takes no arguments.

```
error[E0599]: no method named `website_data_manager`
              found for struct WebContextBuilder
```

In WebKitGTK 6 the isolation unit is **`NetworkSession`**, which accepts
`data_directory`, `cache_directory` and `is_ephemeral`:

```rust
let session = webkit6::NetworkSession::builder()
    .data_directory(&data_dir)
    .cache_directory(&cache_dir)
    .is_ephemeral(false)
    .build();
let view = webkit6::WebView::builder().network_session(&session).build();
```

**Phase 1 implication:** per-app profile isolation must be implemented with
`NetworkSession`, not `WebsiteDataManager` + `WebContext` as older WebKitGTK
documentation and Phase 0's architectural sketch implied. This is a genuine
API-generation change and a place where copying pre-6.0 examples would fail.

---

## 4. `sysinfo` MSRV conflict (from Phase 0, still relevant)

| `sysinfo` version | MSRV |
|---|---|
| 0.40.x | **1.95** |
| 0.39.x | **1.95** |
| 0.38.x | **1.88** |

Toolchain is 1.93.1, so `sysinfo` must stay pinned at **0.38** unless rustup
with a ≥1.95 toolchain is introduced. Not exercised in Phase 0.5 (the harness
does not use `sysinfo`; measurement was done in Python).

---

## 5. Build timing and size

| Item | Value |
|---|---|
| Cold build (all crates + sys-crates) | several minutes on 4C/8T |
| Incremental rebuild after harness edits | well under a minute |
| Final release binary | **678,136 bytes** (≈ 662 KiB) |
| `CARGO_TARGET_DIR` | inside the project (avoided the 12 GiB `/` partition) |
| Cargo registry location | `/home/derka/freebuff3/.cargo/registry` (inherited `CARGO_HOME`) |

The tiny final binary is worth noting: a Rust GTK4/WebKit host adds a
negligible executable footprint compared with the 93 MB WebKit shared library
it links against.

---

## 6. Toolchain verdict

| Requirement | Status |
|---|---|
| Rust ≥ 1.92 | ✅ 1.93.1 |
| GTK4 bindings compile | ✅ after enabling `v4_18` |
| WebKitGTK 6 bindings compile | ✅ `webkit6 0.6.1` |
| GLib main loop usable | ✅ via `glib::MainLoop` |
| No unsafe/threading hacks needed | ✅ harness is 100% safe Rust, single-threaded |

**The toolchain works. Three API-level corrections are mandatory before Phase 1
writes its `Cargo.toml` and event loop.**
