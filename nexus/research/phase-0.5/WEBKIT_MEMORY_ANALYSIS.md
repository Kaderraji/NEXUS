# Phase 0.5 — WebKitGTK 6 Memory Analysis

What the installed WebKitGTK 6 (2.52.6) actually exposes, what was tested, and
what remains hypothesis.

---

## 1. Verified API surface

Verified by inspecting the `webkit6` 0.6.1 Rust bindings compiled against the
installed 2.52.6 library — not from documentation for other versions.

| API | Available | Where |
|---|---|---|
| `MemoryPressureSettings` | ✅ | `webkit6::MemoryPressureSettings`, plus `WebContextBuilder::memory_pressure_settings(...)` |
| `WebView::terminate_web_process()` | ✅ | `webkit6::prelude::WebViewExt` |
| `NetworkSession` with `data_directory` / `cache_directory` / `is_ephemeral` | ✅ | `NetworkSession::builder()` |
| `WebContext::set_cache_model()` / `CacheModel` | ✅ | `WebContext` |
| `WebView::is_playing_audio()` (property) | ✅ | `WebViewExt` |
| Website data manager access | ✅ read-only | `NetworkSession::website_data_manager()` |
| **Suspend a page while preserving it** | ❌ **not found** | — |
| **Per-web-process memory pressure callback** | ❌ not found | — |

Two corrections to assumptions carried in from Phase 0:

1. **`WebsiteDataManager` + `WebContext` is not the isolation pattern in
   WebKitGTK 6.** `WebContextBuilder` has no `website_data_manager` setter; the
   isolation unit is `NetworkSession`. Confirmed by compile error
   (see `TOOLCHAIN_REPORT.md` §3.3).
2. **There is no `release_memory()` on `WebView`.** The only memory-reclaiming
   operation exposed is destroying the WebProcess via
   `terminate_web_process()`.

---

## 2. Process model (measured)

| Views | Processes in tree |
|---|---|
| 1 | 14 |
| 3 | 26 |
| 5 | 38 |

≈ **4 processes added per view**: one `WebKitWebProcess`, sandbox helpers
(`bwrap`), and occasionally a `glycin-*` decoder. One `WebKitNetworkProcess` is
shared. This is the mechanism behind the measured ~140–220 MiB per-app cost.

---

## 3. Unload experiment — measured

3 views, PSS sampled every 2 s, `terminate_web_process()` at t+20 s,
`load_uri()` re-issued at t+35 s.

| Phase | PSS | Note |
|---|---|---|
| Steady state before unload | **1234 MiB** | 3 views loaded |
| After `terminate_web_process()` ×3 | **220 MiB** | −1014 MiB = **−82 %** |
| Stable while unloaded | 220 MiB | remains flat for 12 s |
| After reload | **1025 MiB** | returns to ≈ steady state |

### What this proves

- Unloading **does** release the overwhelming majority of WebKit's memory.
- The residual (~220 MiB) is the GTK host, NetworkProcess and window shells —
  i.e. there is a floor you cannot go below without exiting the process.
- Reload restores memory to roughly its previous level: **the saving is
  transient**, not a permanent reduction.

### What it costs

- Reload is a **full page load**. Measured initial loads: YouTube 4.4–6.2 s,
  Reddit 0.4–0.5 s.
- **All transient page state is destroyed**: scroll position, form contents,
  open WebSocket, in-progress call, playing media, unsent text.
- Any app relying on a live connection (WhatsApp, Discord, Meet) will be
  disconnected and must re-sync on restore.

### Terminology discipline

This is **unloading**, not suspension. Nothing in this experiment preserved a
live page. The report deliberately does not use the word "suspend" for it.

---

## 4. Storage persistence after unload

Per-view `NetworkSession` directories were created and populated:

```
/tmp/nexus-<run>/app-N/data/storage
/tmp/nexus-<run>/app-N/data/mediakeys
/tmp/nexus-<run>/app-N/cache/{CacheStorage,HSTS,WebKitCache}
```

Because directories are on disk and `is_ephemeral(false)` was set, cookies,
localStorage, IndexedDB and service-worker registrations survive a
`terminate_web_process()`. That is an **inference from the storage
configuration and the observed directory layout**, not a login-persistence test
— no authenticated session was created, so persistence across unload was
**NOT TESTED** end-to-end.

Reload after terminate succeeded for YouTube and Reddit, which confirms the
process can be respawned and a page re-fetched in the same session.

---

## 5. MemoryPressureSettings — available, not yet effective to test

`MemoryPressureSettings` exists and can be attached via
`WebContextBuilder::memory_pressure_settings`. However:

- The harness isolates apps with **`NetworkSession`**, and `WebView` accepts
  either a `NetworkSession` or a `WebContext`, not both. Attaching pressure
  settings therefore requires restructuring the harness onto `WebContext`,
  which would change the isolation model under test.
- No public setter was found linking `MemoryPressureSettings` to a
  `NetworkSession`.

**Status: NOT TESTED.** This is a genuine gap, and it is the most promising
remaining lever. It must be tested in Phase 1 with a harness built around
`WebContext` + pressure settings, not retrofitted here.

No claim is made about how much memory pressure tuning would recover.

---

## 6. Background activity detection

| Signal | Available | Reliability |
|---|---|---|
| Audio playing | ✅ `is_playing_audio` | good |
| Camera/microphone in use | ✅ permission-request tracking | good |
| Downloads active | ✅ download signals | good |
| **Active voice/video call** | ❌ **no API** | requires JS injection, unverified |
| Unread notifications | ❌ no API | site-specific |
| User keep-alive | ✅ NEXUS-owned flag | reliable by definition |

**Consequence:** a WhatsApp or Meet call cannot be detected through any
documented WebKitGTK 6 API. Any automatic background policy that does not
account for this can silently break an active call.

**Safe default, consistent with the brief:** unknown activity ⇒ do not
automatically unload. A protected-app allowlist is mandatory, not optional.

---

## 7. What would plausibly close the gap — all untested

| Lever | Expected effect | Confidence |
|---|---|---|
| `MemoryPressureSettings` tuning | trims caches under pressure; unknown magnitude here | **untested** |
| Unload idle apps aggressively | −82 % per unloaded app (measured) | **high**, but destructive |
| `SHARED_SECONDARY_PROCESS` | fewer WebProcesses ⇒ much less memory | **untested**; weakens isolation |
| Reduce per-view process count | fewer sandbox/decoder helpers | untested |

None of these was applied to the benchmark numbers reported. The 1439 MiB
figure at five apps is with **default** settings and no unloading.

---

## 8. Verdict on Q3

> **Can WebKit memory management and selective unloading reduce memory
> consumption without unacceptable functionality loss?**

**Partially answered.** Unloading reliably recovers ~82 % of a view's memory,
which is a substantial and real lever. Whether the functionality loss is
"acceptable" is **app-dependent and not tested** — for a chat app it likely is
not, for a reference site it almost certainly is.

Memory-pressure tuning was **not tested** and remains the main open question.
