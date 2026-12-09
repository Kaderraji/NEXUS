# NEXUS — Phase 0 Benchmark Results

**Every number in this file was measured on this machine on 2026-12-09.**
Nothing is estimated, extrapolated or invented. Raw per-process data is in
`raw/*.json`. Where a measurement could not be taken, the row says
**NOT MEASURED** rather than carrying a guess.

---

## 0. Measurement conditions

| Item | Value |
|---|---|
| Date/time | 2026-12-09, 17:15–17:36 UTC |
| Host | Ubuntu 26.04.1 LTS, kernel 7.0.0-44-generic, x86_64 |
| CPU | Intel i7-1065G7, 4C/8T |
| RAM | 10.9 GiB total; ~5.3–5.7 GiB available during runs |
| Swap in use | 2.9 GiB zram + ~0.55 GiB swap file (already high before testing) |
| GPU | Intel Iris Plus G7, Mesa 26.2.4 |
| Session | Wayland, GNOME, 1920x1080 |
| Chrome | 158.0.8127.107 (`--headless=new`) |
| WebKitGTK | 2.52.6 (via WebKit2GTK-4.1 / GTK3 proxy) |
| Metric | PSS summed over process tree, `/proc/<pid>/smaps_rollup` |
| Repeats | 3 per configuration |
| Settle | 20–30 s before sampling |
| CPU window | 8–10 s |

**Background load was not quiesced.** Brave (with a PWA window), GNOME Shell,
two text editors and the Freebuff agent were running throughout. Absolute
numbers therefore include system noise; the *comparison* is still valid because
both arms ran under the same conditions.

---

## 1. Headline comparison (PSS, MiB, mean of 3 runs)

| Configuration | Chrome baseline | WebKitGTK proxy | WebKit / Chrome |
|---|---|---|---|
| Idle (blank page) | **379.8** | NOT MEASURED | — |
| 1 web app | **598.3** | **627.7** | 1.05× |
| 3 web apps | **732.8** | **1210.9** | **1.65×** |
| 5 web apps | **852.1** | **1724.1** | **2.02×** |

> **The native WebKitGTK host used more memory than Chrome in every
> configuration where both were measured, and the gap widens with app count.**

This is the opposite of the project's stated optimization objective. It is
reported here as measured, not softened.

---

## 2. Chrome baseline — full results

One Chrome instance, N DevTools targets, throwaway profile.

| Config | Run 1 | Run 2 | Run 3 | Mean PSS | USS | RSS sum | CPU % (1 core) | Procs |
|---|---|---|---|---|---|---|---|---|
| `idle` | 377.8 | 381.8 | 379.9 | **379.8** | 207.7 | 1348.2 | 13.4 | 16–17 |
| `app1` | 615.2 | 589.4 | 590.2 | **598.3** | 401.8 | 1746.6 | 15.2 | 18–19 |
| `app3` | 729.2 | 725.7 | 743.4 | **732.8** | 507.1 | 1977.6 | 42.4 | 20–21 |
| `app5` | 806.5 | 864.3 | 885.4 | **852.1** | 633.7 | 2251.2 | 42.7 | 19 |

Observations:

- Spread within a configuration is small for `idle`/`app1` (±2%) and larger for
  `app3`/`app5` (±5%), consistent with background pages still settling.
- **RSS sum overstates by 2.4–3.5×.** At `idle`, RSS sum is 1348 MiB against a
  true PSS of 380 MiB. Any tool that sums RSS will report nonsense.
- Marginal cost per additional app is small: 1→3 apps adds 134 MiB, 3→5 adds
  119 MiB. Chrome's shared browser/GPU/network processes amortise well, and
  background targets are frozen.
- CPU at `app3`/`app5` (~42% of one core) reflects pages that were still
  animating/loading during the window. **This is not idle CPU.**

### Per-process shape (Chrome, 5 apps, run 3)

```
total PSS 885.4 MiB across 19 processes, 18 alive
  browser main process   122.1 MiB
  renderer (YouTube)     164.8 MiB
  renderer               129.0 MiB
  renderer               121.2 MiB
  gpu process             81.5 MiB
  network service         53.3 MiB
  utility/other           ~213 MiB across remaining processes
```

One browser process tree serves all five apps.

---

## 3. WebKitGTK proxy — full results

GTK3 + WebKit2GTK-4.1, one `Gtk.Window` + `WebKit.WebView` per URL.

