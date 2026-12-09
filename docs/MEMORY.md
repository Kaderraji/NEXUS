# NEXUS — Project Memory

Living memory. Durable decisions, gotchas and conventions only. Merge or delete
stale entries; do not just append. Verify against `git log` and
`docs/STATUS.md` before trusting the status line.

## Decisions

- **Phase 0.5: REDESIGN.** Keep NEXUS but drop the memory-reduction goal. A
  native GTK4 + WebKitGTK 6 host measured *more* memory than Chrome: 727.9 /
  1161.9 / 1439.3 MiB vs 718.1 / 899.2 / 967.6 MiB at 1 / 3 / 5 apps
  (mean PSS, 3 runs). Ratio 1.49× at five apps. The Rust host was not the
  cause; one `WebKitWebProcess` plus sandbox helpers (~4 processes) per view is.
- **Reposition as a lifecycle controller**, not a memory optimizer: per-app
  engine choice, on-demand unload, explicit state-loss semantics.
- **Unload, never "suspend".** No suspend-with-state API exists. The only lever
  is `terminate_web_process()`: 1234 → 220 MiB (−82 %), reload restores ~1025 MiB.
  The UI must say a page will be destroyed and reloaded.
- **Unknown activity ⇒ never unload.** No active-call detection API exists;
  audio, camera/mic and downloads are detectable, calls are not. Protected-app
  allowlist is mandatory.
- **Isolation is `NetworkSession`**, not `WebContext` + `WebsiteDataManager`
  (no such setter). One session, data dir and cache dir per app.
- **Engine per app, never global.** WebKit for light/reference/docs; Chromium
  family for DRM, media, and calling apps.
- **Fallback = Chrome or Brave**, because native Chromium does not exist on
  Ubuntu 26.04 (`apt-cache policy chromium` → no candidate).
- Measurement method is fixed: mean PSS over 5 samples in a 10–12 s window after
  a 20–30 s settle, 3 runs, windowed only. RSS sums double-count and are for
  illustration only.

## Gotchas

- `webkit6` 0.6 will not compile unless `gtk4` enables a version feature:
  `gtk::Accessible` is gated behind `v4_10`, so use `features = ["v4_18"]` and
  `webkit6` `features = ["gtk_v4_18"]`.
- No `gtk::main()` in gtk4-rs — drive the GTK app with `glib::MainLoop`.
- `WebView` has no `release_memory()`; only `terminate_web_process()`.
- No Widevine/DRM in WebKitGTK.
- Chromium processes cannot be tracked by walking parent PIDs; match
  `--user-data-dir` in `/proc/*/cmdline`.
- Brave's standalone install is not in `PATH`; the binary is
  `/opt/brave.com/brave/brave`.
- Brave's arm is **not** a fair engine comparison: default ad/tracker blocking
  lightens the pages. One 3-app run was anomalous (361 MiB, 13 procs).
- Phase 0's numbers were flawed twice: headless Chrome (flattered Chrome by
  ~120 MiB) and a GTK3/Python WebKit proxy (overstated WebKit by ~285 MiB).
  Do not reuse them; cite phase-0.5.
- The harness prints `WebProcess didn't exit as expected` on shutdown; it exits
  0 and writes its JSON. Reap leftover `WebKitWebProcess` explicitly.
- Wikipedia never emitted a captured `FINISHED` load event — a harness hook gap,
  not a page failure.
- `cd dir && cmd &` backgrounds the whole compound command; later commands then
  run in the previous directory. `cd` separately.
- `rustfmt` and `clippy` are unavailable in the distro toolchain.
- A cold `make check` prints only `Downloading crates ...` for minutes, and
  crates.io drops connections on this host. The Phase 0.5 registry cache (89 M)
  was merged into the active `/home/derka/freebuff4/.cargo`, so a plain
  `make check` now works; `$HOME` changed between client sessions
  (`freebuff3` → `freebuff4`), so a fresh session may start cache-empty again.
- `sudo` has no TTY in the agent shell; privileged steps must be handed to the
  user.
- Raw evidence: some `raw/chrome-*-targets.json` files are JSONL, not JSON.
  They are intentionally not "corrupt"; do not rewrite them.

## Conventions

- Reports are the product. Append a new dated document; never edit a measured
  number in place.
- Absolute dates (UTC) in logs; no relative time.
- `make check` is the gate; it builds with `--locked` and syntax-checks scripts.
- Conventional Commits, small and atomic, no signature or attribution.
- Unauthenticated page state everywhere so far; no compatibility claim exists
  for any of the six sites.
