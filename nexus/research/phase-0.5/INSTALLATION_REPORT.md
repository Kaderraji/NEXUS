# Phase 0.5 — Installation Report

**Gate A status: PASS** (all pre-checks performed, versions verified after install).

Every statement below is a verified fact from `apt-cache policy`, the simulated
transaction, and post-install verification commands run on this machine.

---

## 1. Pre-install checks (run before installation)

### 1.1 Package database state

Verification command:

```bash
for p in rustc cargo libgtk-4-dev libadwaita-1-dev libwebkitgtk-6.0-dev; do
  apt-cache policy "$p"
done
```

| Package | Installed before | Candidate |
|---|---|---|
| `rustc` | (none) | **1.93.1ubuntu1** |
| `cargo` | (none) | **1.93.1ubuntu1** |
| `libgtk-4-dev` | (none) | **4.22.4+ds-0ubuntu0.2** |
| `libadwaita-1-dev` | (none) | **1.9.1-0ubuntu0.2** |
| `libwebkitgtk-6.0-dev` | (none) | **2.52.6-0ubuntu0.26.04.2** |

### 1.2 Runtime/dev version matching

| Library | Installed runtime | Dev package | Match |
|---|---|---|---|
| GTK4 | 4.22.4 | 4.22.4 | ✅ exact |
| libadwaita | 1.9.1 | 1.9.1 | ✅ exact |
| WebKitGTK 6 | 2.52.6 | 2.52.6 | ✅ exact |

No version skew between the runtime shared objects and the development
headers. This matters because `-sys` crates probe `pkg-config` at build time
and link against the same `.so` versions.

### 1.3 Rust version suitability

The brief requires ≥ 1.92 for the `gtk4` 0.11 family. Repository candidate is
**1.93.1**, which satisfies it. `crates.io` metadata confirms `gtk4 0.11.5`
declares `rust_version = 1.92`.

**Decision: use the Ubuntu repository toolchain.** No rustup, no toolchain
switch, as instructed.

### 1.4 Transaction simulation

```bash
apt-get -s install --no-install-recommends \
  rustc cargo libgtk-4-dev libadwaita-1-dev libwebkitgtk-6.0-dev
```

Result:

```
0 upgraded, 27 newly installed, 0 to remove and 112 not upgraded.
```

- **0 upgraded** — no implicit system upgrade.
- **0 to remove** — no package removal.
- **27 new** — purely additive.
- Estimated installed size: **385,893 KiB ≈ 377 MiB**.
- Disk available on `/`: **12 GiB** at the time.

This satisfied the brief's requirement to stop if the install implied a
substantial system change. It did not.

### 1.5 Package list actually installed (27)

```
libgit2-1.9                 libstd-rust-1.93          libstd-rust-1.93-dev
rustc-1.93                  cargo-1.93                rustc
cargo                       gir1.2-appstream-1.0      gir1.2-javascriptcoregtk-6.0
gir1.2-webkit-6.0           comerr-dev                libgssrpc4t64
libkadm5clnt-mit12          libkdb5-10t64             libkadm5srv-mit12
krb5-multidev               libappstream-dev          libgraphene-1.0-dev
libgtk-4-dev                libadwaita-1-dev          libjavascriptcoregtk-6.0-dev
libnghttp2-dev              libpsl-dev                libkrb5-dev
libsqlite3-dev              libsoup-3.0-dev           libwebkitgtk-6.0-dev
```

Notable transitive arrivals: `libsoup-3.0-dev` and `libnghttp2-dev` (WebKit's
networking stack), `libsqlite3-dev` (WebKit storage), and the
`gir1.2-webkit-6.0` / `gir1.2-javascriptcoregtk-6.0` introspection typelibs.

---

## 2. Privilege escalation problem and resolution

The agent's command runner has **no TTY**. `sudo`'s credential cache defaults
to `timestamp_type=tty`, so a `sudo -v` performed in the user's terminal does
**not** apply to the agent's session. Verified:

```
$ sudo -n true
sudo: interactive authentication is required
```

The agent therefore could not elevate. The exact command was handed to the user
and executed by them:

```bash
sudo apt-get install --no-install-recommends \
  rustc cargo libgtk-4-dev libadwaita-1-dev libwebkitgtk-6.0-dev
```

This is recorded because it is a real operational constraint: **any future
elevated step in this project requires the user to run it.**

---

## 3. Post-install verification (run by the agent)

```bash
rustc --version
cargo --version
pkg-config --modversion gtk4 libadwaita-1 webkitgtk-6.0 javascriptcoregtk-6.0
ls /usr/lib/x86_64-linux-gnu/girepository-1.0/ | grep -Ei 'webkit|adw|gtk-4'
```

| Item | Verified value |
|---|---|
| `rustc` | **1.93.1 (01f6ddf75 2026-02-11) (built from a source tarball)** |
| `cargo` | **1.93.1 (083ac5135 2025-12-15) (built from a source tarball)** |
| `pkg-config gtk4` | **4.22.4** |
| `pkg-config libadwaita-1` | **1.9.1** |
| `pkg-config webkitgtk-6.0` | **2.52.6** |
| `pkg-config javascriptcoregtk-6.0` | **2.52.6** |
| `WebKit-6.0.typelib` | **present** (was absent in Phase 0) |

Disk after install: `87%` used on `/`, 12 GiB free (rounding of the same value).

---

## 4. Unrelated system changes

| Check | Result |
|---|---|
| Packages upgraded | **0** |
| Packages removed | **0** |
| Kernel parameters changed | none |
| Swap configuration changed | none |
| Browser configuration changed | none |
| Unauthorized packages installed | none (`--no-install-recommends` was used) |
| Existing user files modified | none |

The only change to the system is the addition of 27 packages. `cargo-deb`,
`smem` and `sqlite3` were **not** installed, as they were not authorized.

---

## 5. Side effects worth noting

1. **`WebKit-6.0` typelib now exists.** Phase 0 could not drive WebKitGTK 6 from
   Python because `gir1.2-webkit-6.0` was missing. It is now installed as a
   transitive dependency, so Python-based WebKitGTK 6 prototyping is possible.
2. **Cargo registry cache location.** Crates were fetched into
   `/home/derka/freebuff3/.cargo/registry/...`, i.e. `CARGO_HOME` is inherited
   from the environment, not from a `.cargo` directory in the project. Builds
   used an explicit `CARGO_TARGET_DIR` inside the project to keep `/` free.
3. **`libsqlite3-dev` is now present**, which means a future `rusqlite` build
   could link the system SQLite instead of using the `bundled` feature. That was
   not exercised in Phase 0.5.

---

## 6. Gate A verdict

| Gate A requirement | Status |
|---|---|
| Authorized packages installed successfully | ✅ 27/27 |
| Versions verified | ✅ rustc/cargo 1.93.1; GTK 4.22.4; adw 1.9.1; WebKit 2.52.6 |
| No unrelated system changes | ✅ 0 upgraded, 0 removed |

**Gate A: PASS.**