| Config | Run 1 | Run 2 | Run 3 | Mean PSS | USS | RSS sum | CPU % (1 core) | Procs |
|---|---|---|---|---|---|---|---|---|
| `w1` | 652.3 | 599.2 | 631.7 | **627.7** | 513.6 | 959.8 | 11.1 | 7 |
| `w3` | 1196.8 | 1205.7 | 1230.2 | **1210.9** | 1051.4 | 1899.4 | 28.6 | 9 |
| `w5` | 1674.7 | 1742.2 | 1755.4 | **1724.1** | 1554.9 | 2881.3 | 24.5 | 12 |

Observations:

- Marginal cost per additional view is **large and roughly linear**:
  1→3 views adds 583 MiB, 3→5 adds 513 MiB (~250 MiB per view).
- Process count grows by exactly one per view (7 → 9 → 12), confirming the
  **one-WebProcess-per-WebView** default process model.
- USS is a much larger share of PSS here (90% at `w5`) than for Chrome (74%),
  i.e. WebKit's memory is mostly *private* — it cannot be shared between apps.
  This is the structural reason the totals diverge.

### Per-process shape (WebKit, 5 views, run 3)

```
total PSS 1755.4 MiB across 12 processes, 9 alive
  WebKitWebProcess (x5)  1599.2 MiB   <- ~320 MiB per view
  python3 host             95.8 MiB   <- would be Rust/GTK in NEXUS
  WebKitNetworkProcess     60.4 MiB
  bwrap sandbox helpers     0.0 MiB  (shared)
  glycin-svg decoders       0.0 MiB
```

Each `WebKitWebProcess` carries its own JavaScriptCore heap and engine
baseline. Nothing is shared between apps, and **nothing throttled the
background views** during the run.

---

## 4. Startup and page-load timings

| Measurement | Value | Notes |
|---|---|---|
| Chrome → DevTools ready | **308 ms** | cold-ish launch, throwaway profile, `about:blank` |
| WebKit harness → helper processes up | **555 ms** | first run (`w1-r1`) |
| `example.com` load (WebKit) | 1561 ms | smoke test |

### Page-load times, WebKitGTK proxy, all six sites (single run)

| Site | Load time | Result |
|---|---|---|
| WhatsApp Web | 10,193 ms | finished |
| Telegram Web | 5,247 ms | finished |
| Gmail | 14,662 ms | finished |
| **Google Meet** | **never finished** | no `FINISHED` event within the 15 s hold; **no failure reported** |
| YouTube | 9,974 ms | finished |
| Discord | 5,925 ms | finished |

Caveats:

- These are **single runs**, not repeated — treat as indicative only.
- All six loaded **simultaneously** in one process, so they compete for CPU and
  network. Individual cold-load times would be lower.
- "Finished" means the `load-changed == FINISHED` signal fired. It does **not**
  mean the app is usable — these are unauthenticated landing/login pages.
- Meet not firing `FINISHED` is expected for a page that keeps loading
  resources; it is **not** evidence of incompatibility, and equally is **not**
  evidence of compatibility.

---

## 5. Derived comparisons

| Comparison | Result |
|---|---|
| WebKit vs Chrome, 1 app | +29.4 MiB (+4.9%) — within noise |
| WebKit vs Chrome, 3 apps | +478.1 MiB (+65%) |
| WebKit vs Chrome, 5 apps | +872.0 MiB (+102%) |
| Chrome marginal cost, app 1→5 | +253.8 MiB total (~63 MiB/app) |
| WebKit marginal cost, view 1→5 | +1096.4 MiB total (~274 MiB/view) |
| Chrome RSS overstatement | 2.4×–3.5× |
| WebKit RSS overstatement | 1.5×–1.7× |

The per-app marginal cost is the number that matters for a multi-app manager,
and it is **~4× higher** for the WebKit proxy.

---

## 6. Compatibility testing — NOT PERFORMED

The brief lists twelve behaviours to evaluate per site. **None were tested**,
because every one requires an authenticated session, and Phase 0 forbids
bypassing authentication.

