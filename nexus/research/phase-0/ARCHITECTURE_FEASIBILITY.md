# NEXUS — Phase 0 Architecture Feasibility

**Scope:** technical assessment of the proposed hybrid architecture
(Rust + GTK4 + libadwaita + WebKitGTK 6, with system Chromium fallback).
This document separates **verified facts**, **assumptions**, **estimates** and
**untested hypotheses** explicitly.

---

## 1. Verdict summary

| Question | Answer | Confidence |
|---|---|---|
| Is Rust + GTK4 + libadwaita + WebKitGTK 6 technically buildable on this system? | **Yes**, once three `-dev` packages and a Rust toolchain are installed | High — all runtime libs present and version-matched |
| Can WebKitGTK 6 host multiple independent web apps in separate windows? | **Yes** — one `WebKitWebView` per window, one WebProcess per view by default | High — exercised in this phase via the 4.1 proxy |
| Can sessions/storage be isolated per app? | **Yes** — `WebKitWebsiteDataManager` with a per-app base data directory | High — documented WebKitGTK API |
| Is Chromium fallback viable as specified ("system Chromium")? | **No, not as written** — no native Chromium package exists on Ubuntu 26.04 | High — verified via `apt-cache policy` |
| Does the architecture plausibly deliver *lower total resource overhead* than browser PWAs? | **Not demonstrated. Current evidence points the other way.** | Medium — one machine, proxy engine, unauthenticated pages |
| Are there fundamental blockers? | **No.** There are significant risks and one premise that needs re-examination | High |

**Architecture feasibility: CONDITIONAL.** The stack is sound and buildable.
The *optimization premise* is not yet supported by evidence and must be
re-scoped before it is used to justify design decisions.

---

## 2. Layer-by-layer assessment

### 2.1 Native application layer — Rust + GTK4 + libadwaita

**Status: ✅ feasible, verified by version match.**

- GTK4 4.22.4 and libadwaita 1.9.1 are installed and are the exact versions the
  `gtk4` 0.11 / `libadwaita` 0.9 crates target.
- libadwaita 1.9 provides `AdwApplicationWindow`, `AdwNavigationSplitView`,
  `AdwToastOverlay`, `AdwPreferencesWindow` — everything a dashboard needs.
- GTK4 on Wayland is the native path; no X11 dependency is required.

**Constraint check — GTK/GLib threading (constraint 1):**
GTK4 objects are `!Send`/`!Sync`. All widget and WebKit calls must happen on the
thread that owns the `GMainContext` (the main thread). This is not optional and
cannot be worked around with `unsafe`. The design must therefore have a single
UI thread and marshal everything else onto it.

**Constraint check — Tokio must not replace the GLib loop (constraint 2):**
Correct and non-negotiable. The intended pattern is:

```
GLib main loop  ── owns GTK + WebKit objects, runs on main thread
      ▲
      │ glib::MainContext::spawn_local / channel
      │
Tokio runtime   ── worker threads: SQLite, sysinfo polling, HTTP, process mgmt
```

Tokio is a *worker* runtime here, not the application runtime. This is
achievable with `glib` 0.22's `MainContext` APIs. **No conflict found.**

**Risk:** `rusqlite` and `sysinfo` are blocking. Both must be kept off the main
loop. A single accidental `Connection::open` on the UI thread will freeze the
window; this is a code-discipline risk, not a technical blocker.

### 2.2 Web engine layer — WebKitGTK 6

**Status: ✅ feasible; ⚠️ resource behaviour is worse than assumed.**

Verified capabilities (WebKitGTK 2.52.6):

| Capability | Support | Notes |
|---|---|---|
| Multiple `WebKitWebView` in separate windows | ✅ | exercised in this phase |
| Per-app data isolation | ✅ | `WebKitWebsiteDataManager` with distinct `base-data-directory` / `base-cache-directory` |
| Persistent cookies / localStorage / IndexedDB | ✅ | stored under the data manager's directory |
| Service workers | ✅ | supported since 2.28; requires non-ephemeral data manager |
| Notifications | ✅ | via `WebKitNotification` + `notify` portal; requires app identity |
| Media (audio/video) | ✅ | GStreamer-backed; needs codec plugins (see §5) |
| Camera/microphone | ✅ | `WebKitPermissionRequest` + portal; user consent required |
| Clipboard | ✅ | `WebKitClipboardPermissionRequest` (async, user gesture) |
| File upload/download | ✅ | `run-file-chooser` signal / `download-started` |
| Process-per-view isolation | ✅ | default `WebKitProcessModel` gives one WebProcess per view |
| Site isolation / sandboxing | ✅ | bubblewrap sandbox observed in measurements (`bwrap` processes) |

