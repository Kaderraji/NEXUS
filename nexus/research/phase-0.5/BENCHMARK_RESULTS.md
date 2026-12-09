# Phase 0.5 — Benchmark Results

**All numbers below were measured on this machine on 2026-12-09.**
Nothing is estimated. Unmeasured items are marked NOT MEASURED.
Raw per-run JSON is in `raw/`.

---

## 0. Conditions

| Item | Value |
|---|---|
| Host | Ubuntu 26.04.1 LTS, kernel 7.0.0-44-generic, x86_64 |
| CPU / RAM | i7-1065G7 (4C/8T) / 10.9 GiB |
| GPU | Intel Iris Plus G7, Mesa 26.2.4 |
| Session | Wayland, GNOME, 1920×1080 |
| Chrome | 158.0.8127.107, windowed `--app=` |
| Brave | 158.1.100.62, windowed `--app=` |
| Native harness | GTK 4.22.4 + WebKitGTK 6 2.52.6, Rust |
| Metric | PSS, mean of 5 samples over a 10–12 s window |
| Repetitions | 3 per configuration per arm |
| Auth state | unauthenticated throughout |
| MemAvailable during testing | 4.5 – 5.9 GiB (no OOM, no instability) |

---

## 1. Headline comparison — mean PSS (MiB)

| Apps | Chrome | Brave | Native WebKitGTK 6 | WebKit vs Chrome |
|---|---|---|---|---|
| 1 | **718.1** | **341.0** | **727.9** | **+1.4 %** |
| 3 | **899.2** | **393.3** | **1161.9** | **+29.2 %** |
| 5 | **967.6** | **433.1** | **1439.3** | **+48.8 %** |

> **Q1 answer: yes, WebKitGTK 6 is more memory-intensive than Chrome under
> equivalent conditions.** But the gap is much smaller than Phase 0 suggested:
> +1.4 % at one app and +49 % at five, not the ~2× reported earlier.

> **Brave is by far the lightest**, but see §6 — its default ad/tracker blocking
> changes what is actually loaded, so this is not a like-for-like engine win.

---

## 2. Full measured table

| Arm | Config | n | PSS mean | PSS peak | USS | RSS sum | CPU % (1 core) | Procs |
|---|---|---|---|---|---|---|---|---|
| Chrome | 1 | 3 | 718.1 | 743.9 | 438.5 | 1453.6 | 29.2 | 12.0 |
| Chrome | 3 | 3 | 899.2 | 958.5 | 576.1 | 2021.8 | 22.2 | 15.0 |
| Chrome | 5 | 3 | 967.6 | 1042.6 | 673.6 | 2343.4 | 35.1 | 16.0 |
| Brave | 1 | 3 | 341.0 | 342.0 | 227.8 | 902.1 | 18.9 | 12.0 |
| Brave | 3 | 3 | 393.3 | 400.9 | 282.6 | 950.7 | 34.9 | 14.3 |
| Brave | 5 | 3 | 433.1 | 437.6 | 330.9 | 1027.3 | 90.6 | 17.0 |
| Native | 1 | 3 | 727.9 | 738.7 | 612.0 | 1073.7 | 6.4 | 14.0 |
| Native | 3 | 3 | 1161.9 | 1189.5 | 1020.2 | 1881.7 | 62.8 | 26.0 |
| Native | 5 | 3 | 1439.3 | 1454.3 | 1289.1 | 2517.0 | 91.6 | 38.0 |

### Individual runs (mean PSS per run)

| Arm | 1 app | 3 apps | 5 apps |
|---|---|---|---|
| Chrome | 730.0 / 700.4 / 723.8 | 909.0 / 880.0 / 908.5 | 984.9 / 973.9 / 943.9 |
| Brave | 337.0 / 342.3 / 343.6 | 411.3 / 407.2 / **361.4** | 432.7 / 433.3 / 433.3 |
| Native | 714.1 / 719.6 / 750.0 | 1163.6 / 1147.9 / 1174.3 | 1430.0 / 1444.4 / 1443.6 |

