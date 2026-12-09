# Phase 0.5 — Compatibility Matrix

## Status legend

| Status | Meaning |
|---|---|
| **VERIFIED** | Observed working on this machine in this phase |
| **FAILED** | Attempted and did not work |
| **PARTIAL** | Some evidence, not conclusive |
| **NOT TESTED** | Not attempted — no claim either way |
| **BLOCKED** | Cannot be tested in this phase's authorization |

## Critical caveat, stated up front

**No website was authenticated.** Every measurement used an unauthenticated page
state. The brief forbids automating login and forbids bypassing CAPTCHA or other
protections, and no user-supervised login session was performed.

Therefore **no row below claims authentication, session persistence, service
workers, IndexedDB, notifications, audio, video, camera/microphone, clipboard or
file transfer compatibility.** Those require a logged-in session to test
meaningfully.

A page returning HTTP 200, or a window rendering, says nothing about PWA
functionality.

---

## 1. Matrix — Native WebKitGTK 6 host (Rust harness)

| Capability | YouTube | Wikipedia | Reddit | Gmail | Telegram | Discord |
|---|---|---|---|---|---|---|
| Page loading | **VERIFIED** | **VERIFIED** (rendered) | **VERIFIED** | PARTIAL | PARTIAL | PARTIAL |
| JavaScript | **PARTIAL** | **PARTIAL** | **PARTIAL** | NOT TESTED | NOT TESTED | NOT TESTED |
| Authentication | NOT TESTED | n/a | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |
| Persistent sessions | NOT TESTED | n/a | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |
| IndexedDB | NOT TESTED | n/a | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |
| Service workers | NOT TESTED | n/a | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |
| Notifications | NOT TESTED | n/a | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |
| Audio | NOT TESTED | n/a | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |
| Video | NOT TESTED | n/a | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |
| Camera / microphone | NOT TESTED | n/a | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |
| File uploads / downloads | NOT TESTED | n/a | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |
| Clipboard | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |

Notes:

- **Page loading VERIFIED** means `load-changed == FINISHED` fired (YouTube,
  Reddit) or the page visibly rendered (Wikipedia). For Wikipedia the FINISHED
  event was not captured by the harness hook — a measurement limitation, not a
  page failure.
- **JavaScript PARTIAL** means the pages are JS-driven and rendered dynamic
  content, which implies JS executed. That is an inference from rendering, **not**
  a functional test of site features.
- **Gmail / Telegram / Discord PARTIAL** means these URLs were opened as windows
  in the 5-app benchmark configurations and the process tree reached steady
  state. Their rendered content was **not** visually inspected and no behaviour
  was exercised.

---

## 2. Matrix — Chromium-family (Chrome 158 / Brave 158)

These were measured for memory only. Compatibility was **not** separately
tested; however the engines are the user's own daily browsers, so their general
compatibility is already established outside this phase.

| Capability | Chrome | Brave |
|---|---|---|
| App-mode window rendering | VERIFIED | VERIFIED |
| Page loading of all six URLs | VERIFIED (used in benchmarks) | VERIFIED (used in benchmarks) |
| DRM (Widevine) | NOT TESTED here | NOT TESTED here |
| Everything else | NOT TESTED here | NOT TESTED here |

---

## 3. Dependency findings relevant to compatibility

| Dependency | Status | Consequence |
|---|---|---|
| GStreamer codec plugins (H.264, AAC) | **NOT VERIFIED** | WebKitGTK media may fail; not tested, not installed |
| Widevine DRM in WebKitGTK | **known unsupported** in Ubuntu build | DRM video requires the Chromium fallback |
| Notification portal + app ID | **not implemented** in harness | notifications cannot be claimed |
| Camera/microphone permission flow | **not implemented** | media capture untested |
| GPU acceleration | working (Mesa 26.2.4, GL 4.6) | rendering path is accelerated |

No additional codec packages were installed — not authorized.

---

## 4. What must be tested before any compatibility claim

1. User-supervised login to each site in the native host.
2. Session persistence across app restart (and across unload/reload).
3. Service worker registration and offline behaviour.
4. IndexedDB read/write across reload.
5. An actual notification observed on the desktop.
6. Media playback with `gst-libav` present or absent.
7. getUserMedia with portal consent.
8. Clipboard read/write with user gesture.
9. File picker upload and a real download.

Until then, **NEXUS must not advertise compatibility for any of the six sites.**

---

## 5. Compatibility verdict

| Question | Answer |
|---|---|
| Did all six sites fail anywhere? | No failures were observed; three were convincingly verified |
| Can compatibility be claimed for any site? | **No** |
| Is there evidence of an engine-level incompatibility? | **No** — but DRM is a known structural gap |
| What is the blocking factor? | Authentication, which requires user supervision |

The correct label for the whole compatibility dimension is
**INSUFFICIENT EVIDENCE**, not "passing".
