# NEXUS — Phase 0 Risks

Severity: **H** = could invalidate the project, **M** = needs design work,
**L** = manageable. "Evidence" says whether the risk was observed in Phase 0 or
is a known property of the stack.

---

## R-01 — WebKitGTK uses more memory per app than Chrome (H)

**Evidence: measured.** 5 apps: Chrome 852 MiB PSS vs WebKitGTK proxy
1724 MiB PSS. Marginal cost ~63 MiB/app (Chrome) vs ~274 MiB/view (WebKit).

**Cause:** WebKitGTK's default process model is one WebProcess per WebView.
Nothing is shared between apps, and background views are not frozen the way
Chromium freezes background tabs.

**Impact:** the project's central optimization objective is unsupported. On an
8 GB target laptop, five apps at ~1.7 GiB is a large share of the budget.

**Mitigation (untested):** `WebKitMemoryPressureSettings`, selective unloading
of inactive apps, and a lighter Rust host. Also consider
`SHARED_SECONDARY_PROCESS`, which trades isolation for memory — a decision that
must be made explicitly, not by accident.

**Status:** must be re-measured with a real GTK4/WebKitGTK 6 harness before the
value proposition is claimed.

---

## R-02 — No native Chromium on Ubuntu 26.04 (H)

**Evidence: verified.** `chromium` has no candidate; `chromium-browser` is a
snap transitional stub. Chrome 158 and Brave 158 are installed.

**Impact:** the stated "system Chromium" fallback cannot be implemented as
written.

**Mitigation:** redefine the fallback as "a discovered Chromium-family binary"
with Chrome and Brave as known-good candidates. Requires a user decision.

---

## R-03 — WebKitGTK compatibility gaps vs Chromium (H)

**Evidence: known stack property, not tested here.**

| Area | Gap |
|---|---|
| DRM (Widevine) | not available in Ubuntu's WebKitGTK build — DRM video will fail |
| H.264 / AAC | depends on GStreamer plugins (`gst-libav`); not verified installed |
| AV1 | depends on `gst-plugins-bad` + dav1d |
| Service workers | supported, but some sites gate features on UA/engine detection |
| Web Bluetooth / USB / Serial | limited or absent |

**Impact:** some of the six target sites may simply not work in WebKit. This is
the entire reason the fallback exists.

**Mitigation:** per-app engine selection stored in the DB; a compatibility test
page; verify GStreamer plugin presence before claiming media support.

**Note:** no site was tested for compatibility in Phase 0. No compatibility
claim is made anywhere in this project.

---

## R-04 — GTK/GLib threading violations (M)

**Evidence: architectural property.** GTK4 and WebKit objects are `!Send`.
Touching them off the main thread is undefined behaviour, not a compile error
in every case.

**Impact:** crashes, deadlocks, or silent corruption that is hard to reproduce.

**Mitigation:** single UI thread; all cross-thread communication via
`glib::MainContext::spawn_local` / channels; `rusqlite` and `sysinfo` strictly
off the main loop; no `unsafe impl Send` on GTK wrappers.

---

## R-05 — Cannot reliably detect an active call (M)

**Evidence: API gap.** WebKitGTK exposes `is-playing-audio` but has no
"this page has an active WebRTC call" signal.

**Impact:** a WhatsApp or Meet call could be throttled or suspended, dropping
the call. This is a user-visible failure of the background policy.

**Mitigation:** inject a JS probe for `RTCPeerConnection` state; maintain a
domain allowlist that is never suspended; default to "do not suspend" when
uncertain.

---

## R-06 — Suspension semantics are easy to misrepresent (M)

**Evidence: documented behaviour.**

- Hiding a WebView **throttles** timers; it does **not** stop JavaScript.
- Unloading a WebView frees memory but **destroys** transient state
  (scroll position, form input, WebSocket, call state).

**Impact:** if the UI says "suspended" while JS still runs, or "closed" while
state is lost, users lose trust and data.

**Mitigation:** use precise wording in the UI ("throttled", "unloaded"); only
unload apps known to restore from server state; never unload an app with an
active download or call.

---

## R-07 — Profile isolation and storage growth (M)

**Evidence: design risk.** Each app needs its own `WebKitWebsiteDataManager`
base directory. Five apps × service worker caches + IndexedDB can reach
hundreds of MiB.

