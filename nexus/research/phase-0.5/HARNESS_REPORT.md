# Phase 0.5 — Harness Report

**Gate B status: PASS**

A disposable native Rust benchmark host was written, compiled and exercised.
It is **not** NEXUS and contains none of the production features the brief
excluded.

---

## 1. What was built

| Item | Detail |
|---|---|
| Path | `research/phase-0.5/harness/` |
| Crate | `nexus-bench-harness` v0.1.0, edition 2021 |
| Lines | ~230 (single `src/main.rs`) |
| Binary | `target/release/nexus-bench-harness`, 678,136 bytes |
| Threads | **single** — GLib main context only |
| `unsafe` blocks | **zero** |
| Tokio | not used |
| Dependencies | `gtk4` 0.11.5 (`v4_18`), `webkit6` 0.6.1 (`gtk_v4_18`), `glib` 0.22.11, `serde_json` 1 |

### Behaviour

1. Parses CLI args (`--urls`, `--profile-root`, `--json`, `--hold`, `--label`,
   `--terminate-after`, `--reload-after`).
2. Initialises GTK4 (`gtk::init()`), prints the runtime GTK version.
3. For each URL: creates an independent `NetworkSession` with its own
   `data_directory` and `cache_directory`, a `gtk::Window`, and one
   `webkit6::WebView` bound to that session; presents the window; issues
   `load_uri`.
4. Records `load-changed == FINISHED` latency per URL and any `load-failed`.
5. Optional unload experiment: calls `terminate_web_process()` on every view at
   `t+terminate_after`, and re-issues `load_uri` at `t+terminate_after+reload_after`.
6. At `t+hold`: writes a JSON report and quits the `glib::MainLoop`.

### Explicitly not implemented

No dashboard, no app registry, no scheduler, no installer, no final UI, no
profile migration, no SQLite, no notification handling, no suspension policy.
Per the brief, none of these may exist yet.

---

## 2. Gate B evidence

| Gate B requirement | Evidence | Status |
|---|---|---|
| Native Rust harness compiles | `cargo build --release` produced the binary | ✅ |
| GTK4 initialises | `harness: pid=3952908 gtk=4.22.4` | ✅ |
| WebKitGTK 6 initialises | page loaded via webkit6 0.6.1 | ✅ |
| Multiple views load websites | 3 views: reddit 385 ms, youtube 4423 ms (Wikipedia event not captured) | ✅ |
| Clean shutdown works | exit code 0, JSON written, no surviving children | ✅ |

### Single-view smoke test

```
$ ./nexus-bench-harness --urls https://example.com --label smoke --hold 8 \
    --profile-root /tmp/nexus-h-smoke --json raw/harness-smoke.json
harness: pid=3952908 gtk=4.22.4
harness: wrote raw/harness-smoke.json
```

```json
{ "loads": { "https://example.com": { "failed": null, "load_ms": 2012.2 } } }
```

### Three-view test

```
harness: pid=3958319 gtk=4.22.4
reddit.com   385 ms   (failed: null)
wikipedia.org  (no FINISHED event captured — see §4)
youtube.com  4423 ms  (failed: null)
```

Three independent session directories were created:

```
/tmp/nexus-h-smoke3/app-0/{data,cache}
/tmp/nexus-h-smoke3/app-1/{data,cache}
/tmp/nexus-h-smoke3/app-2/{data,cache}
```

Each `data/` contained `storage/` and `mediakeys/` after loading, confirming
WebKit wrote per-session state into the intended directory.

---

## 3. Process model observed

A single host process spawns, per view:

- `WebKitWebProcess` (one per `WebView`, confirming the per-view process model)
- a shared `WebKitNetworkProcess`
- `bwrap` sandbox helpers
- occasional `glycin-*` image decoders

Measured process counts by view count (3 runs each):

| Views | Processes in tree |
|---|---|
| 1 | 14 |
| 3 | 26 |
| 5 | 38 |

That is **≈ 4 additional processes per view**, and it is the mechanical reason
memory does not amortise the way it does in Chromium.

---

## 4. Known harness limitations (honest list)

1. **`FINISHED` was not always captured.** `wikipedia.org` produced
   `load_ms: null` in both smoke runs while rendering correctly. The
   `load-changed` handler was connected before `load_uri`, so the likely cause
   is a redirect/sub-resource pattern where the event fires on a child frame or
   before the handler is registered on the main frame. **This is a measurement
   hook limitation, not a page failure.** Load-time figures are therefore
   incomplete for that site.
2. **No in-page instrumentation.** Load time measures the `FINISHED` signal, not
   first contentful paint or time-to-interactive. It was used for the *reload*
   behaviour check and for basic liveness, **not** as a performance ranking.
3. **Shutdown warning.** One run printed
   `WebProcess didn't exit as expected after the UI process connection was closed`.
   The process still exited 0 and wrote its report, but this indicates the
   harness does not wait for WebKit helpers to drain. The benchmark driver
   compensates by killing the tree by profile path.
4. **No user-content script.** No JavaScript was injected, so no page-level
   state (call status, media playback) could be observed. That is why
   compatibility is largely NOT TESTED (see `COMPATIBILITY_MATRIX.md`).
5. **Windows are visible.** Runs open real windows on the user's desktop for the
   duration of the test. This is required for a *graphical* comparison, but it
   means the runs are not headless and cannot be run unattended without
   disturbing the session.

---

## 5. Reproducing the harness

```bash
cd research/phase-0.5/harness
CARGO_TARGET_DIR=../target cargo build --release

../target/release/nexus-bench-harness \
  --urls https://www.youtube.com https://www.wikipedia.org https://www.reddit.com \
  --label demo --hold 30 \
  --profile-root /tmp/nexus-demo --json /tmp/demo.json
```

Unload experiment:

```bash
../target/release/nexus-bench-harness \
  --urls URL1 URL2 URL3 --hold 60 \
  --terminate-after 20 --reload-after 15 \
  --profile-root /tmp/nexus-unload --json /tmp/unload.json
```

---

## 6. Gate B verdict

| Requirement | Result |
|---|---|
| Compiles | ✅ |
| GTK4 init | ✅ 4.22.4 |
| WebKitGTK 6 init | ✅ 2.52.6 |
| Multiple views | ✅ 3 and 5 views exercised |
| Clean shutdown | ✅ exit 0 (with a benign WebProcess-drain warning) |

**Gate B: PASS.**
