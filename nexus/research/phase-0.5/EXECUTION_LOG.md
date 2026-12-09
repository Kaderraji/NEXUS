# Phase 0.5 — Execution Log

Chronological record. Times UTC, 2026-12-09.

---

## 1. Artifact audit (Phase 0 verification)

Commands:

```bash
find research -maxdepth 1 -type d
ls raw/ | sort
python3 -c "json.load(...)"      # every raw file
```

| Check | Result |
|---|---|
| Phase 0 documents present | 7/7 |
| Raw files | 49 (+ 2 load files) → 50 total |
| Valid JSON | 23 valid, 6 "invalid" |
| The 6 "invalid" | `chrome-*-targets.json` — these are **JSONL**, one record per line, by design. Not corrupt |
| Measurement runs represented | 22 runs (idle 3, app1 3, app3 3, app5 3, w1 3, w3 3, w5 3, plus smoke) |
| PSS double-count check | Phase 0 summed PSS from `smaps_rollup` per PID; values are additive and were cross-checked against process counts. No parent/child double count because each PID is visited once via a seen-set |
| Reproducibility problems found | Phase 0 Chrome ran **headless**; WebKit used GTK3/Python. Both corrected in Phase 0.5 |

Phase 0 files were **not modified**.

---

## 2. Pre-install checks

```bash
apt-cache policy rustc cargo libgtk-4-dev libadwaita-1-dev libwebkitgtk-6.0-dev
apt-get -s install --no-install-recommends <the five packages>
apt-cache show <27 packages> | awk '/^Installed-Size:/{s+=$2}'
df -h /
```

Results: candidates 1.93.1 / 4.22.4 / 1.9.1 / 2.52.6; transaction
**27 new, 0 upgraded, 0 removed**, ~377 MiB; 12 GiB free.

---

## 3. Privilege blocker

```
$ sudo -n true
sudo: interactive authentication is required
```

The agent shell has no TTY and sudo's cache is per-tty. The installation command
was handed to the user, who ran it. Recorded as a real constraint.

---

## 4. Post-install verification

```bash
rustc --version          # 1.93.1 (01f6ddf75 2026-02-11)
cargo --version          # 1.93.1 (083ac5135 2025-12-15)
pkg-config --modversion gtk4 libadwaita-1 webkitgtk-6.0 javascriptcoregtk-6.0
ls .../girepository-1.0/ | grep -Ei 'webkit|adw|gtk-4'
```

All matched. `WebKit-6.0.typelib` now present.

---

## 5. Harness development

Created:

```
research/phase-0.5/harness/Cargo.toml
research/phase-0.5/harness/src/main.rs
research/phase-0.5/{scripts,raw}/
```

### Build errors and fixes (all real)

| # | Error | Fix |
|---|---|---|
| 1 | `cannot find type Accessible in crate gtk` | enable `gtk4` feature `v4_18` and `webkit6` feature `gtk_v4_18` |
| 2 | `no method website_data_manager on WebContextBuilder` | WebKitGTK 6 isolates with `NetworkSession`, not `WebsiteDataManager`+`WebContext` |
| 3 | `WebContext::new()` takes 0 args | use `WebContext::builder()` / `NetworkSession::builder()` |
| 4 | `cannot find function main/main_quit in crate gtk` | drove `glib::MainLoop` explicitly |
| 5 | `E0502` borrow conflict in load-changed handler | computed elapsed before taking the mutable borrow |
| 6 | missing `glib` crate | added `glib = "0.22"` |

Final: `cargo build --release` succeeded, binary 678,136 bytes.

### Gate B evidence

```
harness: pid=3952908 gtk=4.22.4
{"loads":{"https://example.com":{"failed":null,"load_ms":2012.2}}}
```

3-view run: 3 isolated session dirs, YouTube 4423 ms, Reddit 385 ms, Wikipedia
no captured FINISHED. Exit 0.

---

## 6. Benchmarks executed

27 runs total (3 arms × 3 configs × 3 repeats) plus pilots, plus the unload
experiment and the close test.

Commands (pattern):

```bash
NEXUS_SETTLE=20 NEXUS_WINDOW=10 bash scripts/run_web_app_bench.sh chrome c1-r1 https://www.youtube.com
NEXUS_SETTLE=20 NEXUS_WINDOW=10 bash scripts/run_web_app_bench.sh brave  b1-r1 https://www.youtube.com
NEXUS_SETTLE=25 NEXUS_WINDOW=10 NEXUS_HOLD=50 bash scripts/run_harness_bench.sh w1-r1 https://www.youtube.com
```

