# NEXUS — Phase 0 System Report

**Status of this document:** all values below were collected by command on the
target machine on 2026-12-09. Nothing here is estimated unless explicitly
marked. Raw command output is preserved in `raw/` where applicable.

---

## 1. Operating system

| Property | Value | Source |
|---|---|---|
| Distribution | Ubuntu 26.04.1 LTS (Resolute Raccoon) | `/etc/os-release` |
| `VERSION_ID` | 26.04 | `/etc/os-release` |
| `VERSION_CODENAME` | resolute | `/etc/os-release` |
| Kernel | `7.0.0-44-generic` | `uname -a` |
| Kernel build | `#44-Ubuntu SMP PREEMPT_DYNAMIC Fri Nov 6 02:38:04 UTC 2026` | `uname -a` |
| Architecture | `x86_64` | `uname -a`, `lscpu` |
| Hostname | `derka-IdeaPad-5-15IIL05` | `uname -a` |
| Uptime at audit | 2 days, 11 hours | `uptime -p` |

### Desktop session

| Property | Value |
|---|---|
| `XDG_CURRENT_DESKTOP` | `ubuntu:GNOME` |
| `XDG_SESSION_TYPE` | `wayland` |
| `WAYLAND_DISPLAY` | `wayland-0` |
| `DISPLAY` | `:0` (XWayland compatibility) |
| Primary resolution | 1920x1080 @ 59.96 Hz |
| D-Bus session bus | active (`unix:path=/run/user/1000/bus`) |

**Relevance to NEXUS:** the session is **native Wayland**, not X11. GTK4 and
WebKitGTK 6 both support Wayland, but this constrains several design points:

- Global window positioning and "always on top" tricks are not available under
  Wayland by design; NEXUS must not depend on them.
- Screen capture / window enumeration for the dashboard must go through
  portals or GTK APIs, not X11 tooling.
- `DISPLAY=:0` exists only via XWayland; any code path that assumes X11 is a
  latent bug.

---

## 2. Hardware

### CPU

| Property | Value |
|---|---|
| Model | Intel(R) Core(TM) i7-1065G7 CPU @ 1.30 GHz |
| Family / model / stepping | 6 / 126 / 5 (Ice Lake) |
| Cores / threads | 4 cores, 2 threads per core, **8 logical CPUs** |
| Max / min frequency | 3900 MHz / 400 MHz |
| Current scaling | 76% of max at audit time |
| L1d / L1i | 192 KiB (4 instances) / 128 KiB (4 instances) |
| L2 | 2 MiB (4 instances) |
| L3 | 8 MiB (1 instance) |
| NUMA nodes | 1 (CPUs 0–7) |
| Virtualization | VT-x present |
| Notable ISA | AVX2, AVX-512 (F, DQ, IFMA, VBMI, VNNI, BITALG, VPOPCNTDQ), SHA-NI, AES-NI |

**Relevance:** 4 physical cores is the hard ceiling for the concurrency model.
A design that assumes "one renderer per app is cheap because we have many
cores" is wrong here — 5+ web apps on 4 cores is already oversubscribed.

### Memory

| Property | Value |
|---|---|
| `MemTotal` | 11,394,352 kB ≈ **10.9 GiB** (reported as 10 GiB by `free -h`) |
| `MemAvailable` at audit | 5,734,120 kB ≈ 5.5 GiB |
| `MemFree` at audit | ~2.3 GiB |
| Shared | ~1.2 GiB |
| Buff/cache | ~4.6 GiB |
| `CommitLimit` | 11,988,624 kB ≈ 11.4 GiB |
| `Committed_AS` | 24,759,892 kB ≈ **23.6 GiB** |

> **Important:** `Committed_AS` (23.6 GiB) is more than double `CommitLimit`
> (11.4 GiB). The system is heavily over-committed at rest. Any benchmark that
> adds several browser processes risks pushing pages into swap and producing
> numbers that reflect swap thrashing rather than engine efficiency. This
> directly shaped the benchmark methodology (see `BENCHMARK_PLAN.md` §6).

### Swap

| Device | Type | Size | Used at audit | Priority |
|---|---|---|---|---|
| `/dev/zram0` | partition (zram, lz4) | 4 GiB | 2.9 GiB | 100 |
| `/home/derka/swap.img` | file | 2 GiB | ~546–582 MiB | -1 |

zram compression ratio observed: 2.5 GiB data → 921.8 MiB compressed.

**Relevance:** swap is already ~85% consumed on zram. Memory pressure is a
present condition, not a hypothetical. This is the strongest argument for the
NEXUS optimization goal — and simultaneously the reason the measurements must
be interpreted carefully.

### GPU

| Property | Value |
|---|---|
| Device | Intel Corporation Iris Plus Graphics G7 (rev 07), `00:02.0` |
| Mesa renderer | `Mesa Intel(R) Iris(R) Plus Graphics (ICL GT2)` (0x8a52) |
| Mesa version | 26.2.4-1ubuntu1~26.04.1 |
| OpenGL core | 4.6, GLSL 4.60 |
| GLES | 3.2 |
| Direct rendering | Yes |
| Unified memory | Yes (shared with system RAM) |
| Video memory reported | 11127 MB (shared aperture, not dedicated) |