**The critical finding — per-view memory cost:**

Measured on this machine (details in `BENCHMARK_RESULTS.md`), hosting the same
five web apps:

| Host | PSS (mean of 3) |
|---|---|
| Chrome 158, 5 app targets, one browser tree | **852 MiB** |
| WebKitGTK (4.1 proxy), 5 WebViews, one process each | **1724 MiB** |

WebKitGTK used roughly **2× the memory** of Chrome for the same workload in
this test. The reason is structural, not a bug:

- WebKitGTK's default process model creates **one WebProcess per WebView**.
  Each WebProcess carries its own JavaScriptCore heap, its own copy of the
  engine's baseline footprint, and its own sandbox.
- Chromium shares a browser process, a GPU process and a network service across
  all app windows, and **freezes/throttles background tabs** aggressively.
- The WebKit views in the harness were all fully live; nothing throttled them.

> **This directly challenges the project's central optimization objective.**
> "Fewer processes than a browser" is false for WebKitGTK's default model —
> it is *more* processes per app, not fewer.

**Mitigations that exist but were not tested in Phase 0:**

1. `WebKitProcessModel.SHARED_SECONDARY_PROCESS` — multiple WebViews share one
   WebProcess. This reduces memory but **weakens isolation** and contradicts
   constraint 4 (isolated website data) and the project's own security stance.
   It is a genuine trade-off, not a free win.
2. `webkit_web_view_set_is_muted` + suspending background views — reduces CPU,
   not baseline memory.
3. `WebKitMemoryPressureSettings` — WebKit can trim caches under pressure. This
   is the most promising lever and is **untested**.
4. Unloading a WebView entirely when inactive — frees memory but **destroys
   transient state** (constraint 8). Only safe for apps that fully restore from
   server state.

**Honest conclusion:** the memory advantage is **not established**. It may be
achievable via memory-pressure tuning and selective unloading, but that is an
**untested hypothesis**, not a design fact.

### 2.3 Chromium fallback

**Status: ❌ as specified; ✅ with a substitution.**

The brief says "installed system Chromium". Verified reality:

```
chromium            -> Candidate: (none)
chromium-browser    -> Candidate: 2:1snap1-0ubuntu4   (transitional snap stub)
```

There is **no native Chromium** on Ubuntu 26.04. Options:

| Option | Available now | Trade-off |
|---|---|---|
| Google Chrome `--app=` + isolated `--user-data-dir` | ✅ installed (158.0.8127.107) | Proprietary; telemetry; but zero install cost |
| Brave `--app=` + isolated profile | ✅ installed (158.1.100.62) | Chromium 158 engine; extra branding |
| Chromium snap | ❌ not installed | Adds snap confinement; second runtime; needs authorization |
| Embed CEF | ❌ explicitly out of scope | — |

**Recommendation:** treat the fallback as "a Chromium-family browser binary
discovered at runtime", with Chrome and Brave as known-good candidates, rather
than hard-coding "Chromium". This is a **small architecture adjustment**, not a
redesign, and it keeps constraint 5 (no CEF) intact.

**Process overhead of the fallback (constraint: Chromium process overhead):**
Each fallback app launched as a separate browser *instance* with its own
`--user-data-dir` costs a full browser process tree (~380 MiB PSS idle,
measured). Launching several fallback apps as separate instances is therefore
**expensive** — worse than one browser with several app windows. The adapter
should prefer one shared browser process with multiple `--app=` windows when
profiles permit, and accept separate instances only when strict isolation is
required.

### 2.4 Persistence — SQLite + XDG

**Status: ✅ feasible.**

- `rusqlite` with `bundled` compiles SQLite from source; gcc 15.2.0 present, so
  no system `libsqlite3-dev` dependency is needed.
- XDG paths via `directories` 6.0.0: `~/.local/share/nexus/` for the DB and
  `~/.local/share/nexus/profiles/<app-uuid>/` for per-app web data.
- WebKitGTK's `WebKitWebsiteDataManager` accepts explicit base directories, so
  per-app isolation maps cleanly onto XDG layout.
- SQLite in WAL mode is appropriate: single-writer, many-readers, no server.

**Risk:** two writers (UI thread + Tokio worker) on one SQLite file require
either a connection pool with `busy_timeout` or a single owning thread. This is
a design decision for Phase 1, not a blocker.

