# NEXUS — Status

Last updated: 2026-12-15

## Readiness

Assessed at branch `feat/phase-1-foundation`. The local branch contains the
documentation synchronization commit
`370ec5d3c08d36f56fb1301c53b3e4057e947293`, its status correction commit
`b563c4447d90a82c92331eb01d0777bb219c02d5`, and the branch-status clarification
in the current local commit. The remote PR head before the pending
documentation push is `072b6081d9a1203f7e7ce143cde3f6873bf70bdd`. The last hosted
CI-verified baseline is `072b6081d9a1203f7e7ce143cde3f6873bf70bdd`; hosted CI
run `49649990734` passed all five jobs on that exact commit (`lint`, `unit`,
`packaging`, `noble-compatibility`, `graphical-webkit`). It did not test the
later documentation commits. No signed or published release exists.

- **Technical readiness: PASS (hosted CI at `072b6081`).** Hosted run
  `49649990734` passed on `072b6081`: 233 headless unit tests, all four
  release-tooling suites (provenance 61, release entry 44, package builder 55
  passed + 2 skipped, release verifier 66), lint with pinned rustfmt and Clippy
  1.93.1, and the WebKit graphical suite 37/37. The later documentation commits
  after `072b6081` have not passed hosted CI. Local `rustfmt`/`clippy` are not
  installed, so those two local gates remain skipped; hosted CI verified them.
- **Artifact/provenance readiness: CONDITIONAL.** The local `0.1.0-5` candidate
  is unsigned and was built on Ubuntu 26.04. The provenance format document now
  matches the record; the verifier passes and hashes are unchanged. A Noble
  release-mode build and a signing decision are still needed. The CI package
  `0.1.0-ci` is a disposable test package built in the Noble job; it is not
  `0.1.0-5`, not a candidate release and not published.
- **Platform compatibility: CONDITIONAL.** Ubuntu 24.04.5 (Noble) compatibility
  is verified in hosted CI for the disposable `0.1.0-ci` package: the job
  built, verified and installed it, launched NEXUS, reached database readiness
  at schema version 3, showed a visible window, and shut down cleanly with exit
  code 0 and no surviving NEXUS process. This does not verify `0.1.0-5`.
  Ubuntu 26.04 is tested. GNOME Shell integration and native Wayland remain
  unverified.
- **Governance: FAIL.** Independent review remains outstanding; the
  single-maintainer exception is pending an owner decision; PR #1 remains open
  and unmerged.
- **Publication readiness: FAIL.** The local annotated tag `v0.1.0-5` exists
  (object `facdb6d5`, peels to `118a622`) and remains unpushed; remote tags
  contain only `v0.1.0-4`. No signed or published release exists for `0.1.0-5`,
  and no release authorization has been granted.

## Done

- **Phase 0** — environment audit, dependency audit, first benchmark, 7 reports
  in `nexus/research/phase-0/`. Verdict: CONDITIONAL.
- **Phase 0.5** — native Rust GTK4 + WebKitGTK 6 harness, 27 controlled runs,
  unload experiment, 12 reports. Gate D: **REDESIGN**.
- **Phase 1** — native foundation: Rust crate (library + thin binary), GTK4 +
  libadwaita UI, SQLite schema with migrations, lifecycle state machine, tests.
- **Phase 1.1** — formatting/lint restored, 34 tests, interactive UI validation,
  delete crash fixed, dashboard reference cycle removed.
- **Phase 2A** — browser runtime architecture research
  (`nexus/research/phase-2a/PHASE2A_ARCHITECTURE_REPORT.md`). Verdict:
  **CONDITIONAL**; cookies verified isolated and persistent, Chromium windows
  verified identifiable on X11/XWayland, three storage/crash behaviours deferred
  to implementation tests.
- **Phase 2B.1** — profile and database foundation
  (`nexus/research/phase-2b.1/PHASE2B_1_REPORT.md`): schema v2 foreign key
  `applications.profile_id → profiles(id)`, `src/profiles.rs` with deterministic
  `0700` profile directories and `owner.json`, profile creation/rollback with the
  application row, `Error → Launching` retry edge. 54 tests passed at the time.
- **Phase 2B.1.1** — profile ownership uniqueness
  (`nexus/research/phase-2b.1.1/PHASE2B_1_1_REPORT.md`): schema v3 adds
  `UNIQUE INDEX idx_applications_profile(profile_id)` after a duplicate guard.
  59 tests passed at the time.
