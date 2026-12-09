# NEXUS — Phase 0 Benchmark Plan

**Purpose:** define a reproducible procedure for answering one question:

> Can a native GTK4 + WebKitGTK application host multiple independent web
> applications with lower total resource overhead than separate
> browser-installed PWAs?

This document is the *method*. Measured values are in `BENCHMARK_RESULTS.md`.

---

## 1. What is being compared

| Arm | Description | Status in Phase 0 |
|---|---|---|
| **A — Browser baseline** | One Chrome instance hosting N web-app targets, sharing browser/GPU/network processes | ✅ measured |
| **B — Native host** | GTK + WebKitGTK hosting N `WebKitWebView`s, one WebProcess per view | ⚠️ measured via **proxy** (GTK3 + WebKit2GTK-4.1) |
| **C — NEXUS** | The real application | ❌ **does not exist** — not measured, not estimated |

Arm C is deliberately absent. Phase 0 forbids building NEXUS, so no NEXUS
number appears anywhere in this project. Arm B is a proxy and is labelled as
such everywhere it is reported.

---

## 2. Metrics

| Metric | Definition | Primary? |
|---|---|---|
| **PSS** | Proportional Set Size, summed over the process tree, from `/proc/<pid>/smaps_rollup` | ✅ **primary** |
| USS | `Private_Clean + Private_Dirty`, summed over tree | secondary |
| RSS (sum) | Resident set summed over tree — **double counts shared pages** | reported only to demonstrate the error |
| CPU % | `(Δ utime+stime) / CLK_TCK / window × 100`, i.e. percent of **one** core | secondary |
| Process count | Number of processes in the tree | secondary |
| Page load time | `load-changed == FINISHED` minus `load_uri()` call | secondary |
| Startup time | Launch → first helper process / DevTools ready | secondary |

### Why PSS is primary

Summing RSS across a browser tree is wrong. Measured on this machine:

```
Chrome, 5 apps:  RSS sum = 2251 MiB   PSS = 852 MiB   (2.6× overstatement)
```

Shared libraries, the GPU process's shared buffers and Chromium's shared
memory regions are mapped into many processes. PSS divides each shared page by
the number of sharers, giving a defensible attribution. **Every headline number
in this project uses PSS.**

### Known limitations of PSS

- PSS is a snapshot; it changes as pages allocate and the kernel reclaims.
- PSS does not capture memory that has been swapped out (this machine swaps
  heavily — see `SYSTEM_REPORT.md` §2).
- PSS cannot attribute GPU/driver memory held outside the process tree.
- PSS says nothing about *latency* — a low-PSS app that thrashes is worse than
  a high-PSS app that is idle.

---

## 3. Configurations

| Config | Apps |
|---|---|
| `idle` | `about:blank` only |
| `app1` | YouTube |
| `app3` | YouTube, Discord, Telegram Web |
| `app5` | YouTube, Discord, Telegram Web, WhatsApp Web, Gmail |

Target URLs (from the brief):

```
https://web.whatsapp.com
https://web.telegram.org
https://mail.google.com
https://meet.google.com
https://www.youtube.com
https://discord.com/app
```

Google Meet was excluded from the memory configurations because it requires
sign-in and camera access; it was included in the page-load test only.

---

## 4. Controls applied

| Control | How it was enforced |
|---|---|
| Identical websites | same URL list for both arms |
| Identical page state | both arms unauthenticated; no logins performed |
| Identical resolution | `--window-size=1600,900`; desktop 1920x1080 |
| Identical GPU settings | no flags overriding GPU; Mesa 26.2.4 for both |
| Fresh profile per run | throwaway `--user-data-dir` under `/tmp`, deleted after |
| No user-profile contamination | the user's real Chrome/Brave profiles were never opened |
| Repeats | 3 runs per configuration (idle: 3) |
| Settle time | 20–30 s after launch before sampling |
| CPU window | 8–10 s sampling window |
| Raw data preserved | every run writes a JSON file under `raw/` |

### Controls that could NOT be applied

| Control | Why not |
|---|---|
| Cold vs warm launch separation | no reliable way to drop page cache without root; all runs are "warm-ish" |
| Identical process model | Chrome freezes background tabs; WebKitGTK does not. This is an engine property, not a controllable variable |
| Identical engine version | Chrome 158 vs WebKit 2.52.6 — different engines by definition |
| Identical host language | Chrome is C++; the WebKit host was Python (GTK3), NEXUS would be Rust |
| Quiet system | Brave, GNOME Shell, editors and Freebuff were running throughout |

---

## 5. Procedure — Arm A (Chrome baseline)

```
1. Launch one Chrome instance:
     google-chrome --headless=new \
       --user-data-dir=/tmp/nexus-bench-<label>-<pid> \
       --remote-debugging-port=<port> \
       --no-first-run --no-default-browser-check \
       --disable-sync --window-size=1600,900 about:blank
2. Poll http://127.0.0.1:<port>/json/version until it answers (startup time).
3. For each URL: PUT http://127.0.0.1:<port>/json/new?<url-encoded-url>
   (headless mode rejects multiple URL arguments on the command line).
4. Wait <settle> seconds.
5. Sample the process tree rooted at the Chrome PID for <window> seconds.
6. SIGTERM the instance, then SIGKILL; delete the throwaway profile.
```