**Relevance:** integrated GPU with **unified memory**. GPU buffers for web
content are drawn from the same 10.9 GiB pool as everything else. WebKitGTK's
DMABUF/compositing path and Chromium's GPU process both consume system RAM.
There is no dedicated VRAM to absorb compositor pressure.

### Storage

| Mount | Filesystem | Size | Used | Avail | Use% |
|---|---|---|---|---|---|
| `/` | `/dev/nvme0n1p5` | 88 G | 72 G | **13 G** | **86%** |
| `/home/derka/Documents` | `/dev/nvme0n1p7` | 62 G | 32 G | 30 G | 53% |

**Relevance:** the root filesystem has only 13 GiB free. A Rust build tree
(`target/` with debug symbols for GTK4 + WebKit bindings + a full app) can
easily consume 3–8 GiB. Disk is a real, near-term constraint for Phase 1.
The project workspace lives on `/home/derka/Documents` (30 GiB free), which is
the better location for build artifacts.

---

## 3. Rust environment

| Tool | Result |
|---|---|
| `rustc --version` | **not found** |
| `cargo --version` | **not found** |
| `rustup show` | **not found** |
| `~/.cargo/bin` | does not exist |

**Conclusion: no Rust toolchain is installed on this machine.**

Available from the configured Ubuntu repositories (verified with
`apt-cache policy`, nothing installed):

| Package | Candidate version |
|---|---|
| `rustc` | 1.93.1ubuntu1 |
| `cargo` | 1.93.1ubuntu1 |
| `rustup` | 1.27.1-8 |

This is a **hard prerequisite** for Phase 1 and requires user authorization to
install. See `DEPENDENCY_AUDIT.md` §2 for the MSRV implications of 1.93.1.

---

## 4. Desktop development libraries

### Installed runtime libraries (verified via `dpkg -l`)

| Package | Version | Provides |
|---|---|---|
| `libgtk-4-1` | 4.22.4+ds-0ubuntu0.2 | GTK4 runtime |
| `libgtk-4-common` | 4.22.4+ds-0ubuntu0.2 | GTK4 data |
| `libgtk-4-bin` | 4.22.4+ds-0ubuntu0.2 | GTK4 tools |
| `libadwaita-1-0` | 1.9.1-0ubuntu0.2 | libadwaita runtime |
| `libwebkitgtk-6.0-4` | 2.52.6-0ubuntu0.26.04.2 | **WebKitGTK 6 runtime** |
| `libjavascriptcoregtk-6.0-1` | 2.52.6-0ubuntu0.26.04.2 | JSC for WebKitGTK 6 |
| `libwebkit2gtk-4.1-0` | 2.52.6-0ubuntu0.26.04.2 | WebKitGTK 4.1 runtime (GTK3) |
| `libjavascriptcoregtk-4.1-0` | 2.52.6-0ubuntu0.26.04.2 | JSC for WebKitGTK 4.1 |
| `gir1.2-gtk-4.0` | 4.22.4+ds-0ubuntu0.2 | GTK4 introspection |
| `gir1.2-adw-1` | 1.9.1-0ubuntu0.2 | libadwaita introspection |
| `gir1.2-webkit2-4.1` | 2.52.6 | WebKitGTK 4.1 introspection |
| `adwaita-icon-theme` | 50.0-1 | icons |

Shared objects present in `/usr/lib/x86_64-linux-gnu/`:

```
libwebkitgtk-6.0.so.4      -> libwebkitgtk-6.0.so.4.16.10      (93.5 MB)
libjavascriptcoregtk-6.0.so.1 -> libjavascriptcoregtk-6.0.so.1.7.14 (32.1 MB)
libwebkit2gtk-4.1.so.0     -> libwebkit2gtk-4.1.so.0.21.10     (94.5 MB)
libjavascriptcoregtk-4.1.so.0 -> libjavascriptcoregtk-4.1.so.0.10.14 (32.1 MB)
```

### Development headers — NOT installed

| `pkg-config` query | Result |
|---|---|
| `gtk4` | **not found** |
| `libadwaita-1` | **not found** |
| `webkitgtk-6.0` | **not found** |
| `webkit2gtk-4.1` | **not found** |

`pkg-config --list-all` confirms only GTK3-era packages are registered
(`gtk+-3.0`, `gdk-3.0`, `glib-2.0`, `gio-2.0`, `gobject-2.0`, `gthread-2.0`).

**This is the single most important environment finding:**

> The **runtime** for the entire target stack (GTK4 4.22.4, libadwaita 1.9.1,
> WebKitGTK 6 2.52.6) is already installed and current. Only the **`-dev`
> packages** (headers + `.pc` files) are missing.