- **Phase 2B.2** — WebKitGTK 6 runtime
  (`nexus/research/phase-2b.2/PHASE2B_2_REPORT.md`). Verdict: **PASS**.
  - `src/webkit.rs`: one `WebKitNetworkSession`, one `WebView` and one web
    process per application; profile engine directories (`webkit/data`,
    `webkit/cache`, `webkit/cookies.sqlite`) with `0700` permissions; explicit
    SQLite cookie persistence; `Auto` resolved to WebKit at launch.
  - `src/ui/app_window.rs`: real browser window; Active only after an
    `http`/`https` main-frame load (the initial `about:blank` is ignored);
    load failure → `Error` + Retry (URL re-read from the database); web-process
    termination → `Crashed` + Recover; generation guard drops stale signals from
    replaced views; window close → `Unloading → Unloaded`.
  - Security: permissions denied, popups/downloads/file chooser refused,
    navigation limited to `http`/`https` (+ WebKit's `about`/`blob`/`data`),
    no WebKit security setting relaxed, logged URLs reduced to their origin.
  - Evidence: **72 headless tests** and **8 graphical integration tests** pass.
    A genuine two-process restart preserved cookies, `localStorage`, IndexedDB
    and a service-worker registration (`sw_registrations=1`); A and B could not
    see each other's data in either direction. Killing the web process produced
    `Crashed`; Recover rebuilt the runtime and the pre-crash cookie survived.
  - Measurements (isolated run, debug build, trivial local page, tree PSS):
    ~119 MiB baseline, 197 / 217 / 236 / 255 / 274 MiB at 1–5 runtimes,
    ~140 MiB after closing all; cold launch 210–234 ms, warm reopen 212–236 ms,
    reload 16–21 ms. Not comparable to Phase 0.5 and not a memory-reduction claim.
- **Phase 2B.3** — Chromium-family external runtime
  (`nexus/research/phase-2b.3/PHASE2B_3_REPORT.md`). Verdict: **PASS**.
  - `src/chromium/`: discovery of installed Chrome and Brave (`PATH`, then the
    distribution paths; `--version` with a 3 s deadline), one dedicated profile
    per application (`<profile>/chromium`, `0700`, `browser.json` `0600`),
    app-mode launch (`--user-data-dir`, `--app=<validated url>`,
    `--ozone-platform=x11`, `--no-first-run`, `--no-default-browser-check`) with
    no shell, and window attribution via `xwininfo`/`xprop` (`_NET_WM_PID`,
    `WM_CLASS`, type NORMAL) against a main process verified by the profile
    marker in the raw `/proc/<pid>/cmdline`, the binary on `/proc/<pid>/exe` and
    the process start time. No Xlib in-process: its error handler is global.
  - `src/ui/launch.rs` dispatches Open by engine; the dashboard gained a delete
    button because a Chromium application has no NEXUS window.
  - Lifecycle: `Launching → Active` only with an attributed window; a window
    that disappears while the browser still runs → `Idle` (runtime kept); a
    clean browser shutdown → `Unloaded` (singleton lock removed); an abrupt end
    → `Crashed` (lock present); explicit recovery with a new runtime generation;
    no retries, no kill calls anywhere.
  - Evidence: **117 headless tests** and **10 graphical Chromium tests** pass on
    both the nested X server (`:98`) and the live XWayland display (`:0`); the
    **8 WebKitGTK graphical tests** still pass. Cookies, `localStorage` and
    IndexedDB are isolated per application and survive a browser restart; after
    `SIGKILL` the committed IndexedDB store survives while batched
    cookie/`localStorage` writes may not.
  - Measurements (debug build, local static page, tree PSS): 1 / 3 / 5 Chrome
    runtimes 387 / 678 / 953 MiB total (11 processes each), 1 Brave runtime
    289 MiB (10 processes); cold launch 360–582 ms, warm reopen 361 ms; crash
    detected in ~1.0 s, recovery to Active ~1.15 s; NEXUS shell alone 154 MiB.
    Not comparable to Phase 2B.2 and not a memory claim.
- **Phase 2B.3.1** — Chromium lifecycle correction (Addendum A of the 2B.3
  report). Verdict: **PASS**.
  - The window-close mapping no longer claims a destroyed runtime. A window that
    disappears while the verified browser main process is alive is `Idle`: the
    runtime stays tracked with the same PID, profile and singleton lock, and the
    monitor keeps classifying it. `Unloaded` now requires clean-shutdown
    evidence; an abrupt end from `Idle` is `Crashed`.
  - Opening an application whose row says `Idle` records nothing up front and
    reconciles the process first (adopt the window, refuse to duplicate a
    windowless browser, or spawn when none exists); a failed attempt on an
    `Idle` row reports the problem without overwriting it.
  - Evidence: three new graphical tests (idle instead of unloaded, clean exit
    after idle → unloaded, restarted NEXUS never duplicates a windowless
    browser). **10 graphical Chromium tests** pass on `:98` and on `:0`; the
    idle tests were run three times with no retries. **117 headless** and **8
    WebKitGTK graphical** tests still pass. Observed: `active → idle` 2.05 s,
    `idle → crashed` 1.02 s, `idle → unloaded` 1.02 s.
- **Phase 2B.4** — lifecycle coordinator and cross-engine integration
  (M0–M5). Verdict: **PASS after M5 remediation**.
  - M0–M3 replaced both adapters' ad-hoc lifecycle writes with one pure decision
    table (`src/core/coordinator.rs`), an atomic `AppRegistry::commit_plan`, and
    generation-bound tokens. M3.1 amended the WebKit contract; M3.2 moved the
    persistence boundary; M3.3 rebuilt Chromium ownership classification
    (E1–E6); M3.4 integrated the coordinator into the WebKit window.
  - M4 audited the result and found one High defect: an adopted Chromium runtime
    started the monitor timer but not its worker, so after a genuine NEXUS
    restart it was never scanned. M4 also recorded the `Presence::Gone` evidence
    gap, the `Installed + LiveWindowless` tracking dead end, and the inert WebKit
    Retry while `Active`.
  - M5 fixed them: binding an adopted runtime starts the single scan worker
    (idempotent), a failed dispatch is reported and retried rather than dropped;
    a dead singleton-lock owner maps to `Gone { clean: false }` so a crash while
    NEXUS is offline is `Crashed`; `Installed + LiveWindowless` is refused without
    a token; a main-frame failure while `Active` keeps the live view and offers a
    working Reload banner. The docs were reconciled with the implemented
    contract.
  - Evidence: **191 headless tests** (130 lib + 61 integration) in debug and
    **190** in release; **17 graphical Chromium tests** and **11 WebKitGTK
    graphical tests** pass on `:0`; `cargo check --locked --all-targets`,
    `cargo build --locked` and `make check` pass (`fmt`/`clippy` are not
    installed). The two genuine   process-restart tests spawn a separate OS
    process, prove the first has exited, and verify that the second process's
    monitor alone records the clean close or the external kill.
- **Phase 2B.4 M7** — single-instance ownership and monitor reliability
  (`nexus/research/phase-2b.4/M7_REMEDIATION_REPORT.md`). Verdict: **PASS**.
  - M7.1: `adw::Application::register()` + `is_remote()` now run before
    `AppContext::build()`, database access and Chromium reconciliation. A
    secondary process only forwards activation and exits.
  - M7.2: a scan has a monotonic id; worker death (finished thread, closed
    response channel, failed dispatch) always releases `in_flight`; the next
    tick starts a replacement worker idempotently; overlapping scans are
    refused.
  - M7.3: a fresh WebKit runtime hides the previous banner before building the
    new view, and a stale generation cannot reveal it again.
  - M7.4: monitor failures are deduplicated per application, title and failure
    episode; a completed scan advances the episode, so the same failure after
    recovery is reported again.
  - Evidence: **200 headless tests** (139 lib + 61 integration) in debug and
    **199** in release; **18 Chromium graphical tests** and **12 WebKitGTK
    graphical tests** pass on `:0`. The two-process test starts two real
    binaries on one private D-Bus session and one database; the secondary did
    not open the database, reconcile, monitor, write history or create a
    duplicate browser, and the primary stayed alive when it exited. Cargo
    `check --all-targets`, `build` and `make check` pass
    (`rustfmt`/`clippy` are still skipped by `make check`; `cargo clippy` is
    installed and reports one pre-existing constant-assertion warning).
- **Phase 2B.4 M8** — integration audit
  (`nexus/research/phase-2b.4/M8_INTEGRATION_AUDIT.md`). Verdict:
  **CONDITIONAL**.
  - Three High defects, each reproduced as a process abort: `close_all()` held
    the window map across `window.close()`, the delete handler held the registry
    across the dashboard refresh, and the WebKit window-close path held the
    registry across `note()`. Nine Low and two Informational findings were
    recorded (banner, empty-poll debounce, fmt/clippy debt, test hooks, newer
    schema, engine-dir symlink, stale docs, delete leftovers, unused API).
  - Three Medium: one-shot startup reconciliation was defeated by a transient
    second Chrome main process; an adopted live-windowless runtime was failed by
    the 15 s spawn deadline and left unmonitored; there was no database-level
    ownership, so two D-Bus sessions could both manage the same database.
- **Phase 2B.4 M8.1** — reentrancy remediation
  (`nexus/research/phase-2b.4/M8_1_REMEDIATION_REPORT.md`). Verdict: **PASS**.
  - `close_all` drains the map before closing, delete binds the result before
    the dashboard refresh, and the WebKit close path returns transitions from
    the commit/accept scope before `note()`. Each fix has a graphical test that
    runs the callback with a live dashboard or window manager.
  - Evidence: **208/207 headless** tests, **15 WebKitGTK graphical** tests and
    **22/22 Chromium graphical** tests three times.
- **Phase 2B.4 M8.2** — startup reconciliation, adopted runtime and database
  ownership (`nexus/research/phase-2b.4/M8_2_REMEDIATION_REPORT.md`). Verdict:
  **PASS**.
  - Ambiguous startup evidence is retried: 12 attempts, 500 ms apart, fresh
    `/proc` and X11 evidence each time. An ambiguous observation can never adopt,
    spawn or allocate a token; a tracked runtime, probe, user open, deletion or
    host drop cancels the retry.
  - `RuntimeOrigin::{Spawned, Adopted}` makes the 15 s startup deadline
    spawn-only. An adopted live-windowless runtime is `Idle`, stays monitored and
    fails only when its process is verified dead.
  - `nexus.owner.lock` in the canonical data directory is held through one open
    descriptor for the process lifetime, acquired after `register()`/`is_remote`
    and before the startup barrier and `AppContext`. Contention exits without
    opening the database; the OS releases the lock on exit and on `SIGKILL`.
  - Evidence: **214/213 headless** tests (153 lib + 61 integration in debug, 152
    lib in release), **15 WebKitGTK graphical** tests, **27/27 Chromium
    graphical** tests three times, `check`/`build`/`make check` pass.
- **Phase 2B.4 M8.3** — final post-remediation audit
  (`nexus/research/phase-2b.4/M8_3_FINAL_AUDIT.md`). Verdict: **PASS**.
  - All six M8 findings are closed; M0–M7 invariants hold. Remaining items are
    10 Low and 3 Informational, none a correctness defect in a supported flow.
  - The lock's precise boundary is recorded: it covers one local data directory
    that another process does not modify; path aliases, symlinks and D-Bus
    sessions cannot bypass it, but deleting the lock file while NEXUS runs is
    outside the trust boundary, and network filesystems are unsupported.
  - The exact transient Chrome two-main condition remains not deterministically
    reproduced; the retry policy and real adoption were verified separately.
  - Evidence: 214/213 headless, 15 WebKitGTK graphical, 27/27 Chromium
    graphical three times. Documentation was found stale and reconciled in M9.
- **Phase 2B.4 M9** — capability foundation and scope gate
  (`nexus/research/phase-2b.4/M9_CAPABILITY_PROPOSAL.md`). Discovery only; no
  capability is implemented or authorized. The proposal compares the documented
  candidates against the current source and ends with an explicit gate decision.
  On 2026-12-12 the owner settled the D.6 policy for restricted WebKit downloads
  (per-application directory, sanitised name, never overwrite or auto-open,
  cancel on close and shutdown), and a probe showed that `download_started`
  fires and WebKit accepts the destination before data is written. The gate is
  now READY FOR IMPLEMENTATION REVIEW; implementation is still not authorized.
- **Phase 2B.4 M9** — restricted WebKit download capability, implemented
  (`nexus/research/phase-2b.4/M9_EXECUTION_REPORT.md`). Verdict: **PASS**.
  - `src/webkit.rs` chooses the destination from the server name in
    `decide-destination`. The name is reduced to one component, control and
    Windows-invalid characters become `_`, leading/trailing whitespace and dots
    are trimmed, the result is cut to 180 UTF-8 bytes with its extension kept,
    and an unusable name becomes `download`. The name can never be a path.
  - Each application writes only inside `<data>/downloads/<app-id>/` (`0700`).
    A symlinked application directory is refused. An exclusive `.part` file
    reserves the name; publication is an exclusive hard link, so an existing
    file is never replaced. A transfer that ends before its declared size is
    not published (WebKitGTK reports `finished` for such a transfer).
  - Closing the window or NEXUS cancels the downloads of that runtime and
    deletes its `.part` file. A download writes no lifecycle row, token,
    receipt or history entry; the result appears in the existing banner.
  - Evidence: **220/219 headless** tests, **25 WebKitGTK graphical** tests (8 new
    download tests, 1 new symlink test), **27/27 Chromium graphical** tests,
    `check`/`build` pass, `make check` passes when rustfmt/clippy are absent.
    Six end-to-end cases, two apps and two concurrent downloads were exercised.

- **Phase 2B.4 M10.1** — Ubuntu 24.04 compatibility, database downgrade guard
  and desktop integration (`nexus/research/phase-2b.4/M10_1_EXECUTION_REPORT.md`).
  Verdict: CONDITIONAL.
  - GTK and libadwaita feature floors in `nexus/Cargo.toml` were lowered from
    `v4_18`/`v1_9` to `v4_14`/`v1_5`, the Noble versions. `cargo check`,
    `cargo build` and the headless tests run against real Ubuntu 24.04 dev
    packages (GTK 4.14.5, libadwaita 1.5.0, WebKitGTK 6.0 2.52.6).
  - `database::migrations::verify_supported` refuses a database whose
    `user_version` is newer than `SUPPORTED_SCHEMA_VERSION` (3) or unreadable,
    before any pragma with a side effect and before WAL is enabled. A refused
    database stays byte for byte unchanged and gets no `-wal`/`-shm` file.
  - `nexus/data/desktop/io.github.kaderraji.Nexus.desktop` and
    `io.github.kaderraji.Nexus.metainfo.xml`, plus
    `nexus/data/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg`.
    `desktop-file-validate` passes; `appstreamcli validate` reports only the
    missing homepage URL (no site exists to name).
  - Evidence: 10 new database tests (27 in that file), a Noble build with real
    Noble dev packages, 230 headless tests and `make check` on the host, 25
    WebKitGTK graphical tests and the full Chromium graphical suite on `:0`,
    and an end-to-end check of the guard with the release binary. See
    `M10_1_EXECUTION_REPORT.md` for the verification map.

- **Phase 2B.4 M10.2** — Debian package and clean-environment validation
  (`nexus/research/phase-2b.4/M10_2_EXECUTION_REPORT.md`). Verdict: PASS.
  - `nexus/packaging/build-deb.sh` stages the release binary and the four desktop
    resources and builds `nexus-desktop` with `dpkg-deb`. Dependencies are
    generated by `dpkg-shlibdeps` from the Noble-built binary, not translated
    from `Cargo.toml`. No maintainer scripts, no files under `$HOME`.
  - Artifact: `nexus-desktop_0.1.0-1_amd64.deb`, 977,346 bytes, SHA-256
    `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a`.
  - Installed in a clean Ubuntu 24.04 container: dependencies resolved by APT
    (73 MB of downloads), files and modes correct, `desktop-file-validate` clean,
    the icon resolves from the GTK icon theme to the installed SVG, and
    `gio launch` starts the window from a directory outside the repository.
  - A WebKit application loaded a real page (WebKitGTK 2.52.6), and a download
    was saved under `downloads/<app-id>/`. With no browser installed, a Chromium
    application reports a clear actionable error and NEXUS stays usable. With
    Google Chrome mounted read-only into a second container and run as a normal
    user, NEXUS started Chrome with `--app=` and the profile directory inside
    `profiles/<profile-uuid>/chromium`, and detected its exit.
  - Upgrade 0.1.0-1 → 0.1.0-2 kept all 39 user files byte-identical; `remove`
    and `purge` removed every package file and left the user data intact; a
    reinstall reused the existing database and profile.

- **Phase 2B.4 M10.3** — GNOME Shell review and release readiness
  (`nexus/research/phase-2b.4/M10_3_EXECUTION_REPORT.md`,
  `M10_3_RELEASE_READINESS.md`). Verdict: CONDITIONAL.
  - No Ubuntu 24.04 GNOME session was available and the environment had to stay
    untouched, so the application grid, icon rendering, launcher association and
    Wayland window identity are **unverified**. No VM or desktop software was
    installed for this.
  - Verified without a desktop: desktop entry, icon and AppStream metadata are
    valid and use one ID; the icon renders at 16–256 px and resolves from the
    installed hicolor theme; `appstreamcli` reports only the missing homepage.
  - Release metadata was split into verified, optional and required. The
    maintainer name and email are still a placeholder and must come from the
    owner; no identity was invented.
  - The M10.2 download note was reproduced deterministically: WebKit sends a
    `response` policy decision, NEXUS handles only `navigation-action`, so a
    response with an unsupported MIME type and no `Content-Disposition` cancels
    the load (`Frame load interrupted`). The proposed fix is documented and not
    applied.
  - No source or packaging file changed; the artifact and its SHA-256 are
    unchanged. 230 debug and 229 release tests pass, `make check` exits 0.

- **Phase 2B.4 M10.4** — response policy for undisplayable downloads
  (`nexus/research/phase-2b.4/M10_4_EXECUTION_REPORT.md`). Verdict: PASS.
  - `src/webkit.rs` now handles the WebKit `response` policy decision: a
    top-level `http`/`https` response whose MIME type the view cannot display
    becomes a normal download instead of `Frame load interrupted`. Displayable
    responses and every non-network URI keep the old behaviour.
  - The existing download policy is unchanged (per-application directory, name
    sanitising, exclusive `.part`, hard-link publication, cancel on close and
    shutdown, no lifecycle write).
  - Evidence: 2 new graphical tests (`/file` downloads, `/plain` still renders);
    230 headless tests pass, `make check` exits 0, and all 6 existing download
    graphical tests still pass.
  - The `.deb` was not rebuilt, so the artifact predates this source change.
    A download still logs `Frame load interrupted` and shows the reload banner
    while the runtime is `Active`, exactly as an attachment download always has.

- **Phase 2B.4 M10.5** — packaging corrections and release candidate
  (`nexus/research/phase-2b.4/M10_5_EXECUTION_REPORT.md`,
  `M10_5_RELEASE_CANDIDATE.md`). Verdict: CONDITIONAL.
  - The package identity is now the owner's real one: `Kader Raji
    <kaderraji9@gmail.com>`, homepage `https://github.com/Kaderraji/NEXUS` in
    `control`, the changelog trailer and the AppStream metadata. `appstreamcli
    validate --no-net` and `desktop-file-validate` are clean.
  - `md5sums` lists payload files only, is sorted in the C locale, and is
    verified with `md5sum -c` inside the build script.
  - `nexus-desktop_0.1.0-2_amd64.deb` was built on Noble
    (977,456 bytes, SHA-256
    `c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc`) and
    installed, upgraded and purged in a clean Noble container. Four user files
    stayed byte-identical; only the log changed after a launch.
  - The uncommitted M10.4 `response` change was reviewed and included: it is
    bounded, reuses the M9 download path, and both new tests pass.
  - Open at that point: the WebKit graphical suite left a real `.part` file
    after a cancelled download, and failed in two of ten full runs.

- **Phase 2B.4 M10.6** — WebKit download cancellation and cleanup reliability
  (`nexus/research/phase-2b.4/M10_6_EXECUTION_REPORT.md`,
  `M10_6_DOWNLOAD_RELIABILITY.md`). Verdict: PASS.
  - Root cause, measured with a file-operation trace: cleanup ran when the
    cancel was requested, and WebKit then renamed its own
    `<destination>.wkdownload` file onto the destination, so the removed file
    came back. The entry had already been dropped, so the later `failed` signal
    had nothing to clean.
  - A second defect: `cancel_all` sent `Download::cancel()` twice to the same
    object. WebKitGTK 2.52.6 aborts the process then (SIGSEGV in 9 of 10 runs
    of a new repeated-cancel test).
  - The correction keeps each download owned until `finished` or `failed`,
    cancels it once, removes the `.part` file and its `.wkdownload` companion at
    that completion point, logs removal errors, stops the web process at most
    once, and adds `cancel_downloads()` for a cancel without process stop. A
    `Frame load interrupted` load failure no longer replaces a download message
    with a page error; the lifecycle observation for it is unchanged.
  - Evidence: 10 of 10 targeted cancellation tests for close, shutdown, failure
    cleanup and repeated cancel; 10 consecutive complete WebKit graphical
    suites with 30 of 30 tests each and no failure; 2 complete Chromium suites;
    230 debug and 229 release tests; `make check` exits 0. `rustfmt` is not
    installed, so the formatting gate was not run.

- **Phase 2B.4 M10.7** — final Ubuntu release candidate
  (`nexus/research/phase-2b.4/M10_7_EXECUTION_REPORT.md`,
  `M10_7_RELEASE_CANDIDATE.md`). Verdict: PASS.
  - `nexus-desktop_0.1.0-3_amd64.deb` was built on Noble 24.04.5 with rustc and
    cargo 1.93.1 from the reconciled source that contains M10.6. Artifact:
    975,636 bytes, SHA-256
    `aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062`.
  - Provenance: the packaged binary is byte-identical to the release binary of
    that build (`a5cade37…`), and the source used for it matches the working
    tree (`src/webkit.rs` `c434a48c…`, `src/ui/app_window.rs` `bb91d024…`,
    `tests/webkit_graphical.rs` `a5681cac…`).
  - Clean Noble container: APT resolved the dependencies and installed the
    package; the desktop entry, icon and AppStream file are in place;
    `dpkg --verify` is clean; the dashboard starts, an application opens, a
    WebKitGTK 2.52.6 page renders, a download is saved with exact bytes, closing
    the window during a slow transfer leaves no `.part` file, and an orderly
    shutdown during a transfer leaves none either. Three applications got three
    separate profiles. With no browser installed, a Chromium application shows
    the established error dialog and NEXUS stays usable.
  - Upgrade from `0.1.0-2` to `0.1.0-3` kept every stable user file identical
    (database, owner lock, profile owner file, downloaded file); `remove`,
    `reinstall` and `purge` left the data unchanged and the database readable.
  - Known behaviour, not a package defect: an application whose start address
    is a download is recorded as `Error` after the interrupted navigation, even
    though the file is saved. It is visible in the dashboard and pre-dates this
    phase.

- **Phase 2B.4 M10.8** — download navigation outcome and dashboard state
  (`nexus/research/phase-2b.4/M10_8_EXECUTION_REPORT.md`,
  `M10_8_OUTCOME_SEMANTICS.md`). Verdict: PASS.
  - Root cause, measured from the event order: the response policy calls
    `decision.download()`, WebKit then stops the navigation and reports `Frame
    load interrupted` about 3.5 ms later, and the adapter sent that as a page
    load failure. `Launching + LoadFailed` always records `Error`, so an
    application that never reached a page was marked failed while its download
    was still being saved. The `WebKitDownload` object did not exist yet at that
    moment, so "a download is active" cannot decide it.
  - Correction: `WebEvent::LoadFailed` now carries `interrupted_by_download`, set
    by a per-view flag that the policy sets in the same call that starts the
    download and that the load-failure handler consumes and clears. Such an
    interruption records no page failure. The new WebKit-only observation
    `Observation::DownloadOutcome { saved }` settles the launch: in `Launching`,
    a saved file gives `Active` (`the launch saved a download`) and a failed
    transfer gives `Error` (`the launch download failed`). In `Active`, `Idle`
    and terminal states it records nothing, so a download from a loaded page is
    still only a banner fact. `DownloadSaved` and `DownloadFailed` report
    through the existing `observe` path, so the generation/token checks refuse
    stale outcomes. No new lifecycle state, no schema change, no new dependency.
  - Accepted limitation: a direct download cancelled by closing the window is
    not reported as successful, but it ends in `Error` through the existing
    window-close rule, with the reason `the window closed before the launch
    completed`.
  - Evidence: 7 new window tests assert persisted lifecycle state, stored reason
    and banner for success, genuine failure, failed download, cancelled
    download, ordinary page, stale generation and completion/cancellation race;
    10 consecutive complete WebKit graphical suites with 37 of 37 tests each and
    no orphaned `.part` or `.wkdownload` file; 2 complete Chromium suites; 230
    debug and 229 release tests; `make check` exits 0. `rustfmt` and `clippy` are
    not installed, so those two gates were not run.
  - The M10.8 sources are in the working tree only. `0.1.0-3` does not contain
    them.

- **Phase 2B.4 M10.9** — Ubuntu release candidate `0.1.0-4`
  (`nexus/research/phase-2b.4/M10_9_EXECUTION_REPORT.md`,
  `M10_9_RELEASE_CANDIDATE.md`). Verdict: PASS.
  - `nexus-desktop_0.1.0-4_amd64.deb` was built on Noble 24.04.5 with rustc and
    cargo 1.93.1 from the reconciled source that contains M10.8. Artifact:
    981,196 bytes, SHA-256
    `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214`.
  - Provenance: the packaged binary is byte-identical to the release binary of
    that build (`7d06db36…`); the source hashes match the working tree and the
    M10.8 code paths and seven regression tests are in that source.
  - Clean Noble container: APT resolved the dependencies and installed the
    package; desktop entry, icon and AppStream file are in place;
    `dpkg --verify` is clean; `desktop-file-validate` and
    `appstreamcli validate --no-net` exit 0; the dashboard starts, a WebKitGTK
    2.52.6 page renders, and the database is at schema 3 with
    `integrity_check` = `ok`.
  - M10.8 behaviour through the installed graphics: a direct download ends
    `active` with `the launch saved a download` and no false error; an
    unreachable address still ends `Error`; a truncated transfer ends `Error`
    with `the launch download failed`; a window closed during a slow transfer
    removes `.part` and `.wkdownload` and ends `Error` with the window-close
    reason; five applications got five profiles; with no browser installed the
    Chromium application shows the established error dialog.
  - Upgrade from `0.1.0-3` to `0.1.0-4` kept every stable user file identical
    except the SQLite SHM index; `remove`, `reinstall` and `purge` left the data
    readable.
  - Regression: 230 debug and 229 release tests pass, `make check` exits 0, ten
    WebKit graphical suites pass with 37 of 37 tests and no orphaned `.part` or
    `.wkdownload`, and two Chromium graphical suites pass. `rustfmt` and
    `clippy` are not installed, so those gates were not run.

- **Phase 2B.4 M10.10** — Ubuntu 26.04 compatibility of `0.1.0-4`
  (`nexus/research/phase-2b.4/M10_10_EXECUTION_REPORT.md`,
  `M10_10_COMPATIBILITY_MATRIX.md`). Verdict: PASS.
  - The same artifact (size and SHA-256 unchanged) installed in a clean Ubuntu
    26.04.1 container with GTK 4.22.4, libadwaita 1.9.1, GLib 2.88.0 and
    WebKitGTK 2.52.6; `dpkg --verify` clean, no maintainer scripts, `apt-get
    check` and `dpkg -C` exit 0.
  - Under X11 (Xvfb + openbox): dashboard and database at schema 3, eight
    applications with eight profiles, clean close and exit 0. Every accepted
    M10.8 outcome reproduced: direct download `active` with `the launch saved a
    download`, unreachable host `Error` with `the page failed to load`, truncated
    transfer `Error` with `the launch download failed`, window close during a
    slow transfer `Error` with the window-close reason and no stray `.part`.
  - Chrome 159 launched, its window was attributed, the runtime exited cleanly
    and unrelated Chrome processes survived. Ten WebKit graphical suites passed
    (37 tests each); two Chromium suites passed on the 26.04 host. The Chromium
    suite could not run inside the container because the prebuilt test binary
    embeds the host build path and the container has no Brave.
  - GNOME Shell and native Wayland remain unverified; the 26.04 test ran on X11
    only. `rustfmt` and `clippy` are still not installed.

- **Phase 2B.4 M11.1** — public repository and release tag
  (`nexus/research/phase-2b.4/M11_1_PUBLICATION_FINAL_REPORT.md`).
  - `Kaderraji/NEXUS` is public; `main` is
    `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc`. Tag `v0.1.0-4` is annotated,
    object `316e2bfd…`, peels to `d3ec8b9` (the release source).
  - The whole M0–M11.1 history is committed on `feat/phase-1-foundation`; the
    branch was pushed to `main` with a fast-forward.
- **Phase 2B.4 M11.2 Gate A** — read-only provenance audit
  (`nexus/research/phase-2b.4/M11_2_GATE_A_PROVENANCE_AUDIT.md`). Verdict:
  CONDITIONAL. The `0.1.0-4` artifact is internally consistent and its binary
  hash matches the historical report, but no contemporaneous build record,
  toolchain pin, timestamp normalisation or checksum list exists, and the tag
  postdates the build.
- **Phase 2B.4 M11.2 Gate B** — build provenance implementation
  (`nexus/research/phase-2b.4/M11_2_GATE_B_EXECUTION_REPORT.md`). Verdict:
  CONDITIONAL.
  - `packaging/release/build-release.sh` builds a release directory only from
    an identified commit with a clean index and worktree. It records the commit
    and tree, the toolchain and host versions, the exact command, the
    `SOURCE_DATE_EPOCH` and its derivation, and the path remaps. It writes
    `provenance.txt` and a deterministic `SHA256SUMS`, then verifies both.
  - `packaging/release/nexus-provenance` writes and verifies the record and
    fails closed. `test-nexus-provenance.sh` passes 30 cases, including all 11
    required negative cases. `nexus-release` still owns the checksum and
    signing path.
  - `build-deb.sh` now takes `SOURCE_DATE_EPOCH` from the commit time and stops
    if none can be resolved; the changelog, payload mtimes and `ar` members all
    use it. `rust-toolchain.toml` pins rustc 1.93.1.
  - Two test builds of `0.1.0-5` from the same source in different absolute
    directories produced a **byte-identical** executable
    (`fd96b723…75a37`) and package (`3cd88440…dbc86`); only the external
    `provenance.txt` and `SHA256SUMS` differ, by build directory and wall-clock
    time. See `M11_2_REPRODUCIBILITY_RESULTS.md`.
  - Path remaps removed all home, Cargo-home, checkout and build-directory
    strings. 44 `/build/rustc-…` strings remain from the distro `rustc`'s
    precompiled `libstd`; they are documented and not removable here.
  - Regressions: 230 headless tests, 37/37 WebKit graphical and 27/27 Chromium
    graphical tests on `:0`, `make check` and the provenance suite pass.
    `rustfmt`/`clippy` are still not installed.
  - Test artifacts are local, unsigned and marked `release-candidate: no`. The
    release path still needs a clean committed source and the Noble
    environment. `0.1.0-4` and its tag are unchanged.
- **Phase 2B.4 M11.2 Gate C1** — read-only review of the Gate B implementation
  (`nexus/research/phase-2b.4/M11_2_GATE_C1_IMPLEMENTATION_REVIEW.md`).
  Verdict: CONDITIONAL, with two High findings: `build-deb.sh` overwrote an
  existing `.deb` and defaulted to version `0.1.0-4`, and `Installed-Size`
  came from `du`, which follows the filesystem.
- **Phase 2B.4 M11.2 Gate C2** — release tooling hardening
  (`nexus/research/phase-2b.4/M11_2_GATE_C2_EXECUTION_REPORT.md`). Verdict:
  PASS. H1, H2 and M1–M7 are fixed and tested.
  - `build-deb.sh` now requires `--version`, refuses `0.1.0-4` without
    `--allow-historical`, refuses an existing package without `--overwrite`,
    builds into a hidden temporary file and publishes atomically, pins
    `LC_ALL=C`/`TZ=UTC`, and computes `Installed-Size` from payload file sizes
    instead of `du`.
  - `nexus-provenance` now verifies the executable inside the `.deb`
    (`dpkg-deb --fsys-tarfile`, never installed), the Debian control metadata,
    the ELF machine, and the agreement between version, architecture and file
    names. `write` records `status: incomplete`; only `finalize` records
    `status: complete`, after full verification. `--require-release` demands a
    clean tree, an annotated tag that peels to `HEAD`, and that commit recorded.
  - `build-release.sh` requires `--tag`, checks the annotated tag, has
    `--preflight-only`, and publishes from a hidden staging directory only
    after the whole directory verifies.
  - Tests: 61 provenance cases, 33 release-entry cases, 36 packaging cases
    (1 skipped: no non-English locale is installed). Package bytes are
    identical across tmpfs and ext staging trees and across caller locales.
  - Regressions: 230 headless tests, `make check`, 37/37 WebKit and Chromium
    graphical suites on `:0`. `rustfmt`/`clippy` still not installed.
  - `0.1.0-4` and its tag are unchanged; nothing is committed, staged or
    pushed.
- **Phase 2B.4 M11.2 Gate D2.1** — source-version consistency
  (`nexus/research/phase-2b.4/M11_2_GATE_D2_1_VERSION_ENFORCEMENT_REPORT.md`).
  Verdict: PASS.
  - Policy rule 1 of `M11_0_RELEASE_ENGINEERING_AUDIT.md` was documented but not
    enforced: both build entry points accepted any Debian version. The package
    version must now be the `Cargo.toml` `[package]` version plus a Debian
    revision.
  - `build-deb.sh` and `release/build-release.sh` each read the version from the
    `[package]` table with the same fail-closed routine, so a dependency table, a
    missing key or a missing manifest can never supply the value. The check is a
    literal prefix test, so `0.1.0-10` matches `0.1.0` while `0.10.0-1` does not.
  - Rejection happens before any repository query, output path or build. 17 new
    packaging cases and 11 new release-entry cases cover both directions and the
    side effects; the packaging suite is 56 passed (1 skipped), the release suite
    44 passed.
- **Phase 2B.4 M11.3** — CI architecture and hosted CI
  (`nexus/research/phase-2b.4/M11_3_GATE_A_CI_ARCHITECTURE_AUDIT.md`, and the
  M11.3 Gate C reports in the same folder).
  - Gate B added `.github/workflows/ci.yml` (`1112596`, 2026-12-14) with three
    jobs: `lint`, `unit` and `packaging`. Actions are pinned to full commit
    SHAs, permissions are read-only, and there are no secrets, cache or
    artifact upload.
  - Gate C: formatting commit `3105a34`, two Clippy warning fixes `f94a2d3`,
    optional Brave test `e749af2`, and test-count comment correction `3cddca5`.
    The hosted run `49267717304` succeeded on `3cddca5`.
  - `lint` asserts `rustfmt` and `clippy` 1.93.1 are installed, then runs
    `make lint`; the other CI jobs rely on the same pinned toolchain.
- **Phase 2B.4 M11.4A** — release baseline audit, process remediation and
  independent-review report (reports `M11_4A_*` in the same folder).
  - Hosted run `49279188353` succeeded on `3cddca5` (M11.4A.5). M11.4A.6
    verdict: CONDITIONAL — blocked because no independent reviewer account
    exists; no review was created by the author account.
- **Phase 2B.4 M11.4B** — Ubuntu 24.04 compatibility job
  (`M11_4B_*` reports in the same folder).
  - `fd7ed0f` (2026-12-14) added `noble-compatibility`; `7c3f968` made the
    openbox readiness wait deterministic. Hosted run `49349330749` succeeded
    on `7c3f968`.
  - The job builds on Ubuntu 24.04, makes a disposable `0.1.0-ci` package,
    verifies its metadata and payload, installs it, starts NEXUS under Xvfb and
    openbox until `database ready`, closes the window and requires exit code 0.
    It does not run the Rust test suites or upload the package.
- **Phase 2B.4 M11.4C** — final release-readiness audit
  (`M11_4C_FINAL_RELEASE_READINESS_AUDIT.md`, 2026-12-14). Verdict: Technical
  readiness PASS, Governance CONDITIONAL, Overall CONDITIONAL.
- **Phase 2B.4 M11.4D** — governance remediation
  (`M11_4D_GOVERNANCE_REMEDIATION_REPORT.md`, 2026-12-14).
  - Branch protection on `main` now requires `lint`, `unit`, `packaging` and
    `noble-compatibility` (GitHub Actions app, strict up-to-date). PR #1 title
    was corrected; PR #1 remained open and unmerged.
- **Phase 2B.4 M11.4E.1** — single-maintainer exception assessment
  (`M11_4E_1_SINGLE_MAINTAINER_EXCEPTION_ASSESSMENT.md`, 2026-12-14).
  Assessment only; the owner decision is PENDING and no exception was granted.
  The standing rule is no merge without an independent review.
- **Phase 2B.4 M11.4F.1–.3** — WebKit graphical CI
  (`M11_4F_1_*` through `M11_4F_3*` reports in the same folder).
  - CI now has five jobs: `lint`, `unit`, `packaging`, `noble-compatibility`
    and `graphical-webkit`.
  - `75d400d` added the WebKit graphical job (2026-12-14); `0fba4c6` verified
    Xvfb identity before cleanup; `31f9554` stabilized the graphical test
    lifecycle; `2d2b4c0` closed the verification sequence; `e381b28` targeted
    only stable WebKit crash-test processes; `aa8bd79` (2026-12-15) formatted
    the crash fixture.
  - Hosted run `49506076958` succeeded on `31f9554`, with 37 of 37 WebKit
    graphical tests passing. The M11.4F.4 audit also recorded hosted run
    `49543152648` succeeding on `aa8bd79`, with 233 unit tests, 37 of 37 WebKit
    graphical tests, and the Noble job passing on `0.1.0-ci`.
  - `graphical-webkit` runs 37 WebKit graphical tests under Xvfb :99 with no
    window manager and no session bus, and requires exactly 37 started tests
    and the summary `37 test(s) passed`. There is still no hosted Chromium
    graphical job; the unit job tolerates an absent Brave.
- **Phase 2B.4 M11.4F.4** — read-only release audit (2026-12-15, at `aa8bd79`).
  Verdicts: Technical PASS, Security PASS, Artifact/provenance CONDITIONAL,
  Platform compatibility CONDITIONAL, Governance FAIL, Publication readiness
  FAIL. PR #1 was open and unmerged with 18 commits and no reviews. Local tag
  `v0.1.0-5` peels to `118a622`; its candidate artifacts are local, unsigned and
  built on Ubuntu 26.04. No release was published.
- **Phase 2B.4 M11.4F.6** — read-only remediation audit (2026-12-15, at
  `aa8bd79`). All seven expected remediation items were FAIL (not
  implemented). Baseline: 233 headless tests, `make prov-test` 161 passed + 1
  skipped, release verifier 66 passed only when run standalone.
- **Phase 2B.4 M11.4F.7** — publication remediation, local commits only
  (2026-12-15).
  - `6be28f57018a9c4f77f73bebd56468a3e6c74449`
    `test(packaging): run release verifier suite in prov-test`: `make prov-test`
    now runs provenance (61), release entry (44), package builder (56 pass,
    1 skipped locally) and release verifier (66). Both CI packaging calls use
    the aggregate target.
  - `6ac3a27274043676263fd06dd009799054faaa6b`
    `ci(test): show optional Brave discovery skip in logs`: the unit job adds a
    `--nocapture` step for `brave_is_discovered_when_installed`; the skip line
    says `not installed; not tested`. Chrome discovery stays required.
  - `e2cbf6783c0827d8716765e32179f9ec5911e18d`
    `docs: add root README, MIT license and release notes`: root `README.md`,
    `LICENSE` (MIT, NEXUS contributors) and `CHANGELOG.md`. They describe the
    runtime model, profile isolation, tested platform boundaries and the
    unpublished candidate state, with no RAM-saving or cross-platform claim.
  - `933438315e7726f2d80582bb703813e1ac2a1f01`
    `docs(packaging): mark historical install and candidate status`: packaging
    README labels `0.1.0-4` install commands as historical, describes
    `0.1.0-5` as a local unsigned candidate and gives no public artifact link.
  - `60c3422854f860485d8c9d75dced09709bfa7172`
    `docs(provenance): document local paths in remap fields`: the format
    document now states that `remap-path-prefix` and `c-compiler-flags` record
    the local compiler prefix maps verbatim. The candidate record was not
    changed; `nexus-provenance verify` returns PASS with the original hashes.
  - `cabddd75896e5fd936e1d9c0131b98620f51bfd9`
    `docs(packaging): avoid local build host path in candidate note`: the
    packaging README keeps the `0.1.0-5` note generic instead of naming the
    build host path.
  - At that gate the STATUS/MEMORY update was the final local commit. Nothing
    was pushed, fetched, tagged, signed, uploaded or changed on PR #1 at that
    time.
  - Verified after the code/test changes: `make prov-test` exit 0 (61, 44, 56
    pass + 1 skip, 66 pass); `cargo test --locked` 233 passed, 0 failed;
    `make lint` exit 0 with fmt/clippy SKIPPED locally; `git diff --check`
    clean.
- **Phase 2B.4 M11.4F.14A** — documentation synchronization (2026-12-15).
  - The M11.4F.7 commits were pushed to `origin/feat/phase-1-foundation`, and
    hosted CI run `49649990734` succeeded on exact HEAD `072b6081` with all
    five jobs passing: `lint`, `unit` (233 tests), `packaging` (61, 44, 55 + 2
    skipped, 66), `noble-compatibility` (Ubuntu 24.04.5, disposable `0.1.0-ci`
    build, install, launch, schema 3 readiness, visible window, clean shutdown,
    no surviving process) and `graphical-webkit` (37/37).
  - `docs/STATUS.md` and `CHANGELOG.md` were corrected to describe this state.
    The validation was read-only with respect to the hosted evidence; no
    commit, push, PR change, tag or release action was taken in this gate.
  - CI run `49649990734` tested `072b6081`, not `v0.1.0-5` / `118a622`. It did
    not build or install `0.1.0-5` on Noble; the Noble job tested only the
    disposable `0.1.0-ci` package.

## In progress

Nothing is mid-change in the runtime or tooling. The local
`feat/phase-1-foundation` branch is ahead of the remote branch by the
documentation commits after `072b6081`. The M11.4F.14A synchronization commit
is `370ec5d3c08d36f56fb1301c53b3e4057e947293`; its status correction commit is
`b563c4447d90a82c92331eb01d0777bb219c02d5`. The current local commit clarifies
the branch status. The remote PR head before the pending push remains
`072b6081d9a1203f7e7ce143cde3f6873bf70bdd`, and that commit is the last hosted
CI-verified baseline. The documentation commits have not been pushed to the
remote branch; run `49649990734` tested `072b6081`, not those later commits.
The 26 local research reports under `nexus/research/phase-2b.4/` remain
untracked and unchanged.

## Next steps

1. Independent review of PR #1 remains required. The single-maintainer
   exception decision is PENDING. Do not merge without explicit authorization.
   The last hosted CI-verified baseline is `072b6081`; the later documentation
   commits have not passed hosted CI.
2. Keep the local `v0.1.0-5` tag unpushed; it is not tested by run
   `49649990734` and is not a published release.
3. Build the next release-mode candidate on Ubuntu 24.04 (Noble) from a clean
   annotated tag. It should supersede the local unsigned `0.1.0-5` candidate
   that was built on Ubuntu 26.04.
4. Owner decisions still open: signing key, release authorization, repository
   and upload. Nothing may be published without them.
5. Remaining technical debt: GNOME Shell and native Wayland are untested; the
   Chromium graphical suite has no hosted job; WebKit permission prompts and
   popup handling are open; M8.3 Low findings remain (engine-directory symlink
   L6, banner not cleared on a successful load L1, empty-poll debounce L2,
   delete leftovers L8); measurement debt remains.

## Blockers

- **Technical:** the last hosted CI-verified baseline is `072b6081`; the later
  documentation commits have not passed hosted CI. Local `rustfmt` and `clippy`
  are not installed, so only hosted CI has verified those gates.
- **Artifact/provenance:** no signed release-mode artifact exists. `0.1.0-5` is
  a local unsigned candidate built on Ubuntu 26.04.
- **Platform compatibility:** GNOME Shell integration and native Wayland are
  unverified; no universal Linux compatibility claim exists.
- **Governance:** no independent review; single-maintainer exception pending;
  PR #1 is open and unmerged.
- **Publication:** nothing is tagged for publication, pushed as a release,
  signed or uploaded; there is no release authorization.

Known limitations of the current build:

- Chromium runs in an external browser: native Wayland windows are not
  attributed, `x11-utils` is required, permissions/popups follow the browser's
  own settings, and no close/focus action exists in the UI.
- Cross-session ownership is enforced by `nexus.owner.lock` in the canonical
  data directory, held through one open descriptor for the process lifetime and
  acquired before the startup barrier and `AppContext`. The guarantee covers a
  local filesystem and a data directory that another process does not modify;
  network filesystems are not supported, and deleting the lock file while NEXUS
  runs is outside the trust boundary.
- Startup reconciliation retries ambiguous Chromium evidence 12 times at 500 ms
  with fresh evidence, then reports it and waits for the user to open the
  application. The exact transient second-main condition was not reproduced
  deterministically; the retry policy and unique-owner adoption were verified
  separately.
- `Auto` still resolves to WebKit at launch without rewriting the stored
  preference; the Chromium brand is chosen explicitly per application.
- Popups, file uploads and every permission request are refused, with no UI;
  service-worker offline interception is not verified. Restricted downloads are
  implemented (M9, and M10.4 for a response with no disposition). A download
  still logs one `Frame load interrupted` warning because WebKit reports the
  cancelled navigation; since M10.6 that report no longer replaces the download
  message with a page error, and since M10.8 it no longer records a page load
  failure either. A crashed web process can still leave `.part` and
  `.wkdownload` files, which are never published.
- No automatic unloading, scheduler, memory policy, profile deletion, backup or
  cross-engine migration. Deleting an application never closes its Chromium
  window and never deletes profile data.
- A database newer than this build is refused at startup (closed by M10.1):
  the file stays unchanged and the process exits non-zero.
- The engine subdirectory inside a profile is not symlink-checked (M8.3-L6); a
  same-user link inside the `0700` profile can redirect that engine's data.
- Hard-killing NEXUS can leave a row saying `Active`; the next start reconciles
  it against live Chromium evidence before reuse: a clean end is
  `Unloading → Unloaded`, a verified-dead lock owner is `Crashed`, and uncertain
  evidence writes nothing. A row left `Idle` is kept as `Idle` and reconciled on
  open, because the browser may still be running without a window.
