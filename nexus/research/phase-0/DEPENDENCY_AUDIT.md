# NEXUS — Phase 0 Dependency Audit

**Method:** every version below was verified either against the local package
database (`apt-cache policy`, `dpkg -l`, `pkg-config`) or against the live
crates.io registry API on 2026-12-09. **Nothing was installed.** Where a value
comes from a registry query rather than a local build, it is labelled.

---

## 1. Verification status legend

| Mark | Meaning |
|---|---|
| ✅ VERIFIED | Confirmed present/available on this machine by command |
| ⚠️ CONDITIONAL | Available but with a caveat or required adjustment |
| ❌ BLOCKED | Cannot be satisfied without an install or a design change |
| 🔍 UNTESTED | Plausible but not verified — no toolchain to compile with |

---

## 2. Rust toolchain

| Item | Status | Detail |
|---|---|---|
| `rustc` | ❌ BLOCKED | not installed |
| `cargo` | ❌ BLOCKED | not installed |
| `rustup` | ❌ BLOCKED | not installed |
| Distro `rustc` candidate | ✅ VERIFIED | **1.93.1ubuntu1** |
| Distro `cargo` candidate | ✅ VERIFIED | **1.93.1ubuntu1** |
| Distro `rustup` candidate | ✅ VERIFIED | 1.27.1-8 |

**Decision point for Phase 1:** distro `rustc` 1.93.1 vs `rustup` toolchain.
The distro toolchain is sufficient for the crate set *if* `sysinfo` is pinned to
0.38 (see §4). `rustup` gives newer compilers and `rust-toolchain.toml`
pinning, at the cost of a second toolchain install and ~1.5 GiB of disk.

**No Cargo.toml was created in Phase 0**, per the phase rules.

---

## 3. Native libraries required by the crate set

The `gtk4`, `libadwaita` and `webkit6` crates are `-sys` bindings: they run
`pkg-config` at build time and fail if the `.pc` files are missing.

| Crate | `pkg-config` module required | Installed runtime | Installed dev | Repo candidate |
|---|---|---|---|---|
| `gtk4` | `gtk4` | ✅ 4.22.4 | ❌ | ✅ `libgtk-4-dev` 4.22.4+ds-0ubuntu0.2 |
| `libadwaita` | `libadwaita-1` | ✅ 1.9.1 | ❌ | ✅ `libadwaita-1-dev` 1.9.1-0ubuntu0.2 |
| `webkit6` | `webkitgtk-6.0` | ✅ 2.52.6 | ❌ | ✅ `libwebkitgtk-6.0-dev` 2.52.6-0ubuntu0.26.04.2 |
| `rusqlite` (`bundled`) | — (compiles SQLite from source) | n/a | n/a | needs `cc` (gcc 15.2.0 ✅) |
| `sysinfo` | — (pure `/proc` parsing) | n/a | n/a | — |
| `glib` / `gio` | `glib-2.0`, `gio-2.0` | ✅ present | ✅ present | — |

**Transitive native requirement:** `webkit6` also needs
`javascriptcoregtk-6.0` headers, pulled in automatically by
`libwebkitgtk-6.0-dev`.

**Verdict:** the native dependency set is **complete and available**, but
**three `-dev` packages must be installed** before any Rust code in this stack
can compile. This is a hard prerequisite, not a nice-to-have.

---

## 4. Crate version audit (crates.io, 2026-12-09)

The proposed `Cargo.toml` in the brief was checked against the registry. The
proposed families are **valid**, with two required adjustments.

| Crate | Proposed | Latest stable | MSRV | Verdict |
|---|---|---|---|---|
| `gtk4` | `0.11` | **0.11.5** | **1.92** | ✅ compatible with rustc 1.93.1 |
| `libadwaita` | `0.9` | **0.9.2** | not declared (inherits gtk4 ⇒ ≥1.92) | ✅ |
| `webkit6` | `0.6` | **0.6.1** | not declared (inherits gtk4 ⇒ ≥1.92) | ✅ |
| `rusqlite` | `0.38` | **0.43.0** | 1.89.0 | ⚠️ 0.38 exists but is old; 0.43 is current and still ≤1.93 |
| `tokio` | `1` | **1.54.1** | — | ✅ |
| `serde` | `1` | **1.0.230** | — | ✅ |
| `serde_json` | `1` | current | — | ✅ |
| `uuid` | `1` | **1.29.3** | — | ✅ |
| `directories` | `6` | **6.0.0** | — | ✅ |
| `url` | `2` | **2.5.9** | — | ✅ |
| `sysinfo` | `0.38` | **0.40.5** | **0.40 ⇒ 1.95** / **0.38.4 ⇒ 1.88** | ⚠️ **must stay on 0.38** |
| `tracing` | `0.1` | **0.1.44** | — | ✅ |
| `tracing-subscriber` | `0.3` | current | — | ✅ |
| `thiserror` | `2` | **2.0.21** | — | ✅ |
| `glib` (implicit) | — | **0.22.11** | — | ✅ pulled by gtk4 0.11 |
| `gio` (implicit) | — | **0.22.11** | — | ✅ pulled by gtk4 0.11 |