Brave's 3-app run 3 is anomalous: 361.4 MiB with 13 processes, against 15 for
the other two runs. It appears one app window did not fully attach. That run is
**retained in the raw data but flagged**; the Brave 3-app mean (393.3) is
therefore somewhat soft.

---

## 3. Incremental cost per application

Derived from the means above.

| Arm | 1→3 apps (per app) | 3→5 apps (per app) | 1→5 average (per app) |
|---|---|---|---|
| Chrome | +90.6 | +34.2 | +62.4 |
| Brave | +26.2 | +19.9 | +23.0 |
| Native WebKitGTK 6 | **+217.0** | **+138.7** | **+177.9** |

**This is the single most important table in the phase.**

Every additional app costs a Chromium-family host roughly **20–90 MiB**, but
costs the native WebKitGTK 6 host roughly **140–220 MiB**. The native host's
process counts scale by ~4 processes per view (14 → 26 → 38), versus ~1–2 for
Chromium.

### Host-process overhead

Comparing the 1-app configurations:

| Arm | Total | Implied host overhead |
|---|---|---|
| Chrome | 718.1 MiB | baseline browser tree incl. GPU/network |
| Native | 727.9 MiB | 2.4 MiB of one 678 KB binary + GTK/WebKit baseline |

The Rust host itself is negligible; nearly all memory is WebKit's WebProcess,
NetworkProcess and the GTK/GL stack. **A lighter host language is not the lever
for the memory objective** — the engine and its process model are.

---

## 4. Phase 0 vs Phase 0.5 — did the native host change the result?

| Config | Phase 0 Chrome (headless) | Phase 0.5 Chrome (windowed) | Phase 0 WebKit (GTK3/Python) | Phase 0.5 WebKit (GTK4/Rust) |
|---|---|---|---|---|
| 1 app | 598.3 | 718.1 | 627.7 | 727.9 |
| 3 apps | 732.8 | 899.2 | 1210.9 | 1161.9 |
| 5 apps | 852.1 | 967.6 | 1724.1 | 1439.3 |

Two corrections to Phase 0:

1. **Windowed Chrome costs ~120 MiB more than headless Chrome** at every app
   count. Phase 0's headless baseline flattered Chrome.
2. **The native host costs ~285 MiB less than the Python/GTK3 proxy at five
   apps** (1724 → 1439). Most of that is the removal of the Python host plus
   GTK4/WebKitGTK 6 differing from GTK3/WebKit2GTK 4.1.

Net effect: the Phase 0 "~2×" figure was inflated by two different errors that
partly cancelled. The corrected ratio at five apps is **1.49×**.

**Q2 answer: yes — the native Rust host materially changes the number.** The
gap is real but roughly a third smaller than Phase 0 reported.

---

## 5. Unload experiment (Q3)

Three views, 60 s run, Linux PSS sampled every 2 s.

| t (s) | PSS (MiB) | Procs | Event |
|---|---|---|---|
| 0.0 | 400.8 | 26 | initial load starting |
| 6.3 | 831.9 | 26 | loading |
| 12.5 | **1234.1** | 26 | steady state |
| **18.7** | **219.8** | 23 | **after `terminate_web_process()` × 3** |
| 24.8 | 219.8 | 23 | unloaded, stable |
| 30.9 | 219.6 | 23 | unloaded, stable |
| **37.0** | **873.9** | 26 | after reload |
| 43.2 | 1025.0 | 26 | reloaded |
| 55.4 | 991.8 | 26 | steady again |

Harness log:

```
harness: TERMINATED 3 web process(es) at t+20s
harness: RELOADED 3 view(s) at t+35s
```

**Measured:**

- Unloading frees **≈ 1014 MiB, i.e. 82 %** of the 3-view footprint.
- Residual 220 MiB is the GTK host + NetworkProcess + window shell.
- Reloading returns to ~1025 MiB — the saving is not persistent.
- **Reload is a full page load.** Measured `load_ms` for the initial loads:
  youtube 6198 ms, reddit 484 ms (wikipedia did not emit a captured FINISHED).