| Batch | Runs | Result |
|---|---|---|
| Chrome 1 app | 3 | 730.0 / 700.4 / 723.8 |
| Chrome 3 apps | 3 | 909.0 / 880.0 / 908.5 |
| Chrome 5 apps | 3 | 984.9 / 973.9 / 943.9 |
| Brave 1 app | 3 | 337.0 / 342.3 / 343.6 |
| Brave 3 apps | 3 | 411.3 / 407.2 / 361.4 ⚠ |
| Brave 5 apps | 3 | 432.7 / 433.3 / 433.3 |
| Native 1 app | 3 | 714.1 / 719.6 / 750.0 |
| Native 3 apps | 3 | 1163.6 / 1147.9 / 1174.3 |
| Native 5 apps | 3 | 1430.0 / 1444.4 / 1443.6 |

Unload experiment:

```
t+20s: TERMINATED 3 web process(es)
t+35s: RELOADED 3 view(s)
PSS 1234.1 → 219.8 → 1025.0 MiB
```

Close test (Chrome, 3 apps): `MemAvailable` 4490 → 5552 MiB,
processes 17 → 0, **1062 MiB released** in 6 s.

Safety: `MemAvailable` never dropped below ~4.5 GiB; no OOM; desktop never
unresponsive; no run required an abort.

---

## 7. Errors and incidents

| # | Issue | Resolution |
|---|---|---|
| E-1 | `webkit6` wouldn't compile (`Accessible`) | version feature enabled |
| E-2 | `website_data_manager` not on builder | switched to `NetworkSession` |
| E-3 | `gtk::main` absent | `glib::MainLoop` |
| E-4 | borrow error in signal handler | restructured |
| E-5 | backgrounded `cd && harness` made later commands run in the wrong cwd | used the tool's `cwd` parameter |
| E-6 | `pgrep` matched its own command line, reporting phantom WebKit processes | re-checked with a non-self-matching pattern; confirmed no strays |
| E-7 | One run wrote no JSON when backgrounded | re-ran in foreground; written correctly |
| E-8 | `WebProcess didn't exit as expected` on shutdown | benign; driver reaps by profile path |
| E-9 | Two earlier assistant messages emitted corrupted text (Phase 0) | no files affected; long writes split into smaller files afterwards |

---

## 8. Operations deliberately not performed

| Operation | Reason |
|---|---|
| Installing anything beyond the five authorized packages | not authorized (`smem`, `sqlite3`, `cargo-deb`, codecs all skipped) |
| Authenticating to any website | forbidden; no compatibility claims made |
| Modifying browser profiles or configuration | forbidden; disposable profiles only |
| Dropping page caches / rebooting | would require root and disruption |
| 10-minute idle CPU test | out of scope; not performed |
| Implementing production NEXUS features | explicitly forbidden |
| Modifying or deleting Phase 0 artifacts | forbidden; verified untouched |
| Any `sudo` action | impossible (no TTY); user executed the install |

---

## 9. Cleanup

- All `/tmp/nexus-*` throwaway profiles removed.
- No background services, cron jobs or systemd units created.
- No remote debugging ports left open.
- Benchmark processes verified gone after each batch.
- Build artifacts live in `research/phase-0.5/target/` (inside the project, on
  the roomier `/home` filesystem).

---

## 10. Files created this phase

```
research/phase-0.5/
├── EXECUTIVE_REPORT.md
├── INSTALLATION_REPORT.md
├── TOOLCHAIN_REPORT.md
├── HARNESS_REPORT.md
├── BENCHMARK_PROTOCOL.md
├── BENCHMARK_RESULTS.md
├── WEBKIT_MEMORY_ANALYSIS.md
├── CHROMIUM_FALLBACK_ANALYSIS.md
├── COMPATIBILITY_MATRIX.md
├── ARCHITECTURE_DECISION.md
├── RISKS.md
├── EXECUTION_LOG.md
├── harness/{Cargo.toml, src/main.rs}
├── scripts/{measure_tree.py, pss_timeline.py, run_web_app_bench.sh, run_harness_bench.sh}
└── raw/   (61 files)
```

Phase 0 artifacts were preserved unchanged.