### 2.5 Resource management — process monitoring

**Status: ✅ feasible; measurement methodology verified.**

- `/proc/<pid>/smaps_rollup` provides kernel-computed **PSS** — verified working
  on this kernel (`Pss:` field present).
- `sysinfo` 0.38 exposes RSS and CPU but **not PSS**. For accurate attribution
  NEXUS must read `smaps_rollup` directly (or shell out to `smem`).
- Process-tree discovery: WebKitGTK spawns `WebKitWebProcess`,
  `WebKitNetworkProcess`, `bwrap` sandbox helpers and `glycin-*` image decoders
  as **children of the host process** — observed directly. A tree walk from the
  NEXUS PID is sufficient and was validated in this phase.
- Chromium fallback processes are **not** children of NEXUS (they are children
  of the launched browser binary, which is a child of NEXUS if spawned
  directly). If the browser is launched via D-Bus activation or an existing
  instance, the tree walk breaks and PID tracking must fall back to
  `--user-data-dir` matching in `/proc/*/cmdline`.

**Constraint check (measurement honesty):** summing RSS across a browser tree
overcounts badly. Measured example: Chrome 5 apps = **2251 MiB RSS sum** but
**852 MiB PSS**. Any NEXUS UI that displays "memory used" must use PSS, or it
will report numbers ~2.6× too high and mislead the user into killing healthy
apps.

### 2.6 Background policy — selective management

**Status: ⚠️ feasible but the hardest part; largely untested.**

What is technically possible with WebKitGTK 6:

| Action | Effect | Preserves state? |
|---|---|---|
| `webkit_web_view_set_is_muted(true)` | stops audio output | ✅ |
| Throttle via `WebKitWebView` visibility | reduced timers/rAF when not visible | ✅ (best-effort) |
| `WebKitMemoryPressureSettings` | engine trims caches | ✅ |
| Unload view (`web_view.destroy()`) | frees WebProcess memory | ❌ **loses transient state** |
| `webkit_web_context_set_cache_model` | reduces disk/memory cache | ✅ |

**Constraint 7 compliance:** hiding a WebView does **not** stop JavaScript
execution. WebKitGTK throttles timers for non-visible views but does not
suspend the process. NEXUS must not claim otherwise in its UI.

**Constraint 8 compliance:** unloading a WebView frees memory but destroys
transient state (scroll position, in-page form state, WebSocket connections,
call state). Only apps that fully restore from server state can be unloaded
safely.

**Detection of "protected" activity** — the hard problem:

| Signal | Detectable? | How |
|---|---|---|
| Active audio playback | ✅ | `is-playing-audio` property on `WebKitWebView` |
| Active WebRTC call | ⚠️ partial | no direct API; requires injected JS probing `RTCPeerConnection` / `navigator.mediaDevices` |
| Camera/mic in use | ✅ | permission request tracking |
| Active download | ✅ | `download-started` / `WebKitDownload` state |
| Unread notifications | ⚠️ | requires JS injection + site-specific logic |
| User-designated keep-alive | ✅ | NEXUS's own DB flag |

**Verdict:** audio and downloads are reliably detectable. **Calls are not** —
there is no WebKitGTK API for "this page has an active call". A WhatsApp or
Meet call could be silently throttled. This is a **real functional risk**
(see `RISKS.md` R-05) and needs a JS-injection probe or a conservative
"never suspend these domains" allowlist.

---

## 3. Constraint compliance matrix

| # | Constraint | Status | Notes |
|---|---|---|---|
| 1 | GTK/WebKit objects stay on the GLib main context | ✅ achievable | single UI thread + `spawn_local` marshalling |
| 2 | Tokio must not replace the GLib loop | ✅ achievable | Tokio as worker runtime only |
| 3 | Engine adapters independent of app manager | ✅ achievable | trait-based `EngineAdapter`; WebKit and Chromium impls |
| 4 | Isolated website data per app | ✅ achievable | per-app `WebKitWebsiteDataManager` base dirs |
| 5 | Chromium fallback without embedding CEF | ✅ achievable | `--app=` + `--user-data-dir` |
| 6 | Do not force all sites into one renderer | ✅ respected | default one-process-per-view |
| 7 | Do not claim hiding suspends JS | ✅ documented | throttling ≠ suspension |
| 8 | Do not claim unloading preserves state | ✅ documented | unloading is destructive |

