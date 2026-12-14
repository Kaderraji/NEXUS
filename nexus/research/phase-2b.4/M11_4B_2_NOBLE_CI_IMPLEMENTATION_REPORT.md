# NEXUS M11.4B.2 — Ubuntu Noble CI Compatibility Job

- **Date:** 2026-12-14
- **Mode:** CI workflow implementation, local validation and report. No commit, no push, no hosted run.
- **Source baseline:** `3cddca568add0c986e305e0f67c62ec5164f7d12`
- **Verdict:** **CONDITIONAL** — the job is implemented and validated locally, including a verbatim rehearsal of the launch step on Ubuntu 24.04. It has not run on the hosted runner, so hosted evidence is still missing.

## 1. Source baseline

| Item | Value |
| --- | --- |
| Repository | `Kaderraji/NEXUS` |
| Local `HEAD` | `3cddca568add0c986e305e0f67c62ec5164f7d12` |
| `origin/feat/phase-1-foundation` | `3cddca568add0c986e305e0f67c62ec5164f7d12` |
| `origin/main` | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` (unchanged) |
| Branch | `feat/phase-1-foundation` |
| Tags | `v0.1.0-4`, `v0.1.0-5` — unchanged |
| PR #1 | open, unmerged, not modified |
| Tracked change in this gate | `.github/workflows/ci.yml` only, `+179 / −0` |
| Untracked reports | 16, left in place and not committed |

## 2. Workflow change

One job was appended to `.github/workflows/ci.yml`. The existing `lint`, `unit`
and `packaging` jobs are byte-identical: the diff has 179 added lines and zero
removed lines.

| Field | Value |
| --- | --- |
| Job id / name | `noble-compatibility` |
| Runner | `ubuntu-24.04` |
| Timeout | 40 minutes |
| Permissions | inherited `contents: read`; no job-level override |
| Triggers | unchanged (`pull_request` and `push` on `main`) |
| Actions | the existing pinned `actions/checkout@d23441a4…` only |
| Secrets / OIDC / environments | none |
| Artifact upload | none |
| Publication | none |

Steps, in order:

1. Check out source (`persist-credentials: false`).
2. Install Noble build, runtime and headless-display packages.
3. Show the distribution and native library versions.
4. Install Rust 1.93.1 with `rustup`.
5. Assert the pinned toolchain is in use (`rustc 1.93.1`).
6. Build the debug profile: `cargo build --locked`.
7. Build the release profile: `cargo build --locked --release`.
8. Run the release-tooling suites: `make prov-test`.
9. Build a disposable compatibility package with `nexus/packaging/build-deb.sh`.
10. Verify the package metadata, payload and declared dependencies.
11. Install the package with `dpkg -i`.
12. Launch under Xvfb, wait for the ready state, close the window, require a zero exit code.

## 3. Dependency installation list

```text
build-essential pkg-config git python3 gpg gzip tar
dpkg-dev fakeroot
libgtk-4-dev libadwaita-1-dev libwebkitgtk-6.0-dev libsqlite3-dev libx11-dev
libgtk-4-1 libadwaita-1-0 libwebkitgtk-6.0-4 libsqlite3-0
xvfb xauth x11-utils xdotool wmctrl openbox dbus-x11 procps fonts-dejavu-core
```

The `-dev` packages are needed for the two builds and for `pkg-config`. The
runtime libraries are needed for `dpkg -i` and for the launch. `xvfb`, `xauth`,
`x11-utils`, `xdotool`, `wmctrl`, `openbox`, `dbus-x11` and `procps` are needed
for the disposable display session and the controlled window close.
`fonts-dejavu-core` avoids a font-less GTK start. `gpg`, `gzip`, `tar` and
`python3` are prerequisites of `make prov-test`.

All names exist in the Noble archive. The audit in `M11_4B_1` installed the same
runtime set inside an `ubuntu:24.04` container and confirmed the versions.

## 4. CI-only package version

The job builds `0.1.0-ci`:

```text
SOURCE_DATE_EPOCH="$(git log -1 --format=%ct)" \
  nexus/packaging/build-deb.sh \
    --binary nexus/target/release/nexus \
    --version 0.1.0-ci \
    --out "$RUNNER_TEMP/noble-deb"
