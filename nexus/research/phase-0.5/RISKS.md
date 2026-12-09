# Phase 0.5 — Risks

Updated from Phase 0 with measured evidence. Severity: **H** = could invalidate
the product, **M** = needs design work, **L** = manageable.

---

## R-01 — The memory-reduction premise is false (H) — **CONFIRMED BY MEASUREMENT**

**Evidence:** 3 runs per config. WebKitGTK 6 vs Chrome: +1.4 % (1 app),
+29.2 % (3 apps), **+48.8 % (5 apps)**. Marginal cost per app: 139–217 MiB vs
34–91 MiB.

**Impact:** the headline objective stated in the project brief cannot be
delivered by this architecture. Continuing to claim it would be dishonest.

**Mitigation:** adopt the REDESIGN decision — reposition NEXUS as a lifecycle
controller with on-demand memory reclamation, not a memory optimizer.

**Status:** unresolved by engineering; requires a product decision.

---

## R-02 — No suspension mechanism exists (H) — **CONFIRMED**

**Evidence:** API inspection of `webkit6` 0.6.1 against WebKitGTK 2.52.6 found
`terminate_web_process()` but no API that suspends a live page while preserving
it.

**Impact:** every memory saving is destructive. "Suspend" cannot be offered as a
feature.

**Mitigation:** model around unload/reload; label it honestly; keep state-loss
semantics visible to the user.

---

## R-03 — Active calls are undetectable (H) — **CONFIRMED API GAP**

**Evidence:** no `is_in_call`-style API; only `is_playing_audio`, camera/mic
state and download signals.

**Impact:** auto-unloading WhatsApp, Telegram or Meet during a call silently
drops it.

**Mitigation:** protected-app allowlist; "unknown activity ⇒ never unload";
optionally a JS probe (untested, not to be relied on).

---

## R-04 — No native Chromium; fallback must be Chrome/Brave (M) — **CONFIRMED, MITIGATED**

**Evidence:** `apt-cache policy chromium` → no candidate.

**Impact:** the written architecture names an engine that does not exist on the
target OS.

**Mitigation:** discovery adapter (PATH + `/opt/brave.com/brave/brave`),
verified working in this phase.

---

## R-05 — Chromium process tracking requires cmdline matching (M) — **CONFIRMED**

**Evidence:** Chromium re-parents renderers; a child-walk misses the tree.

**Impact:** naive monitoring reports wrong memory and misses processes.

**Mitigation:** match `--user-data-dir=<unique path>` in `/proc/*/cmdline`.
Verified to capture 12–17 processes per run.

---

## R-06 — Compatibility is entirely unverified (H) — **UNCHANGED**

**Evidence:** no authenticated session was performed; all twelve capability rows
are NOT TESTED except page loading for three sites.

**Impact:** NEXUS could ship claiming support for apps it cannot run.

**Mitigation:** user-supervised login test pass before any compatibility claim.
No claim may be made before that.

---

## R-07 — DRM and codec gaps in WebKitGTK (H) — **STRUCTURAL**

**Evidence:** Widevine is not available in Ubuntu's WebKitGTK build; GStreamer
H.264/AAC plugin presence was never verified (not authorized to install).

**Impact:** DRM video and some media will fail in the WebKit path.

**Mitigation:** route DRM/media-sensitive apps to the Chromium fallback; verify
`gst-libav` before advertising media support.

---

## R-08 — `MemoryPressureSettings` untested (M) — **OPEN**

**Evidence:** the API exists (`WebContextBuilder::memory_pressure_settings`) but
could not be attached to the `NetworkSession`-isolated harness.

**Impact:** the most promising remaining memory lever is unquantified. If it
works well, the R-01 conclusion could soften.

**Mitigation:** Phase 1 should build a `WebContext`-based variant and measure it.

---

## R-09 — Blanket backgrounds still cost what they cost (M)

**Evidence:** 5 views = 38 processes; 1439 MiB before any unloading.

**Impact:** on an 8 GiB target laptop, five WebKit apps consume a large share of
RAM.

**Mitigation:** cap concurrent WebKit apps; default heavy apps to Chromium;
unload aggressively with explicit consent.

---

## R-10 — Measurement hook gaps (L)

**Evidence:** Wikipedia never emitted a captured `FINISHED`; one Brave 3-app run
had an anomalous process count; shutdown printed a WebProcess-drain warning.

**Impact:** some data is soft. It does not change the direction of any
conclusion, but it limits precision.

**Mitigation:** documented in `HARNESS_REPORT.md` §4 and
`BENCHMARK_RESULTS.md` §2; do not quote the soft numbers as precise.

---

## R-11 — Not tested at all (L, but bound the claims)

Cold starts, warm starts, 10-minute idle CPU, app switching latency,
authenticated behaviour, notification delivery, media playback, camera/mic,
clipboard, file transfer, DRM.

**Impact:** these are exactly the behaviours users judge a web-app manager on.

**Mitigation:** Phase 1 must test them, or the product ships blind.

---

## R-12 — Requires user TTY for any privileged step (L, operational)

**Evidence:** the agent's shell has no TTY; `sudo` is per-tty cached.

**Impact:** every future privileged action needs the user's hands.

**Mitigation:** batch privileged requests; document exact commands.

---

## Summary

| ID | Risk | Severity | Evidence |
|---|---|---|---|
| R-01 | Memory premise false | **H** | measured |
| R-02 | No suspension API | **H** | verified |
| R-03 | Calls undetectable | **H** | verified |
| R-04 | No native Chromium | M | verified, mitigated |
| R-05 | Chromium tracking method | M | verified, mitigated |
| R-06 | Compatibility unverified | **H** | untested |
| R-07 | DRM/codec gaps | **H** | structural |
| R-08 | MemoryPressure untested | M | open |
| R-09 | High baseline cost | M | measured |
| R-10 | Hook limitations | L | observed |
| R-11 | Untested behaviours | L | noted |
| R-12 | Privilege needs TTY | L | operational |

The four **H** risks are structural, not fixable by better code: they are the
engine's process model, the absence of a suspend API, the absence of call
detection, and the untested compatibility surface.