Consequence: `cargo build` of any `gtk4`/`libadwaita`/`webkit6` crate will fail
at the `pkg-config` probe stage until `libgtk-4-dev`, `libadwaita-1-dev` and
`libwebkitgtk-6.0-dev` are installed. Runtime behaviour can be exercised today
(see the proxy harness in `BENCHMARK_RESULTS.md`), but compilation cannot.

### Available from repositories (verified, not installed)

| Package | Candidate |
|---|---|
| `libgtk-4-dev` | 4.22.4+ds-0ubuntu0.2 |
| `libadwaita-1-dev` | 1.9.1-0ubuntu0.2 |
| `libwebkitgtk-6.0-dev` | 2.52.6-0ubuntu0.26.04.2 |
| `libwebkit2gtk-4.1-dev` | 2.52.6-0ubuntu0.26.04.2 |
| `libsqlite3-dev` | 3.46.1-9ubuntu0.5 |
| `sqlite3` | 3.46.1-9ubuntu0.5 |
| `smem` | 1.5-5 (universe) |

All target dev packages are available from the configured repositories
(`bf.archive.ubuntu.com`, `security.ubuntu.com`). No third-party PPA is needed.

### Tooling already present

| Tool | Status |
|---|---|
| `gcc` | 15.2.0 (Ubuntu 15.2.0-16ubuntu1) |
| `build-essential` | 12.12ubuntu2.26.04.2 installed |
| `pkg-config` | 2.5.1-4 installed |
| `pidstat` | present (`/usr/bin/pidstat`, sysstat 12.7.7) |
| `vmstat` | present |
| `smem` | **not installed** |
| `python3` | 3.14.4 |
| PyGObject (`gi`) | 3.56.2 |
| `curl` | present |

---

## 5. Browser availability

| Browser | Path | Version | Notes |
|---|---|---|---|
| Google Chrome | `/usr/bin/google-chrome` → `/opt/google/chrome/chrome` | **158.0.8127.107** | `google-chrome-stable` .deb installed |
| Brave | `/opt/brave.com/brave/brave` | **158.1.100.62** | Chromium-based, installed outside dpkg |
| Firefox | `/usr/bin/firefox` | **161.0.1** | Snap (`firefox` snap present, currently `disabled`) |
| Chromium | — | **not installed** | `chromium-browser` is only a snap transitional stub (`2:1snap1-0ubuntu4`); `chromium` has **no candidate** |
| Epiphany / WebKit browser | — | **not installed** | no `epiphany`, no `MiniBrowser`, no `webkit2gtk-driver` |

### Running browser processes at audit time

Three Brave processes were running (started 17:11), including a **PWA-style app
window**:

```
brave --profile-directory=Default --app-id=cadlkienfkclaiaibeoongdcgmdikeeg
```

plus a renderer (460 MB RSS), a GPU process, a network utility process and two
crashpad handlers. **These were left untouched**, per the Phase 0 rules.

### PWA support

Chrome 158 and Brave 158 both support installed PWAs (`--app-id` /
`--app=` launch modes, `manifest.json`, service workers). This is the baseline
NEXUS will be compared against.

### Chromium fallback — availability problem

The stated architecture requires "installed system Chromium" as the
compatibility fallback. **No native Chromium package exists on this system.**
On Ubuntu 26.04, `chromium-browser` is a transitional snap stub and `chromium`
has no candidate. The realistic fallback options are therefore:

1. Use the installed **Google Chrome** binary in `--app=` mode with isolated
   `--user-data-dir` profiles (available today, no install).
2. Install the Chromium snap (requires authorization; adds snap confinement
   complexity and a second browser runtime).
3. Use **Brave** (already installed, Chromium 158 engine) as the fallback.

This is a **documented deviation from the written architecture**, not a
blocker, but it must be decided before Phase 1. See `RISKS.md` R-02.

---

## 6. Summary of environment status

| Area | Status |
|---|---|
| OS / kernel / arch | ✅ verified, modern, supported |
| Desktop / display server | ✅ Wayland + GNOME, supported by GTK4/WebKitGTK 6 |
| CPU | ✅ 4C/8T Ice Lake, adequate but not generous |
| RAM | ⚠️ 10.9 GiB total, ~5.5 GiB available, heavy swap use, over-committed |
| GPU | ✅ Intel Iris Plus G7, Mesa 26.2.4, OpenGL 4.6, unified memory |
| Disk | ⚠️ 13 GiB free on `/` (86% used) |
| Rust toolchain | ❌ **absent** — must be installed (authorization required) |
| GTK4 / libadwaita / WebKitGTK 6 runtime | ✅ installed and current |
| GTK4 / libadwaita / WebKitGTK 6 dev headers | ❌ **absent** — must be installed (authorization required) |
| Chrome baseline | ✅ installed, benchmarked |
| Chromium fallback | ❌ **not available as a native package** — architecture deviation |
| Measurement tooling | ✅ `pidstat`, `vmstat`, `/proc/*/smaps_rollup`; `smem` absent |