| Behaviour | Status | Why |
|---|---|---|
| Page loading | ⚠️ partially measured | load times above; no functional check |
| Authentication | ❌ NOT TESTED | requires user credentials |
| Persistent sessions | ❌ NOT TESTED | requires login |
| JavaScript functionality | ❌ NOT TESTED | requires login |
| Service worker behaviour | ❌ NOT TESTED | requires login |
| IndexedDB | ❌ NOT TESTED | requires login |
| Notifications | ❌ NOT TESTED | requires login + portal consent |
| Audio | ❌ NOT TESTED | requires login |
| Video | ❌ NOT TESTED | requires login + codec check |
| Camera/microphone | ❌ NOT TESTED | requires login + consent |
| Clipboard | ❌ NOT TESTED | requires login |
| File upload/download | ❌ NOT TESTED | requires login |

**No website is claimed compatible.** A page returning HTTP 200 and firing
`FINISHED` says nothing about PWA functionality.

---

## 7. Measurements explicitly NOT taken

| Requested by brief | Status | Reason |
|---|---|---|
| Idle browser memory | ✅ done | 379.8 MiB PSS |
| One / three / five active apps | ✅ done | see §1 |
| CPU consumption | ⚠️ partial | 8–10 s windows only; **not** steady-state idle |
| **Idle CPU over ten minutes** | ❌ **NOT MEASURED** | would need a 10-minute unattended run; not performed |
| NEXUS feasibility configuration | ⚠️ **PROXY ONLY** | no GTK4/WebKitGTK-6 harness could be built (no toolchain, no dev headers, no `WebKit-6.0` typelib) |
| Startup time (NEXUS) | ❌ NOT MEASURED | NEXUS does not exist |
| Application switching time | ❌ NOT MEASURED | no UI to switch |
| Memory after closing applications | ❌ NOT MEASURED | no app lifecycle |
| Cold vs warm launch separation | ❌ NOT MEASURED | cannot drop page cache without root |
| `smem` cross-check | ❌ NOT MEASURED | `smem` not installed |
| `pidstat`/`vmstat` corroboration | ❌ NOT USED | sampler reads `/proc` directly; tools present but unused |

---

## 8. Threats to validity

1. **Proxy engine.** GTK3/WebKit2GTK-4.1, not GTK4/WebKitGTK-6.0. Engine core
   is identical (2.52.6); widget layer is not.
2. **Different host language.** Python host (~96 MiB) vs Chrome's C++ binary.
   A Rust host would be lighter, which would *narrow* the gap slightly — but
   not by 872 MiB.
3. **Chrome ran headless.** `--headless=new` has no window chrome and may
   differ from a windowed PWA. Background targets were frozen, which is
   realistic for PWAs but is a real advantage Chrome has.
4. **Unauthenticated pages.** Login pages are much lighter than a loaded
   WhatsApp or Gmail inbox. Both arms are equally affected, but absolute values
   are not representative of real use.
5. **Noisy system.** Brave + GNOME Shell + editors were running. Both arms
   share the noise.
6. **Single machine, single session.** No cross-validation.
7. **Swap pressure.** The machine was already swapping; heavy runs may have
   pushed pages out, deflating PSS for the heavier arm.
8. **CPU windows are short** and include post-load animation, so CPU numbers
   are upper bounds, not idle figures.

---

## 9. What the data does and does not support

**Supported by the data:**

- Chrome amortises multiple web apps very efficiently (one shared browser
  tree; ~63 MiB marginal PSS per app).
- WebKitGTK's default one-process-per-view model costs ~250–320 MiB per view
  and does not share memory between apps.
- Summing RSS is invalid and overstates by 1.5–3.5×.
- Both engines load all six target sites without a reported load failure.

**NOT supported by the data:**

- Any claim that NEXUS will use less memory than Chrome PWAs. **The evidence
  points the opposite way.**
- Any claim about authenticated app behaviour.
- Any claim about idle CPU over time.
- Any claim that GTK4/WebKitGTK 6 behaves like the GTK3/4.1 proxy.
- Any claim about `WebKitMemoryPressureSettings`, shared-process mode, or
  background suspension — none were tested.

---

## 10. Performance verdict

**Performance validation: UNVERIFIED — with a negative signal.**

The central question ("lower total resource overhead than browser PWAs") could
not be answered affirmatively. The only measurement available shows the native
WebKitGTK host consuming roughly **twice** the memory of Chrome at five apps.
That does not prove NEXUS cannot win — memory-pressure tuning, selective
unloading and a lighter Rust host are all untested levers — but it does mean
the optimization premise is **currently unsupported and must not be assumed**.