### 4.1 Blocking conflict: `sysinfo` MSRV

```
sysinfo 0.40.5  -> rust_version = 1.95
sysinfo 0.39.6  -> rust_version = 1.95
sysinfo 0.38.4  -> rust_version = 1.88   <-- last version compatible with distro rustc 1.93.1
```

The Ubuntu 26.04 toolchain is **1.93.1**. `sysinfo` 0.39 and 0.40 declare
**MSRV 1.95** and will refuse to compile with it.

**Recommendation:** pin `sysinfo = "0.38"` (as the brief already proposed) and
add a comment explaining why, **or** install a `rustup` toolchain ≥ 1.95. Do
not write `sysinfo = "0.40"` against the distro toolchain — it will fail.

### 4.2 `rusqlite` version drift

The brief proposes `0.38`; current stable is `0.43.0` (MSRV 1.89). `0.38` is
still resolvable but is several releases behind. With `features = ["bundled"]`
SQLite is compiled from source, so the system `libsqlite3-dev` is **not**
required — only a C compiler (gcc 15.2.0 ✅). Either version works; `0.43` is
the better default unless there is a reason to pin.

### 4.3 GTK4 crate vs system GTK version

`gtk4` 0.11.x targets GTK **4.20+**; the system has **4.22.4**. Newer system
GTK than the crate's minimum is the normal, supported direction. No conflict.
However, GTK 4.22 features are **not** exposed by `gtk4` 0.11 bindings — NEXUS
must stay within the API surface the crate exposes.

### 4.4 libadwaita crate vs system libadwaita

`libadwaita` 0.9.x targets libadwaita **1.9**; system has **1.9.1**. Match. ✅

### 4.5 WebKitGTK 6 crate vs system WebKitGTK

`webkit6` 0.6.x targets WebKitGTK **6.0**; system has **2.52.6** (the
`webkitgtk-6.0` API series). Match. ✅

> Note the version-number trap: the *crate* is `0.6`, the *library* is
> `2.52.6`, and the *API series* is `6.0`. These are three different numbers
> and are frequently confused in planning documents.

---

## 5. Async / event-loop dependency interaction

| Concern | Finding |
|---|---|
| Tokio vs GLib | Both are runtime schedulers. `tokio` 1.54.1 is fine as a *worker* runtime, but **must not** drive GTK. GTK/WebKit objects are `!Send` and bound to the GLib main context. |
| `glib` 0.22 `MainContext` | Provides `spawn_local` / `MainContext::channel` equivalents for marshalling Tokio results back to the UI thread. This is the correct bridge. |
| Blocking calls | `rusqlite` is synchronous. DB access must run on a Tokio blocking pool or a dedicated thread, never on the GLib main loop. |
| `sysinfo` refresh | `sysinfo` 0.38 `System::refresh_processes` is O(processes) and blocking; polling every 1–2 s on the main loop would cause UI jank. Must be off-thread. |

No version conflict exists between these crates; the risk is **architectural**,
not semver.

---

## 6. Packaging dependencies

| Item | Status |
|---|---|
| `dpkg-deb` | ✅ present (dpkg installed) |
| `cargo-deb` | ❌ not installed (crates.io tool; installable via `cargo install`) |
| Debian packaging tooling (`debhelper`, `dh`) | 🔍 not verified in this phase |
| Runtime `.deb` deps for NEXUS | `libgtk-4-1`, `libadwaita-1-0`, `libwebkitgtk-6.0-4` — **all already installed** ✅ |

The runtime dependency set for a NEXUS `.deb` is already satisfied on this
machine, which is a good sign for deployment on similar Ubuntu 26.04 systems.

---

## 7. Dependency verdict

| Family | Verdict |
|---|---|
| Rust toolchain | ❌ must install (1.93.1 available) |
| GTK4 | ✅ runtime present; ❌ dev headers must install |
| libadwaita | ✅ runtime present; ❌ dev headers must install |
| WebKitGTK 6 | ✅ runtime present; ❌ dev headers must install |
| Tokio | ✅ no conflict, worker-runtime only |
| GLib/GIO | ✅ present |
| SQLite | ✅ via `bundled` + gcc; system `libsqlite3-dev` optional |
| Serde / uuid / url / directories | ✅ no conflict |
| `sysinfo` | ⚠️ **pin 0.38** or upgrade the toolchain to ≥1.95 |
| tracing / thiserror | ✅ no conflict |
| Debian packaging | ⚠️ `cargo-deb` absent; runtime deps satisfied |

**No dependency is fundamentally unavailable.** Every blocker is an install
step requiring authorization, not a missing capability. The only genuine
version conflict is `sysinfo` 0.39/0.40 vs rustc 1.93.1, which the brief's own
`0.38` pin already avoids.

### Minimum install set to unblock Phase 1

```
rustc cargo            (or rustup + toolchain)
libgtk-4-dev
libadwaita-1-dev
libwebkitgtk-6.0-dev
```

Optional but recommended: `smem` (PSS reporting convenience), `sqlite3` (DB
inspection), `cargo-deb` (packaging).
