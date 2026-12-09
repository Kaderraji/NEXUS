# NEXUS — Phase 0 Execution Log

Chronological record of what was run, created, changed, and what was refused or
not attempted. Times are UTC on 2026-12-09.

---

## 1. Workspace

| Event | Detail |
|---|---|
| Initial working directory | `/home/derka/light` (empty) |
| Project tree created | `nexus/research/phase-0/{scripts,raw}` |
| **User requested relocation** | to `/home/derka/Documents/Proj/light/` |
| Relocation performed | `mv /home/derka/light/nexus /home/derka/Documents/Proj/light/nexus` |
| Side effect | `rmdir /home/derka/light` removed the shell's default cwd, which broke the terminal broker |
| Recovery | recreated `/home/derka/light` with a `.keep` placeholder; terminal restored |
| Final project root | `/home/derka/Documents/Proj/light/nexus/` |

The `.keep` file in `/home/derka/light` is a harmless placeholder that keeps the
agent's default working directory valid. It can be deleted once the agent's cwd
is reconfigured.

---

## 2. Diagnostic commands executed (read-only)

### OS / session
```
cat /etc/os-release
uname -a
lsb_release -a
echo $XDG_CURRENT_DESKTOP $XDG_SESSION_TYPE $WAYLAND_DISPLAY $DISPLAY
```

### Hardware
```
lscpu
free -h ; free -m
swapon --show ; zramctl
df -h / ; df -h /home/derka/Documents
lspci | grep -Ei 'vga|3d|display'
glxinfo -B
xrandr | grep '*'
nproc ; uptime ; uptime -p
```

### Rust
```
rustc --version ; cargo --version ; rustup show
ls ~/.cargo/bin
```
Result: **all absent.**

### Desktop libraries
```
pkg-config --modversion gtk4
pkg-config --modversion libadwaita-1
pkg-config --modversion webkitgtk-6.0
pkg-config --modversion webkit2gtk-4.1
pkg-config --list-all | grep -Ei 'gtk|webkit|adwaita|glib|gio|sqlite'
dpkg -l | grep -Ei 'webkit|javascriptcore|gtk-4|adwaita'
ls /usr/lib/x86_64-linux-gnu/ | grep -Ei 'webkit|javascriptcore'
ls /usr/lib/x86_64-linux-gnu/girepository-1.0/ | grep -Ei 'webkit|adw|gtk'
```

### Package availability (no install)
```
apt-cache policy build-essential pkg-config libgtk-4-dev libadwaita-1-dev \
  libwebkitgtk-6.0-dev libwebkit2gtk-4.1-dev rustc cargo rustup \
  sqlite3 libsqlite3-dev smem sysstat chromium-browser chromium
```

### Browsers
```
which google-chrome google-chrome-stable chromium chromium-browser \
      microsoft-edge firefox epiphany webkit2gtk-driver MiniBrowser
google-chrome --version
firefox --version
/opt/brave.com/brave/brave --version
snap list
ps aux | grep -Ei 'chrome|chromium|firefox|webkit|epiphany'
```

### Network reachability (HEAD/GET, no auth)
```
curl -o /dev/null -w '%{http_code} %{time_total}' https://<each of the six sites>
```
All six returned 200/301/302.

### Measurement capability
```
head -5 /proc/self/smaps_rollup     # confirms Pss: field present
cat /proc/meminfo | grep -E 'MemTotal|MemAvailable|CommitLimit|Committed'
which pidstat smem vmstat
```

### Registry queries (crates.io API)
```
GET https://crates.io/api/v1/crates/<crate>
GET https://crates.io/api/v1/crates/<crate>/versions
```
Crates checked: gtk4, libadwaita, webkit6, webkit2gtk, rusqlite, sysinfo,
tokio, serde, glib, gio, directories, url, uuid, tracing, thiserror.

---

## 3. Files created

| Path | Purpose |
|---|---|
| `research/phase-0/SYSTEM_REPORT.md` | environment audit |
| `research/phase-0/DEPENDENCY_AUDIT.md` | dependency verification |
| `research/phase-0/ARCHITECTURE_FEASIBILITY.md` | architecture assessment |
| `research/phase-0/BENCHMARK_PLAN.md` | reproducible methodology |
| `research/phase-0/BENCHMARK_RESULTS.md` | measured results only |
| `research/phase-0/RISKS.md` | risk register |
| `research/phase-0/EXECUTION_LOG.md` | this file |
| `research/phase-0/scripts/measure_tree.py` | PSS/RSS/USS/CPU process-tree sampler |
| `research/phase-0/scripts/run_chrome_bench.sh` | Chrome baseline driver |
| `research/phase-0/scripts/run_webkit_bench.sh` | WebKitGTK proxy driver |
| `research/phase-0/scripts/webkit_harness.py` | GTK3 + WebKit2GTK-4.1 harness |
| `research/phase-0/raw/*.json` | raw per-process measurements |
| `research/phase-0/raw/*.log` | browser/harness stderr logs |

