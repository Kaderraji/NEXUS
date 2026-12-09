# NEXUS — Phase 0.5 Executive Report

**Mission:** determine whether the proposed NEXUS architecture deserves
implementation.

**Decision: REDESIGN.** Retain NEXUS, but change the engine strategy and drop
the memory-reduction claim. Do not proceed with the architecture as written.

---

## 1. What was actually done

| Step | Result |
|---|---|
| Audited Phase 0 artifacts | 7 documents, 50 raw files verified intact; found the comparison was not controlled |
| Pre-checked and installed 5 authorized packages | 27 new packages, 0 upgraded, 0 removed, ~377 MiB |
| Verified toolchain | rustc 1.93.1, GTK 4.22.4, adw 1.9.1, WebKitGTK 2.52.6 |
| Built a native Rust GTK4 + WebKitGTK 6 harness | 230 lines, zero `unsafe`, single GLib thread, compiles and runs |
| Ran a controlled 3-arm benchmark | 27 measured runs (Chrome / Brave / native), 3 reps × 3 configs |
| Ran an unload experiment | measured 82 % memory recovery and its cost |
| Measured close recovery | 1062 MiB released within 6 s for Chrome |
| Inspected the real WebKitGTK 6 API | found two APIs, and three things that do not exist |

No website was authenticated, no browser profile was modified, nothing was
installed beyond the authorized five packages, and no production NEXUS code was
written.

---

## 2. The result that matters

Mean PSS for the same unauthenticated apps, windowed, same session:

| Apps | Chrome 158 | Brave 158 | Native GTK4 + WebKitGTK 6 |
|---|---|---|---|
| 1 | 718.1 MiB | 341.0 MiB | **727.9 MiB** |
| 3 | 899.2 MiB | 393.3 MiB | **1161.9 MiB** |
| 5 | 967.6 MiB | 433.1 MiB | **1439.3 MiB** |

Marginal cost per additional app:

| Chrome | Brave | Native WebKitGTK 6 |
|---|---|---|
| 34–91 MiB | 20–26 MiB | **139–217 MiB** |

**WebKitGTK 6 is not lighter than Chromium. It is heavier, and increasingly so
with app count (+1.4 % → +29 % → +49 %).**

This corrects Phase 0 in both directions: Phase 0's headless Chrome baseline
flattered Chrome by ~120 MiB, and its Python/GTK3 proxy overstated WebKit by
~285 MiB at five apps. The corrected ratio is **1.49×**, not 2×.

**The native Rust host was not the problem.** The binary is 678 KB and its own
overhead is negligible. The engine's process model is: every WebView adds a
`WebKitWebProcess` plus sandbox helpers — ~4 processes per app.

---

## 3. The finding that keeps the project alive

`terminate_web_process()` works and is dramatic:

```
1234 MiB (3 views loaded) → 220 MiB (all WebProcesses terminated) → 1025 MiB (reloaded)
```

**−82 % memory on demand.** But it is destructive: the page is destroyed and
must be fully reloaded, losing scroll position, form state, connections and
calls. Measured reloads: YouTube 4.4–6.2 s, Reddit 0.4–0.5 s.

There is **no suspension API** in WebKitGTK 6. Every memory saving is an unload.

---

## 4. What does not exist

Verified against the installed bindings, not documentation:

| Sought | Found |
|---|---|
| Suspend a page, preserving it | **no** |
| Detect an active voice/video call | **no** |
| `WebsiteDataManager` on `WebContext` | **no** — isolation is `NetworkSession` |
| `gtk::main()` | **no** — use `glib::MainLoop` |
| `release_memory()` on `WebView` | **no** — only `terminate_web_process()` |
| Native Chromium package | **no** — Chrome/Brave only |
| Widevine DRM in WebKitGTK | **no** |

---

## 5. Answers to the five questions

**Q1 — Is WebKitGTK 6 more memory-intensive than Chrome under equivalent
conditions?**
Yes. Measured: +1.4 % at 1 app, +29.2 % at 3, +48.8 % at 5. Every app adds
~2–4× the marginal memory of Chromium.

**Q2 — Does a native Rust host change the result?**
It lowers the absolute figure (1724 → 1439 MiB at 5 apps vs Phase 0's proxy) but
does not change the direction. The host language was never the lever.

**Q3 — Can WebKit memory management reduce memory acceptably?**
Partially. Unload recovers 82 % but destroys the page. `MemoryPressureSettings`
exists and was **not testable** in this harness — the main open question.

**Q4 — Is the Chrome/Brave fallback viable?**
Yes, with two mandatory corrections: discover Brave by absolute path as well as
`PATH`, and track Chromium processes by `--user-data-dir` in `/proc`, never by
parent PID.

**Q5 — Is there enough evidence to justify building NEXUS?**
For a **narrower** product than originally described: yes. For the stated
memory-reduction goal: **no**.

---

## 6. Why REDESIGN rather than CONTINUE or STOP

**Not CONTINUE,** because the central optimization claim is contradicted by
measurement, and the architecture names an engine (`system Chromium`) that does
not exist on the target OS.

**Not STOP,** because real, measured capability remains:

- per-app engine selection (WebKit for light/reference apps, Chromium for
  DRM/media/calling apps),
- on-demand unload with a measured 82 % memory recovery,
- truthful lifecycle control with an explicit state-loss contract,
- isolated per-app storage that survives unload,
- a fully local, native implementation with verified packaging prerequisites.

That is a legitimate desktop app manager. It is simply not a memory optimizer.

---

## 7. Recommended direction

1. Reposition NEXUS as a **lifecycle controller**, not a memory optimizer.
2. **Per-app engine choice**, persisted — never a global default.
3. Model **unload/reload**, never "suspend", until a suspension mechanism is
   demonstrated.
4. **Unknown activity ⇒ never unload.** Protected-app allowlist is mandatory.
5. Test `MemoryPressureSettings` on a `WebContext` variant — the one lever that
   could reopen the memory question.
6. Complete a **user-supervised, authenticated compatibility pass** before any
   compatibility is claimed.

---

## 8. Honest limitations of this phase

- 27 runs on **one** machine, **one** session, **unauthenticated** pages.
- CPU windows were 10–12 s and include page activity — not idle CPU.
- Cold starts, warm starts, switching latency and 10-minute idle were
  **not measured**.
- `MemoryPressureSettings`, `SHARED_SECONDARY_PROCESS`, codec support, DRM,
  notifications, media, camera and clipboard were **not tested**.
- Brave's number reflects its ad/tracker blocking, not superior engine
  efficiency — the Brave arm is **inconclusive as an engine comparison**.
- One Brave 3-app run was anomalous and is flagged in the raw data.
- Wikipedia never emitted a captured `FINISHED` event — a harness hook gap.

None of these limitations changes the direction of the primary conclusion, and
none was concealed.

---

## 9. Gate summary

| Gate | Result |
|---|---|
| A — Installation | **PASS** |
| B — Harness | **PASS** |
| C — Benchmark | **PASS WITH CAVEATS** (Brave arm inconclusive) |
| D — Architecture | **REDESIGN** |

Phase 1 has not been started. Awaiting explicit authorization.