**Interpretation, stated carefully:** unloading is a large, real memory lever,
but it is **destructive** — the page is destroyed and must be fetched and
re-rendered. Any in-page state (scroll, form input, WebSocket, call) is lost.
This is **not** suspension and must never be presented as such.

**No suspension mechanism was found.** No WebKitGTK API was located that
suspends a live page while preserving it. That remains an untested hypothesis.

---

## 6. Confound: Brave is not a fair engine comparison

Brave 158 used **~45 % less memory than Chrome 158** on the same URLs at one
app (341 vs 718 MiB). The dominant cause is Brave's default Shields ad/tracker
blocking, which means the pages load materially less third-party content. This
is a **content difference, not an engine efficiency difference**, and the two
browsers are therefore not interchangeable baselines.

Practical consequence for NEXUS: a Chromium fallback using Brave would look
better on memory while rendering less of the page. That trade-off must be
explicit, not accidental.

---

## 7. Memory released on close

Chrome, 3 app windows, measured as system `MemAvailable`:

| Point | MemAvailable | Processes |
|---|---|---|
| Before close | 4490 MiB | 17 |
| 6 s after `SIGTERM` | 5552 MiB | 0 |
| **Released** | **1062 MiB** | — |

Chromium released essentially all of its footprint within 6 s of the app
windows closing. Comparable recovery for the native harness was observed
implicitly in the unload test (terminate → 220 MiB residual).

---

## 8. CPU observations

| Arm | 1 app | 3 apps | 5 apps |
|---|---|---|---|
| Chrome | 29.2 % | 22.2 % | 35.1 % |
| Brave | 18.9 % | 34.9 % | 90.6 % |
| Native | 6.4 % | 62.8 % | 91.6 % |

These are **10–12 s window averages that include page activity**, not idle
figures. The native harness was the quietest at one app (6.4 %) and the busiest
at five (91.6 %), consistent with five WebProcesses each animating/running
timers with no background throttling.

One Brave 5-app run recorded 180 % of one core — a loading spike. It is left in
the raw data, not smoothed away.

**Idle CPU over ten minutes: NOT MEASURED.** No claim is made about it.

---

## 9. Load times measured (native harness)

| URL | Initial load | After unload+reload |
|---|---|---|
| youtube.com | 4422 ms (smoke3) / 6198 ms (unload) | reloaded successfully |
| reddit.com | 385 ms / 484 ms | reloaded successfully |
| wikipedia.org | **no FINISHED event captured** | — |
| example.com | 2012 ms | — |

Wikipedia rendering correctly but not emitting a captured `FINISHED` is a
harness hook limitation (see `HARNESS_REPORT.md` §4), not a page failure.

---

## 10. What the data supports and does not support

**Supported:**

- WebKitGTK 6 uses more memory than Chromium for the same unauthenticated apps,
  growing with app count (+1.4 % → +29 % → +49 %).
- Per-app marginal cost is ~2–4× higher in WebKitGTK 6.
- Unloading WebProcesses recovers ~82 % of memory but destroys the page.
- Chromium releases its memory promptly on close.
- The Rust host's own footprint is negligible.

**Not supported:**

- Any claim of an overall NEXUS memory advantage. None was observed.
- Any claim about suspended (as opposed to unloaded) apps — no such API found.
- Any claim about idle CPU, cold starts, or switching latency — not measured.
- Any claim about authenticated app behaviour — not tested.
- Any claim that Brave's lower footprint means better engine efficiency.

---

## 11. Gate C verdict

| Gate C requirement | Status |
|---|---|
| Comparison conditions sufficiently equivalent | ⚠️ **partially** — same session/resolution/URLs/auth state, but BravexShields confound and no cold/warm separation |
| Process-tree measurement validated | ✅ cross-checked against process counts; RSS-vs-PSS error quantified |
| Raw data preserved | ✅ 61 files in `raw/` |
| Repetitions completed where safe | ✅ 3 per configuration (one Brave run flagged) |
| Limitations documented | ✅ this document and `HARNESS_REPORT.md` |

**Gate C: PASS WITH CAVEATS.** The Chrome↔Native comparison is usable; the
Brave arm is **INCONCLUSIVE as an engine comparison** because of Shields.
