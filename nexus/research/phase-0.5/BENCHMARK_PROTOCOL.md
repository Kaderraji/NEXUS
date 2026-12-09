# Phase 0.5 — Benchmark Protocol

The procedure actually used. It is written so it can be repeated exactly.

---

## 1. Questions

| ID | Question |
|---|---|
| Q1 | Is WebKitGTK 6 more memory-intensive than Chrome under equivalent conditions? |
| Q2 | Does a native Rust host change the Phase 0 result? |
| Q3 | Can WebKit memory management / unloading reduce memory acceptably? |
| Q4 | Is the Chrome/Brave fallback technically viable? |
| Q5 | Is there enough evidence to justify building NEXUS? |

---

## 2. Arms

| Arm | Implementation | Runs |
|---|---|---|
| **A — Chrome** | 158.0.8127.107, real `--app=` windows, one browser instance, throwaway profile | 9 (3 configs × 3) |
| **B — Brave** | 158.1.100.62, real `--app=` windows, throwaway profile | 9 |
| **C — Native** | `nexus-bench-harness`, GTK4 4.22.4 + WebKitGTK 6 2.52.6, one `NetworkSession` + one window + one `WebView` per app | 9 |

No headless mode was used for the primary comparison. All arms ran windowed
under the same Wayland session at 1920×1080.

---

## 3. Configurations

Identical URL sets across all three arms:

| Config | URLs |
|---|---|
| 1 app | `https://www.youtube.com` |
| 3 apps | youtube, `https://www.wikipedia.org`, `https://www.reddit.com` |
| 5 apps | 3-app set + `https://mail.google.com`, `https://web.telegram.org` |

All pages were in an **unauthenticated** state. No credentials were used, stored
or inspected.

---

## 4. Measurement

### Metric

**PSS** (Proportional Set Size) summed over the process tree, read from
`/proc/<pid>/smaps_rollup`. USS = `Private_Clean + Private_Dirty`. RSS sum is
recorded only to demonstrate overcounting.

### Sampling

| Parameter | 1 and 3 apps | 5 apps |
|---|---|---|
| Settle before sampling | 20 s | 25–30 s |
| Sampling window | 10 s | 10–12 s |
| Samples in window | 5 | 5 |
| Reported | mean and peak PSS, final USS/RSS, CPU %, process count | same |

CPU is `(Δ utime+stime)/CLK_TCK / window × 100`, i.e. percent of **one** core.
It is measured during the window, which still includes some page activity, so
it is an **upper bound on steady-state CPU, not idle CPU**.

### Process-tree attribution

- Native harness: descendants of the harness PID.
- Chrome/Brave: processes whose `/proc/<pid>/cmdline` contains the unique
  throwaway `--user-data-dir` path. This was necessary because Chromium
  re-parents its processes, so a naive child walk misses them.

### System context

`MemAvailable` and swap usage were recorded before and after every run.

---

## 5. Safety gates

Each run checked `MemAvailable ≥ 1500 MiB` before starting. If below, the batch
aborted. Throughout Phase 0.5, `MemAvailable` stayed between ~4.5 and ~5.9 GiB;
no OOM event occurred and the desktop never became unresponsive.

Isolation rules:

- Every browser run used `--user-data-dir=/tmp/nexus-<engine>-<label>-<pid>`.
- The user's real Chrome/Brave profiles were never opened.
- Teardown matched on the unique profile path only, never on a process name.
- Profiles were deleted after each run.

---

## 6. Unload experiment (Q3)

Separate run, 3 views, 60 s hold:

| Time | Event |
|---|---|
| t+0 | 3 views load |
| t+20 | `terminate_web_process()` called on all views |
| t+35 | `load_uri()` re-issued on all views |
| t+60 | report, shutdown |

PSS was sampled every 2 s for the whole run (`scripts/pss_timeline.py`).

This distinguishes two states explicitly:

- **Terminate/unload** — the WebProcess is destroyed. Memory is released; all
  transient page state is lost.
- **Reload** — the page is fetched and rendered again. Memory returns to roughly
  its previous level.

The harness has **no** "suspend" mode, because no WebKitGTK API was found that
suspends a page while preserving it. Nothing here is a suspension measurement.

---

## 7. What was NOT measured

| Item | Status | Reason |
|---|---|---|
| Cold launch (cache dropped) | **NOT MEASURED** | needs root to drop page cache, or a reboot between runs |
| Warm launch | partially | every run reuses a fresh profile, so all runs are "cold-ish" |
| 10-minute idle CPU | **NOT MEASURED** | out of the practical scope of this phase; CPU windows are 10–12 s |
| App switching latency | **NOT MEASURED** | no UI to switch |
| Background/idle operation | **NOT MEASURED** | would require minutes-long steady-state sampling |
| Memory after closing one of N apps | partially — full-close recovery measured for Chrome only |
| Authenticated behaviour | **NOT MEASURED** | requires user-supervised login |
| `smem` cross-check | **NOT MEASURED** | `smem` not installed (not authorized) |
| Peak-of-process PSS | **NOT MEASURED** | samples tree totals, not per-process peaks |

Every unmeasured item is labelled as such in `BENCHMARK_RESULTS.md` and is not
estimated anywhere.

---

## 8. Reproduce

```bash
cd research/phase-0.5

# Chrome
NEXUS_SETTLE=20 NEXUS_WINDOW=10 bash scripts/run_web_app_bench.sh chrome c1-r1 https://www.youtube.com

# Brave
NEXUS_SETTLE=20 NEXUS_WINDOW=10 bash scripts/run_web_app_bench.sh brave b1-r1 https://www.youtube.com

# Native harness
NEXUS_SETTLE=25 NEXUS_WINDOW=10 NEXUS_HOLD=50 bash scripts/run_harness_bench.sh w1-r1 https://www.youtube.com

# Unload experiment
./target/release/nexus-bench-harness --urls URL1 URL2 URL3 --hold 60 \
  --terminate-after 20 --reload-after 15 \
  --profile-root /tmp/nexus-unload --json raw/unload-loads.json
```

Raw output lands in `research/phase-0.5/raw/`.