**All eight constraints are satisfiable.** None is violated by the proposed
design. The problems are performance and detection, not constraint conflicts.

---

## 4. Identified incompatibilities and version conflicts

| # | Conflict | Severity | Resolution |
|---|---|---|---|
| C-1 | `sysinfo` 0.39/0.40 require rustc **1.95**; distro toolchain is **1.93.1** | Medium | pin `sysinfo = "0.38"` (MSRV 1.88) or install rustup ≥1.95 |
| C-2 | "System Chromium" does not exist as a native package on Ubuntu 26.04 | **High** | redefine fallback as "Chromium-family binary" (Chrome/Brave/snap) |
| C-3 | GTK4/WebKit dev headers absent — nothing compiles | **High** | install `libgtk-4-dev`, `libadwaita-1-dev`, `libwebkitgtk-6.0-dev` |
| C-4 | No Rust toolchain | **High** | install `rustc`/`cargo` or `rustup` |
| C-5 | `WebKit-6.0` GI typelib absent (only `WebKit2-4.1`) | Low | irrelevant for Rust (uses `-sys` + pkg-config, not GI); blocks Python prototyping only |
| C-6 | WebKitGTK default process model costs ~2× Chrome memory per app | **High** | architectural: needs memory-pressure tuning / selective unload / accept the cost |
| C-7 | No WebKitGTK API for "active call" detection | Medium | JS injection probe or domain allowlist |
| C-8 | Root filesystem 86% full (13 GiB) | Medium | build in `/home/derka/Documents` (30 GiB free); clean `target/` regularly |

---

## 5. Media and codec feasibility

WebKitGTK uses **GStreamer** for media, not bundled codecs. This is a
significant compatibility difference from Chrome, which ships its own codecs.

| Codec | Chrome | WebKitGTK (GStreamer) | Risk |
|---|---|---|---|
| VP8/VP9 | ✅ built-in | ✅ if `gst-plugins-good`/`bad` present | low |
| AV1 | ✅ built-in | ⚠️ depends on `gst-plugins-bad` + dav1d | medium |
| H.264 / AVC | ✅ built-in | ⚠️ needs `gst-libav` or `gst-plugins-bad` | **medium-high** |
| AAC audio | ✅ built-in | ⚠️ needs `gst-libav` | **medium-high** |
| Opus | ✅ built-in | ✅ `gst-plugins-base` | low |
| Widevine DRM | ✅ | ❌ **not available** | **high** for DRM video |

**Not verified in Phase 0:** whether the required GStreamer plugins are
installed. This was out of scope for the audit and must be checked before
claiming media compatibility. **Do not assume H.264/AAC work.**

**DRM:** WebKitGTK has no Widevine support in the Ubuntu build. Any DRM video
service will fail in the WebKit path and must route to the Chromium fallback.
This is a concrete, permanent reason the fallback exists.

---

## 6. What the architecture should change

These are recommendations, not Phase 0 actions.

1. **Re-scope the optimization claim.** Do not promise "lower memory than
   Chrome". Promise instead: *predictable per-app isolation, explicit control
   over suspension, and no forced single-renderer model* — with memory
   efficiency as a **tuned, measured outcome**, not an assumption.
2. **Make the engine adapter the primary abstraction.** `EngineAdapter` with
   `WebKitAdapter` and `ChromiumAdapter` implementations, selected per app by a
   compatibility record. This is already in the brief and is correct.
3. **Add a per-app "engine hint" and "keep-alive" flag** to the data model from
   day one. Both are needed by the background policy.
4. **Measure PSS, never RSS.** Build the metric into the app, not the docs.
5. **Treat the Chromium fallback as a discovered binary**, not a fixed path.
6. **Plan for memory-pressure tuning** (`WebKitMemoryPressureSettings`) as a
   first-class feature, since it is the most plausible lever for the memory
   goal.

---

## 7. Feasibility conclusion

The proposed architecture is **technically sound and buildable on this system**
once the toolchain and dev headers are installed. Every one of the eight stated
constraints can be honoured. No fundamental incompatibility was found.

However, Phase 0 produced a **negative performance signal** that must not be
buried: in the only measurement that could be performed, a native WebKitGTK host
used about **twice** the memory of Chrome for the same five web apps. The
central optimization objective is therefore **unproven and currently
contradicted**, pending a real GTK4/WebKitGTK 6 harness with memory-pressure
tuning and background suspension.

**Architecture feasibility: CONDITIONAL** — viable, but the value proposition
needs re-validation before Phase 1 commits to it.