**Impact:** disk pressure. The root filesystem already has only 13 GiB free.

**Mitigation:** store profiles under `~/.local/share/nexus/profiles/<uuid>/`;
show per-app disk usage in the dashboard; provide a clear-data action; keep
build artifacts off `/`.

---

## R-08 — Notification delivery (M)

**Evidence: platform property.** WebKitGTK notifications go through the
`org.freedesktop.Notifications` portal and require a valid application ID and
`.desktop` file. Without packaging, notifications may be dropped or attributed
to the wrong app.

**Impact:** a messaging app that cannot notify is not usable as a desktop app.

**Mitigation:** ship a proper `.desktop` file and app ID from the first build;
test the portal path early; consider a per-app notification grouping strategy.

---

## R-09 — Chromium fallback process overhead (M)

**Evidence: measured.** A single Chrome instance at idle costs ~380 MiB PSS.
Each *separate* fallback instance with its own `--user-data-dir` pays that cost
again.

**Impact:** using the fallback for several apps can cost more than the WebKit
path it was meant to supplement.

**Mitigation:** prefer one shared browser process with multiple `--app=`
windows; use separate instances only where strict isolation is required.

---

## R-10 — Toolchain and build blockers (M)

**Evidence: verified.** No Rust toolchain; no GTK4/libadwaita/WebKitGTK dev
headers; `sysinfo` 0.39/0.40 require rustc 1.95 but the distro toolchain is
1.93.1.

**Impact:** nothing compiles today.

**Mitigation:** install the four packages listed in `DEPENDENCY_AUDIT.md` §7;
pin `sysinfo = "0.38"` or install rustup ≥ 1.95.

---

## R-11 — Disk space for builds (M)

**Evidence: verified.** `/` is 86% full with 13 GiB free.

**Impact:** a debug build of GTK4 + WebKit bindings can exhaust it.

**Mitigation:** build in `/home/derka/Documents` (30 GiB free); use
`CARGO_TARGET_DIR`; avoid debug symbols for release builds.

---

## R-12 — Wayland limitations (L)

**Evidence: verified session type.** Native Wayland, no X11.

**Impact:** no global window positioning, no "always on top" hacks, no X11
window enumeration for the dashboard.

**Mitigation:** design the dashboard around GTK's own window management; use
portals for anything cross-application.

---

## R-13 — Measurement methodology errors (L, but high impact if made)

**Evidence: measured.** Summing RSS overstates by 1.5–3.5×.

**Impact:** a dashboard that reports RSS will tell users their apps use 2–3×
more memory than they do, causing bad decisions.

**Mitigation:** use PSS from `/proc/<pid>/smaps_rollup`; label the metric in
the UI; document that PSS excludes swapped-out pages.

---

## R-14 — Packaging (L)

**Evidence: partial.** Runtime deps (`libgtk-4-1`, `libadwaita-1-0`,
`libwebkitgtk-6.0-4`) are already satisfied on this machine. `cargo-deb` is not
installed.

**Impact:** low — packaging is well-trodden for GTK apps.

**Mitigation:** declare runtime deps in `debian/control`; ship a `.desktop`
file and app icon; test on a clean Ubuntu 26.04 VM.

---

## Risk summary

| ID | Risk | Severity | Evidence |
|---|---|---|---|
| R-01 | WebKitGTK memory worse than Chrome | **H** | measured |
| R-02 | No native Chromium fallback | **H** | verified |
| R-03 | WebKit compatibility gaps (DRM, codecs) | **H** | known |
| R-04 | GTK threading violations | M | architectural |
| R-05 | No active-call detection | M | API gap |
| R-06 | Suspension semantics misrepresented | M | documented |
| R-07 | Profile storage growth | M | design |
| R-08 | Notification delivery | M | platform |
| R-09 | Fallback process overhead | M | measured |
| R-10 | Toolchain/build blockers | M | verified |
| R-11 | Disk space | M | verified |
| R-12 | Wayland limitations | L | verified |
| R-13 | RSS vs PSS measurement error | L | measured |
| R-14 | Packaging | L | partial |

**Three high-severity risks (R-01, R-02, R-03) are all about the engine
strategy.** That is where Phase 1 should focus its first experiments.
