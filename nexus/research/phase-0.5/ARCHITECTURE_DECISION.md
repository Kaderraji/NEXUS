# Phase 0.5 — Architecture Decision

**Gate D decision: REDESIGN**

Retain NEXUS. Change the engine strategy and the optimization objective.
Do **not** proceed with the original single-engine, memory-reduction premise.

---

## 1. The evidence that drives the decision

| Finding | Value | Source |
|---|---|---|
| WebKitGTK 6 vs Chrome, 1 app | +1.4 % | measured |
| WebKitGTK 6 vs Chrome, 3 apps | +29.2 % | measured |
| WebKitGTK 6 vs Chrome, 5 apps | **+48.8 %** | measured |
| Marginal cost per app, Chromium | 34–91 MiB | measured |
| Marginal cost per app, WebKitGTK 6 | **139–217 MiB** | measured |
| Processes added per WebKit view | ~4 | measured |
| Memory recovered by unloading | **−82 %** | measured |
| Cost of unloading | full page reload + total state loss | measured |
| Suspension API that preserves a page | **not found** | API inspection |
| Active-call detection API | **not found** | API inspection |
| Native Chromium package | **does not exist** | verified |

### What this means

1. **The "native means lighter" premise is false here.** A native WebKitGTK 6
   host uses measurably *more* memory than Chromium for the same apps, and the
   gap widens with app count. The Rust host is not the problem — its binary is
   678 KB and its own overhead is negligible. The process model is the problem.
2. **The memory reduction claim cannot be supported.** It must be dropped as a
   headline objective. Any future claim needs memory-pressure tuning, which was
   not tested.
3. **There is still a real product.** Unloading recovers 82 % of an app's
   memory on demand. The lifecycle manager the brief describes — *control over
   which apps run, with explicit trade-offs* — is implementable and measurable.
   That is a different, and honest, value proposition.
4. **Compatibility cannot come from WebKit alone.** No DRM, unverified codecs,
   and no call detection mean several target apps need Chromium.

---

## 2. Decision: REDESIGN

### 2.1 Drop the unsupported objective

Remove from the project's stated goals:

> "Improve total system resource efficiency while preserving maximum website
> compatibility... lower total resource overhead than separate browser-installed
> PWAs."

**Evidence contradicts it.** Replace with:

> NEXUS gives the user explicit, measurable control over which web apps are
> running, how much memory they use, and when they are released — including the
> ability to reclaim ~80 % of an idle app's memory on demand, at the cost of a
> page reload.

That claim is supported by the measurements.

### 2.2 Make the engine per-application, not global

NEXUS should not force one engine. The measured data and known gaps support:

| App profile | Engine | Why |
|---|---|---|
| Lightweight / reference / docs | **WebKitGTK 6** | native integration, no Google runtime, unload-friendly |
| DRM media, codec-sensitive, complex SPA | **Chromium-family fallback** | Widevine, bundled codecs, highest fidelity |
| Chat / calling apps | **Chromium-family fallback**, never auto-unloaded | no call detection in WebKitGTK; unload breaks calls |

The engine adapter must therefore be a **first-class selector stored per app**,
not a global default with an escape hatch.

### 2.3 Redefine the lifecycle model around unload, not suspend

Since no suspension API exists:

- The only real memory lever is **unload** (`terminate_web_process()`).
- Unload is **destructive** and must be labelled as such in the UI.
- Memory-pressure tuning is an **open, untested** avenue — Phase 1 should test
  it, not assume it.

Model:

```
Running   → full WebProcess, memory high
Unloaded  → WebProcess terminated, memory −82 %, page must reload
Never unload automatically when activity is unknown
```

"Suspend" must not appear in the UI until a mechanism is demonstrated.

### 2.4 Keep the safe-default policy

No active-call detection exists. Therefore:

> **Unknown activity ⇒ do not unload.** A protected-app allowlist is required,
> not optional.

### 2.5 Fallback adapter requirements (from measured behaviour)

- Discover Chrome (`PATH`), Brave (`PATH` **and** `/opt/brave.com/brave/brave`),
  and any future Chromium.
- Track processes by `--user-data-dir` substring in `/proc/*/cmdline` —
  **parent-PID walking does not work** for Chromium.
- Prefer one shared browser instance with multiple `--app=` windows.
- Always a dedicated profile directory; never the user's real profile.

---

## 3. Answers to the eight required questions

**1. Does WebKitGTK 6 offer a measurable advantage under equivalent conditions?**
**No.** It used +1.4 % / +29 % / +49 % more memory than Chrome at 1 / 3 / 5
apps, and ~2–4× the marginal cost per app. No advantage was measured in memory,
CPU, or process count.

**2. Does a native Rust host change the memory result?**
**Yes, materially — it lowers it.** The WebKit figure at 5 apps fell from
1724 MiB (Phase 0, GTK3/Python) to 1439 MiB (GTK4/Rust). But the direction of
the comparison versus Chrome did not change. The host language was never the
lever; the engine's process model is.

**3. Can WebKit memory management provide meaningful improvements?**
**Partially, and only destructively.** Unloading recovers 82 % of memory and
requires a full reload with total state loss. `MemoryPressureSettings` exists but
could not be attached in this harness — **untested**, and it is the main open
question.

**4. Is Chrome/Brave fallback technically viable?**
**Yes.** App mode, isolated profiles and process tracking all verified. Native
Chromium does not exist, so the adapter must discover Chrome/Brave — a documented
deviation from the written architecture, not a blocker.

**5. Can inactive applications be managed safely?**
**Only conservatively.** Audio, camera/mic and downloads are detectable; active
calls are **not**. A protected allowlist plus "unknown ⇒ do not unload" is the
only defensible default.

**6. What compatibility limitations remain?**
No DRM (Widevine) in WebKitGTK; unverified H.264/AAC codec support; no
notification/camera/clipboard implementation in the harness; and the entire
compatibility dimension is **untested** because no login was performed.

**7. Is there a compelling reason to build NEXUS?**
**A narrower one than originally claimed, but yes:** per-app engine choice,
explicit unload control with ~80 % memory recovery, no forced single renderer,
and a local-only architecture. It is a lifecycle controller, not a memory
optimizer. Whether that is compelling enough is a product decision, not an
engineering one — and it should be made with the memory claim removed.

**8. What should Phase 1 implement, if authorized?**
See §4.

---

## 4. Recommended Phase 1 scope

1. **Per-app engine adapter trait** with `WebKitAdapter` and `ChromiumAdapter`,
   engine choice persisted per app.
2. **NetworkSession-based profile isolation** per app (not `WebsiteDataManager`).
3. **Process tracking** by profile path for Chromium, by tree for WebKit.
4. **Unload/reload lifecycle** with explicit destructive semantics in the UI.
5. **`MemoryPressureSettings` experiment** on a `WebContext`-based variant —
   the one untested lever that could change the memory story.
6. **Protected-app allowlist** and "unknown ⇒ keep running".
7. **User-supervised compatibility test pass** for the six sites, including
   login — the only way to make any compatibility claim.
8. **Do not** build the dashboard or installer before items 1–6 are measured.

---

## 5. What would change this decision

| Evidence | Would imply |
|---|---|
| `MemoryPressureSettings` closing the gap to <10 % at 5 apps | partial recovery of the memory objective |
| `SHARED_SECONDARY_PROCESS` with acceptable isolation | a genuine memory argument for WebKit |
| Codec/DRM support proven adequate | WebKit as a stronger default |
| Call detection achievable via a reliable JS probe | safe automatic lifecycle management |

None of these has been demonstrated. The decision is based on what was measured,
not on what might be possible.