**No existing project files were modified or deleted.** The project directory
was empty when work began.

---

## 4. Tests performed

| Test | Runs | Outcome |
|---|---|---|
| `measure_tree.py` smoke test | 1 | passed (PSS/RSS/USS/CPU reported) |
| `webkit_harness.py` smoke test (`example.com`) | 1 | passed, load 1561 ms |
| Chrome `idle` | 3 | 377.8 / 381.8 / 379.9 MiB PSS |
| Chrome `app1` (YouTube) | 3 | 615.2 / 589.4 / 590.2 MiB PSS |
| Chrome `app3` | 3 | 729.2 / 725.7 / 743.4 MiB PSS |
| Chrome `app5` | 3 | 806.5 / 864.3 / 885.4 MiB PSS |
| WebKit proxy `w1` | 3 | 652.3 / 599.2 / 631.7 MiB PSS |
| WebKit proxy `w3` | 3 | 1196.8 / 1205.7 / 1230.2 MiB PSS |
| WebKit proxy `w5` | 3 | 1674.7 / 1742.2 / 1755.4 MiB PSS |
| WebKit page-load, six sites | 1 | 5 finished, Meet never fired FINISHED |
| Chrome cold-start timing | 1 | DevTools ready in 308 ms |

Total: 22 measurement runs.

---

## 5. Errors encountered and resolved

| # | Error | Cause | Resolution |
|---|---|---|---|
| E-1 | `Multiple targets are not supported in headless mode` | Chrome headless rejects multiple URL args | rewrote driver to create targets via DevTools `/json/new` |
| E-2 | Terminal broker `ENOENT .../freebuff` and `cwd /home/derka/light does not exist` | I removed the shell's default cwd with `rmdir` | recreated the directory with a `.keep` file |
| E-3 | Aggregation script `JSONDecodeError: Extra data` | glob matched `*-targets.json` (JSONL) | excluded `-targets` files from the glob |
| E-4 | `webkit-*-loads.json` missing for most runs | harness was SIGTERM'd before writing its report | ran one harness to natural exit to capture load times |
| E-5 | crates.io `sysinfo` response truncated | large JSON piped into a one-liner | wrote to a temp file and parsed it |
| E-6 | Two assistant messages emitted corrupted text | generation failure on long outputs | no files affected; remaining documents written in smaller pieces |

---

## 6. Operations deliberately NOT performed

| Operation | Reason |
|---|---|
| Installing any package | Phase 0 forbids installs; authorization required |
| `sudo` / any elevated command | not authorized |
| Modifying system or browser configuration | forbidden |
| Killing existing browser processes | forbidden; Brave/Chrome processes were left untouched |
| Using the user's real browser profile | avoided by design (throwaway `/tmp` profiles) |
| Writing `Cargo.toml` | forbidden in Phase 0 |
| Creating the NEXUS application | forbidden in Phase 0 |
| Authenticating to any website | forbidden; no compatibility claims made |
| 10-minute idle CPU test | not performed — see `BENCHMARK_RESULTS.md` §7 |
| Dropping page cache for cold launches | requires root |
| Installing `smem` | not authorized |

---

## 7. Permissions required for Phase 1

1. Install `rustc`, `cargo` (or `rustup`), `libgtk-4-dev`, `libadwaita-1-dev`,
   `libwebkitgtk-6.0-dev`.
2. Optionally install `smem`, `sqlite3`, `cargo-deb`.
3. Decide the Chromium fallback strategy (Chrome / Brave / Chromium snap).
4. Decide the Rust toolchain strategy (distro 1.93.1 vs rustup ≥ 1.95).

---

## 8. Cleanup state

- Throwaway Chrome profiles under `/tmp/nexus-bench-*` were deleted after each
  run.
- No background services were created.
- No cron jobs, systemd units or autostart entries were added.
- The only stray artifact is `/home/derka/light/.keep` (see §1).