Script: `scripts/run_chrome_bench.sh`
Sampler: `scripts/measure_tree.py`

## 6. Procedure — Arm B (WebKitGTK proxy)

```
1. Launch scripts/webkit_harness.py with N URLs.
   Each URL gets its own Gtk.Window + WebKit.WebView (one WebProcess each).
2. Wait until >= 2 helper processes exist (WebKitWebProcess, WebKitNetworkProcess).
3. Wait <settle> seconds.
4. Sample the process tree rooted at the harness PID for <window> seconds.
5. SIGTERM the harness; helper processes exit with it.
```

Script: `scripts/run_webkit_bench.sh`

### Why a proxy, and what it invalidates

The target is GTK4 + WebKitGTK **6.0**. This machine has:

- `libwebkitgtk-6.0-4` (runtime) ✅
- `WebKit-6.0` GObject typelib ❌
- `libwebkitgtk-6.0-dev` headers ❌
- no Rust toolchain ❌

So a GTK4/WebKitGTK-6 harness could not be built without installing packages,
which Phase 0 forbids. The harness therefore uses **GTK3 + WebKit2GTK-4.1**,
which *is* fully installed.

What this preserves: the **WebKit engine core is the same version (2.52.6)**,
the same process model (one WebProcess per view), the same sandbox (bubblewrap),
the same network process. Memory behaviour of the web processes should be
representative.

What this does **not** preserve: GTK3 vs GTK4 widget/compositor overhead, the
GTK4 renderer's memory profile, and the Rust host's footprint (the Python host
contributes ~96 MiB PSS, which a Rust host would not).

**Therefore Arm B numbers are indicative, not authoritative.** They are
sufficient to detect a 2× difference; they are not sufficient to declare a
winner.

---

## 7. Procedure — page-load and compatibility checks

```
For each of the six URLs, in the WebKit harness:
  record monotonic time at load_uri()
  record monotonic time at load-changed == FINISHED
  record any load-failed signal
```

Compatibility checks (auth, service workers, IndexedDB, notifications, audio,
video, camera/mic, clipboard, uploads/downloads) **require interactive
authentication** and were **not performed**. See `BENCHMARK_RESULTS.md` §6.

---

## 8. Safety rules for running these benchmarks

These were followed and must be followed again:

1. Never touch the user's real browser profile. Always a throwaway
   `--user-data-dir` under `/tmp`.
2. Never kill a browser process that the script did not start. Kill by exact
   PID and by matching the unique profile path only.
3. Abort if `MemAvailable` drops below ~1 GiB.
4. Do not run the 5-app configuration while the machine is already swapping
   heavily.
5. Delete throwaway profiles after each run.

---

## 9. What a complete Phase 1 benchmark must add

| Missing test | Why it matters |
|---|---|
| Real GTK4 + WebKitGTK 6 harness in Rust | removes the proxy caveat entirely |
| `WebKitMemoryPressureSettings` tuning | the most plausible lever for the memory goal |
| `SHARED_SECONDARY_PROCESS` comparison | quantifies the isolation/memory trade-off |
| Background suspension on/off | the core NEXUS feature, currently unmeasured |
| 10-minute idle CPU | the brief asks for it; not done in Phase 0 |
| Cold launch (cache dropped) | needs root or a reboot between runs |
| App switching latency | needs a real UI |
| Memory after closing apps | needs a real app lifecycle |
| Authenticated sessions | the only way to test service workers, notifications, calls |
| 8 GB RAM simulation | the target device is 8 GB; this machine has 10.9 GiB |

---

## 10. Reproducing Phase 0 exactly

```bash
cd nexus/research/phase-0/scripts

# Chrome baseline (3 repeats each)
for r in 1 2 3; do
  NEXUS_SETTLE=20 NEXUS_WINDOW=8 bash run_chrome_bench.sh idle-r$r about:blank
  NEXUS_SETTLE=20 NEXUS_WINDOW=8 bash run_chrome_bench.sh app1-r$r https://www.youtube.com
  NEXUS_SETTLE=25 NEXUS_WINDOW=8 bash run_chrome_bench.sh app3-r$r \
    https://www.youtube.com https://discord.com/app https://web.telegram.org
  NEXUS_SETTLE=30 NEXUS_WINDOW=10 bash run_chrome_bench.sh app5-r$r \
    https://www.youtube.com https://discord.com/app https://web.telegram.org \
    https://web.whatsapp.com https://mail.google.com
done

# WebKitGTK proxy (3 repeats each)
for r in 1 2 3; do
  NEXUS_SETTLE=25 NEXUS_WINDOW=8 NEXUS_HOLD=50 bash run_webkit_bench.sh w1-r$r \
    https://www.youtube.com
  NEXUS_SETTLE=25 NEXUS_WINDOW=8 NEXUS_HOLD=50 bash run_webkit_bench.sh w3-r$r \
    https://www.youtube.com https://discord.com/app https://web.telegram.org
  NEXUS_SETTLE=30 NEXUS_WINDOW=10 NEXUS_HOLD=60 bash run_webkit_bench.sh w5-r$r \
    https://www.youtube.com https://discord.com/app https://web.telegram.org \
    https://web.whatsapp.com https://mail.google.com
done
```

Each run writes `raw/<engine>-<label>.json` with per-process PSS/RSS/USS/CPU.