```

`0.1.0-ci` satisfies both existing rules: it is a valid Debian version
(`[A-Za-z0-9.+~]+` revision) and it passes the literal source-version prefix
test against `Cargo.toml` (`0.1.0-<revision>`). It cannot be confused with
`0.1.0-4` or `0.1.0-5`. The output directory is under `$RUNNER_TEMP`, is never
uploaded, and is discarded with the runner.

## 5. Build, package, install and launch commands

| Step | Command |
| --- | --- |
| Debug build | `cargo build --locked` (in `nexus/`) |
| Release build | `cargo build --locked --release` (in `nexus/`) |
| Release tooling | `make prov-test` (repository root) |
| Package | `build-deb.sh --binary … --version 0.1.0-ci --out "$RUNNER_TEMP/noble-deb"` |
| Metadata check | `dpkg-deb -f "$PACKAGE" Package Version Depends Section Architecture Installed-Size` |
| Payload check | `dpkg-deb -x` then `sha256sum` of `usr/bin/nexus` against `target/release/nexus` |
| Dependency check | every name in `Depends` must report `install ok installed` from `dpkg-query` |
| Install | `sudo dpkg -i "$PACKAGE"`, then `dpkg -s nexus-desktop` and `dpkg --audit` |
| Launch | `Xvfb :99`, `dbus-launch`, `openbox`, then `nexus > "$log" 2>&1 &` |
| Ready check | bounded 60 s loop for `database ready` in the log |
| Close | `wmctrl -c 'NEXUS'` (EWMH close, the same path as the window close button) |
| Exit check | `wait "$app"`, require code 0, require the shutdown log line, require no surviving `nexus` process |

## 6. Startup and shutdown evidence

The launch step was rehearsed **verbatim** inside a disposable `ubuntu:24.04`
container. The step body was extracted from the YAML with a parser, not copied by
hand, so the rehearsal ran the same text the runner will run. The container had
the runtime libraries, Xvfb, openbox, wmctrl, xdotool and dbus, and the
`0.1.0-5` package installed to provide `/usr/bin/nexus` (the same application
code path; the audit already proved that a Noble-built `0.1.0-ci` package builds
and installs).

Result of the final rehearsal:

```text
1280 800
INFO nexus::application: NEXUS starting version="0.1.0" data_dir=/root/.local/share/nexus
INFO nexus::application: database ready schema_version=3
0x00400004  0 4042422e3680 NEXUS
INFO nexus::application: primary NEXUS instance acquired; runtime initialisation may begin
INFO nexus::core::instance_lock: database ownership acquired
INFO nexus::database::migrations: applied migration version=1
INFO nexus::database::migrations: applied migration version=2
INFO nexus::database::migrations: applied migration version=3
INFO nexus::application: database ready schema_version=3
INFO nexus::application: NEXUS shutting down
INFO nexus::application: NEXUS exited exit_code=ExitCode(0)
clean startup and clean shutdown on Noble
STEP EXIT: 0
```

The two warnings in the log are expected in a headless container and do not stop
startup: `libEGL … DRI3` (no GPU) and `Gtk-WARNING … accessibility bus` (no
`org.a11y.Bus` service).

### 6.1 Defect found and fixed during the rehearsal

The first rehearsal reached a clean shutdown but the step exited 1. The cause was
the shutdown assertion:

```text
grep -q 'NEXUS exited exit_code=ExitCode(0)' "$log"
```

The file log layer sets `with_ansi(false)`, but the stderr layer does not, and
the launch redirects stderr into the same file. The line therefore contains ANSI
escape sequences between the fields, so the plain substring never matches. The
step now strips the codes first:

```text
sed -e 's/\x1b\[[0-9;]*m//g' "$log" | grep -q 'NEXUS exited exit_code=ExitCode(0)'
```

The second rehearsal passed with `STEP EXIT: 0`. No runtime code was changed.

## 7. Chromium test exclusions and rationale

The job does not run `cargo test`. The reasons are recorded in `M11_4B_1` §5:

- `chromium_tests` requires an installed Google Chrome. The Noble runner image
  has no browser, so `chrome_is_discovered_on_this_host` and
  `the_default_selection_is_deterministic_and_switchable_by_availability` fail
  for an environmental reason, not a Noble reason.
- `chromium_graphical` (27 tests) and `webkit_graphical` (37 tests) need a real
  display and a real browser session.

The existing `unit` job runs the complete suite on Ubuntu 26.04, where Chrome is
present. This job answers a different question: does the source build, package,
install and launch on the oldest supported distribution. No test was weakened,
skipped or reported as passing. The exclusion is stated in the job comment.

## 8. Local validation results

| Check | Result |
| --- | --- |
| YAML parse (PyYAML 6.0.3) | **pass** |
| Job list | `lint`, `unit`, `packaging`, `noble-compatibility` |
| `permissions` | `contents: read` only |
| Triggers | `pull_request` and `push` on `main`, unchanged |
| Actions | one pinned `actions/checkout` commit, used four times |
| Secrets / OIDC / upload / publication | none found |
| Diff shape | `+179 / −0`; the three existing jobs are unchanged |
| `git diff --check` | **pass** (exit 0) |
| `cargo test --locked` (host, 26.04) | **233 passed, 0 failed** |
| `make prov-test` | **61 + 44 + 56 passed, 0 failed, 1 skipped** |
| Noble launch-step rehearsal | **pass**, `STEP EXIT: 0` |

The one skipped provenance assertion is the existing non-English locale check,
which the host does not provide. It is unchanged by this gate.

## 9. Remaining limitations

1. **No hosted run.** The job has never executed on GitHub Actions. Local
   rehearsal is not hosted evidence.
2. **The full job was not rehearsed end to end.** The build, package and install
   steps were proven on Noble in `M11_4B_1`; the launch step was rehearsed
   verbatim here. The `0.1.0-ci` package build itself was not executed locally in
   this gate.
3. **No graphical test coverage.** The 64 graphical tests still run nowhere in
   CI.
4. **Noble sits exactly at the GTK 4.14 and libadwaita 1.5 floors.** A
   point-release regression in either package would break the build first.
5. **The close path depends on a window manager.** `wmctrl -c` sends
   `_NET_CLOSE_WINDOW`, so the job starts `openbox`. Without a WM the close would
   not be delivered.
6. **The package is disposable.** It is not signed, not uploaded and not a
   release candidate.

## 10. Confirmation of no side effects

- No commit, push, merge or rebase occurred.
- No hosted CI run was triggered.
- No branch protection, repository setting, secret or tag was changed.
- PR #1 was not modified.
- No artifact was built for publication, signed, uploaded or published.
- The only tracked change is `.github/workflows/ci.yml`; the index is empty.
- This report is untracked and not committed.

## 11. Verdict

**CONDITIONAL.** The Noble compatibility job is implemented as specified, the
existing jobs and workflow security properties are unchanged, and the launch and
shutdown path is proven on Ubuntu 24.04 by a verbatim rehearsal. The condition is
hosted evidence: the job must run once on `ubuntu-24.04` before this can be
called a guarantee.

## 12. Stop

Stopped after local validation and this report. Awaiting explicit authorization
for the next gate.
