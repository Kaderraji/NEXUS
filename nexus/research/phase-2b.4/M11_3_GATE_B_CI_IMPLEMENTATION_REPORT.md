# NEXUS M11.3 Gate B — Minimal GitHub Actions CI Foundation

Date: 2026-12-14
Phase: 2B.4 / M11.3 / Gate B
Mode: workflow implementation and local validation. Nothing was committed,
staged, pushed or triggered on GitHub.

---

## 1. Executive verdict

**CONDITIONAL.**

The single authorized workflow file exists, with exactly three independent jobs
on `ubuntu-26.04`, a read-only token, one third-party action pinned to a full
commit SHA, and the repository's own test commands. All local structural checks
pass and both test commands that can run here pass with the expected counts.

Two things stop a PASS verdict, and neither is a defect in the workflow:

1. **`actionlint` is not installed on this host**, and installing it is not
   authorized. Validation used PyYAML 6.0.3 plus a purpose-written structural
   checker (§8).
2. **`rustfmt` and `clippy` are not installed on this host**, so the `lint` job
   body has never executed. `make lint` here prints `fmt: SKIPPED` and
   `clippy: SKIPPED`. The workflow guards against that trap (§7.1), but the
   first hosted run is the first real test of formatting and Clippy.

The workflow has not run on GitHub. It cannot: the triggers are `pull_request`
into `main` and `push` to `main`, and this work is uncommitted on
`feat/phase-1-foundation`.

---

## 2. Preflight

| Item | Value |
|---|---|
| Repository root (Git) | `/home/derka/Documents/Proj/light` |
| Branch | `feat/phase-1-foundation` (no upstream) |
| HEAD | `118a622bbe939a6285ffb388e59e764b59f0a126` (matches the expected baseline) |
| `origin/main` | `db2ede13fd3519b3e6fafa53d15891f5a35d7cdc` |
| Existing workflow files | **none**; `find . -name '*.yml' -o -name '*.yaml'` returned nothing |
| `git status --short` before the change | three untracked files: `M11_2_GATE_D2_2_FINAL_PRETAG_REPORT.md`, `M11_2_GATE_D3_RELEASE_BUILD_REPORT.md`, `M11_3_GATE_A_CI_ARCHITECTURE_AUDIT.md` |
| Tags | `v0.1.0-4` = `316e2bfda5649213e7f5fb8acc3fb4181c1c9f99`, `v0.1.0-5` = `facdb6d50d9154ecfabc25b5ec0f2e64ff3878e3` |
| Staged entries | 0 |

The worktree was not clean, as expected. Nothing was cleaned, and all three
existing reports were left untouched.

---

## 3. File created

| Item | Value |
|---|---|
| Path | `.github/workflows/ci.yml` |
| Lines | 155 |
| SHA-256 of the file | `4a3b30730e5d34039d0aad9aea3e0585434a453e3c30479979d1f47da0df0de5` |
| Git state | untracked (`?? .github/`), not staged, not committed |
| Other files created | none |

No other workflow file, and no source, packaging, release, Makefile or
documentation change was made.

---

## 4. Job inventory and runner labels

| Job ID | `name:` | Runner | Timeout | Purpose |
|---|---|---|---|---|
| `lint` | `lint` | `ubuntu-26.04` | 30 min | formatting, Clippy, Python/Bash syntax |
| `unit` | `unit` | `ubuntu-26.04` | 30 min | 230 headless Rust tests |
| `packaging` | `packaging` | `ubuntu-26.04` | 20 min | 161 release-tooling cases |

The three jobs are independent: no `needs:`, no matrix, no shared artifact, no
cache.

The label is written literally three times. `ubuntu-latest` is not used anywhere,
because it migrated to Ubuntu 26.04 during this phase and a moving label would
silently change the environment (Gate A §4).

---

## 5. Triggers, permissions and global settings

```yaml
on:
  pull_request:
    branches: [main]
  push:
    branches: [main]

permissions:
  contents: read

concurrency:
  group: ci-${{ github.workflow }}-${{ github.ref }}
  cancel-in-progress: true

env:
  CARGO_TERM_COLOR: always
  RUST_BACKTRACE: 1
```

- No tag trigger, no `workflow_dispatch`, no `schedule`, no `release` event.
- `permissions` is exactly `contents: read`. No job adds or widens it.
- `concurrency` cancels a superseded run of the same ref. It changes no
  permission and stores nothing.
- The two `env` values are Rust tool output settings; neither is a secret.

---

## 6. Actions

| Action | Version | Full commit SHA | How it was verified |
|---|---|---|---|
| `actions/checkout` | `v6.1.0` | `d23441a48e516b6c34aea4fa41551a30e30af803` | `git ls-remote --tags https://github.com/actions/checkout` returned `refs/tags/v6.1.0` = this SHA; `GET /repos/actions/checkout/git/ref/tags/v6.1.0` returned `type: commit`, same SHA; `GET /repos/actions/checkout/commits/d23441a…` returned date `2026-07-16T19:43:33Z`, message `backport fixes to releases-v6 (#2527)` |

The workflow line carries the identification comment:

```yaml
uses: actions/checkout@d23441a48e516b6c34aea4fa41551a30e30af803 # actions/checkout v6.1.0
```

`with: persist-credentials: false` keeps the job token out of `.git/config`.

**No second action is used.** The Rust toolchain comes from `rustup`, which the
runner image already provides (rustup 1.29.3 in image `20261129.15.1`):

```yaml
rustup toolchain install 1.93.1 --profile minimal
rustup toolchain install 1.93.1 --profile minimal -c rustfmt -c clippy
```

This removes one third-party dependency from the supply chain. The version is the
pin in `nexus/rust-toolchain.toml`, so `cargo` resolves 1.93.1 through the
repository's own pin as well.

---

## 7. Commands and working directories

### 7.1 `lint`

| Step | Working directory | Command |
|---|---|---|
| Check out source | — | `actions/checkout` with `persist-credentials: false` |
| Install GTK4, libadwaita and WebKitGTK development packages | repo root | `sudo apt-get update` then `sudo apt-get install -y --no-install-recommends libgtk-4-dev libadwaita-1-dev libwebkitgtk-6.0-dev libsqlite3-dev libx11-dev pkg-config` |
| Install Rust 1.93.1 with rustfmt and clippy | repo root | `rustup toolchain install 1.93.1 --profile minimal -c rustfmt -c clippy` then `rustup run 1.93.1 rustc --version` |
| Assert that rustfmt and clippy are callable | `nexus` | `cargo fmt --version` and `cargo clippy --version` |
| Run formatting, Clippy and script syntax checks | repo root | `make lint` |

Why the assert step exists: the `Makefile` guards `app-fmt` and `app-lint` with
`command -v cargo-fmt` / `command -v cargo-clippy` and exits 0 with a `SKIPPED`
message when the tool is absent. Without the assert, a missing component would
turn the lint job green while checking nothing. With it, the job fails before
`make` runs. Running the assert inside `nexus/` makes the rustup proxy select the
pinned 1.93.1 toolchain, which is the one `make lint` uses.

`make lint` = `app-fmt` (`cargo fmt --check`) + `app-lint`
(`cargo clippy --locked --all-targets --all-features -- -D warnings`) + Python
and Bash syntax checks over `nexus/research/phase-0.5/scripts/*`, the release
scripts and `packaging/release/nexus-release` / `nexus-provenance`. The policy is
the repository's own; no rule was added or relaxed.

The development headers are installed in this job because
`--all-targets` makes Clippy build the graphical test binaries, which link
`libgtk-4`, `libadwaita-1`, `libwebkitgtk-6.0` and `libX11`. The runner image
manifest lists none of them (Gate A §4).

### 7.2 `unit`

| Step | Working directory | Command |
|---|---|---|
| Check out source | — | `actions/checkout` with `persist-credentials: false` |
| Install GTK4, libadwaita and WebKitGTK development packages | repo root | same six packages as the lint job |
| Install Rust 1.93.1 | repo root | `rustup toolchain install 1.93.1 --profile minimal` then `rustup run 1.93.1 rustc --version` |
| Show the toolchain in use | `nexus` | `rustc --version`, `cargo --version` |
| Run the headless test suite | `nexus` | `cargo test --locked` |

`cargo test --locked` is the command `make app-test` runs, in the same directory.
The job compiles all targets, including `webkit_graphical` and
`chromium_graphical`, which are `harness = false` and print
`… graphical tests skipped` without `--ignored`; they contribute 0 tests and do
not need a display. No test is filtered, renamed or weakened.

### 7.3 `packaging`

| Step | Working directory | Command |
|---|---|---|
| Check out source | — | `actions/checkout` with `persist-credentials: false` |
| Install Rust 1.93.1 | repo root | `rustup toolchain install 1.93.1 --profile minimal` then `rustup run 1.93.1 rustc --version` |
| Assert that the packaging suite prerequisites exist | repo root | loop over `cargo rustc git python3 dpkg-deb dpkg-shlibdeps gpg gzip tar` with `command -v` |
| Run the release-tooling suites | repo root | `make prov-test` |

No `apt-get` in this job. The runner image already provides `dpkg-dev` (so
`dpkg-shlibdeps`), `gnupg2`, `python3`, `gzip`, `tar` and `git`; only the Rust
toolchain version needed fixing (Gate A §4).

The prerequisite loop turns a missing tool into one clear failure before the
suites start, instead of a `command not found` in the middle of a case.

Notes on the suite itself, from reading it in this gate:

- `test-build-release.sh` reads `rustc --version` at start to pin its fixture
  repository. Run from the repository root, that is the rustup default
  (1.100.1 on the image), so the fixture pins 1.100.1 and the toy build uses it.
  The suite is self-consistent; it does not build the NEXUS crate.
- Each suite sets `user.email` / `user.name` inside its temporary repository, so
  a runner with no Git identity is fine.
- Every case works under `mktemp -d` and cleans up. No project artifact, no
  historical package and no tag of this repository is touched.

---

## 8. Local validation

| Check | Tool | Result |
|---|---|---|
| YAML parses | PyYAML 6.0.3 (`yaml.safe_load`) | PASS |
| `actionlint` | not installed on this host, not authorized to install | **not run** (see §1) |
| `yamllint` | not installed | not used |
| Structural checks | purpose-written Python checker over the parsed document | 43 checks, all PASS |
| Whitespace | `git diff --check` (tracked) and `git diff --no-index --check /dev/null .github/workflows/ci.yml` | no whitespace errors reported |

The structural checker verified, and printed PASS for, each of these:

| # | Check | Result |
|---|---|---|
| 1 | Exactly three jobs | `['lint', 'packaging', 'unit']` |
| 2 | Job ids are exactly `lint`, `unit`, `packaging` | PASS |
| 3 | `pull_request` limited to `branches: [main]` | PASS |
| 4 | `push` limited to `branches: [main]` | PASS |
| 5 | No other trigger (`tags`, `schedule`, `release`, `workflow_dispatch`) | PASS |
| 6 | Top-level `permissions` is exactly `{contents: read}` | PASS |
| 7 | No job-level `permissions` block | PASS (×3) |
| 8 | No job-level `environment` | PASS (×3) |
| 9 | Each job sets an integer `timeout-minutes` | PASS (×3: 30 / 30 / 20) |
| 10 | Each `runs-on` is exactly `ubuntu-26.04` | PASS (×3) |
| 11 | Every `uses:` ref is 40 lowercase hex characters | PASS (×3, same SHA) |
| 12 | Every other step is a `run:` step | PASS (×10) |
| 13 | YAML values contain no `secrets.` / `secrets[` | PASS |
| 14 | No `contents: write` | PASS |
| 15 | No `id-token` (no OIDC) | PASS |
| 16 | No `pull_request_target` | PASS |
| 17 | No `workflow_run` | PASS |
| 18 | No `gh release` | PASS |
| 19 | No `upload-artifact` | PASS |
| 20 | No `actions/cache` | PASS |
| 21 | No `environment:` key | PASS |
| 22 | No `deploy` step | PASS |

The trigger key is written unquoted as `on:`. PyYAML applies YAML 1.1 rules and
parses that key as the boolean `true`, so the checker accepts either spelling.
GitHub reads the file as YAML 1.2, where `on` is a plain string.

### 8.1 Underlying commands run locally

| Command | Directory | Exit | Result | Wall time |
|---|---|---|---|---|
| `make lint` | repo root | 0 | `fmt: SKIPPED (rustfmt is not installed)`, `clippy: SKIPPED (clippy is not installed)`, `lint: python and bash syntax OK` | < 2 s |
| `cargo test --locked` | `nexus` | 0 | 230 passed, 0 failed (159 + 8 + 27 + 8 + 5 + 15 + 8); two graphical binaries reported 0 tests | 7.15 s |
| `make prov-test` | repo root | 0 | 161 PASS, 1 SKIP (`non-English locale changelog`), final line `56 passed, 0 failed, 1 skipped` | 15.79 s |

The lint row is the honest limit of local validation: the two checks that matter
in that job did not run here, exactly as in D3, because the tools are absent.
Only the syntax half of `make lint` executed. The hosted job installs the
components and asserts them, so it cannot take this shortcut.

---

## 9. Test results and skips

| Suite | Expected (Gate A) | Observed locally | Match |
|---|---|---|---|
| Rust headless | 230 | 230 passed, 0 failed | yes |
| Provenance tool | 61 passed | included in 161 | — |
| Release entry point | 44 passed | included in 161 | — |
| Package builder | 56 passed, 1 skipped | `56 passed, 0 failed, 1 skipped` | yes |
| `make prov-test` total | 161 passed, 1 skipped | 161 PASS, 1 SKIP | yes |
| Formatting | must pass | **not executed locally** | unknown |
| Clippy `-D warnings` | must pass | **not executed locally** | unknown |

The one skip is the same locale skip D3 recorded. It is a skip, not a pass, and
the job treats the suite's exit code as authoritative.

---

## 10. Security review

| Contract item | Implementation | Evidence |
|---|---|---|
| Trigger on PR to `main` | `pull_request: branches: [main]` | structural check 3 |
| Trigger on push to `main` | `push: branches: [main]` | structural check 4 |
| No tag triggers | no `tags:` key anywhere | check 5 |
| Explicit `ubuntu-26.04` | three literal labels | check 10 |
| Read-only token | `permissions: contents: read` at top level, no job override | checks 6, 7 |
| No secrets | no `secrets` context; repository has 0 secrets | check 13 |
| No write permission | no `contents: write`, `packages`, `pull-requests`, `id-token` | checks 14, 15 |
| No environments | no `environment:` key | checks 8, 21 |
| No publication | no release/upload step; no `gh`; no artifact upload | checks 18, 19 |
| No `pull_request_target` | absent | check 16 |
| Untrusted code gets no elevation | fork PRs run `pull_request` only, with a read-only token and no secrets; no privileged trigger exists to reach | checks 4, 16, 6 |
| Actions pinned by full SHA | one action, 40-hex commit | check 11 |
| No mutable tags | no `@v6`, no `@main` | check 11 |
| Supply chain kept small | one action; toolchain installed with the image's own `rustup` | §6 |
| Cache poisoning | no cache at all | check 20 |
| Token left in the worktree | `persist-credentials: false` | §6 |

Residual risk, accepted and recorded: a pull request can edit `Makefile`, the
packaging scripts or the test sources and run them in these jobs. That is
inherent to CI on pull requests. It grants nothing the fork does not already
have, because the token is read-only and there is no secret.

Second residual risk: the apt packages come from the Ubuntu archive at run time.
A changed or unavailable package breaks the job, which is the correct failure
direction, but it means the job depends on the archive being reachable.

---

## 11. Behaviour that has not been verified

Everything in this section is untested. No claim is made that it works.

1. **No hosted run has happened.** Nothing was pushed; the workflow never
   executed on GitHub.
2. **Formatting and Clippy outcomes are unknown.** Neither tool exists on this
   host. The tree has not been linted since Phase 1.1, so the first hosted `lint`
   run may fail on pre-existing `cargo fmt` differences or Clippy warnings. That
   would be a real finding about the tree, not a fault in the workflow.
3. **`ubuntu-26.04` availability for this repository** is taken from the official
   runner-images README and the GitHub changelog (Gate A §4), not observed here.
4. **Apt package availability at run time** (`libgtk-4-dev`, `libadwaita-1-dev`,
   `libwebkitgtk-6.0-dev`, `libsqlite3-dev`, `libx11-dev`, `pkg-config`) is taken
   from the Noble archive check plus the image manifest; the 26.04 versions were
   not installed here.
5. **The 1.93.1 download through rustup** on a runner is assumed to work; it is
   the pinned channel of `nexus/rust-toolchain.toml`.
6. **Job durations** are estimates from Gate A: lint ~6–10 min, unit ~8–12 min,
   packaging ~4–6 min. None was measured on a hosted runner.
7. **`actionlint` was not run**, so a workflow-schema error that PyYAML and the
   structural checker cannot see would only appear on the first push.
8. **`make check` is not used**, deliberately: its harness crate needs `gtk4`
   `v4_18`, which Noble lacks, and this slice targets 26.04 only. The `framework`
   job from Gate A is out of scope here.

Two structural limitations of this slice, not defects:

- The triggers are `main`-only, while the work is on `feat/phase-1-foundation`.
  The first execution will come from a pull request into `main`.
- `main` is unprotected and has no required checks, so these jobs do not block a
  merge until a repository setting is changed, which is not authorized here.

---

## 12. Changed and untracked files

Tracked files modified: **none**. Staged: **none**. HEAD is still
`118a622bbe939a6285ffb388e59e764b59f0a126`.

```text
$ git status --short
?? .github/
?? nexus/research/phase-2b.4/M11_2_GATE_D2_2_FINAL_PRETAG_REPORT.md
?? nexus/research/phase-2b.4/M11_2_GATE_D3_RELEASE_BUILD_REPORT.md
?? nexus/research/phase-2b.4/M11_3_GATE_A_CI_ARCHITECTURE_AUDIT.md
```

Created by this gate:

```text
.github/workflows/ci.yml
nexus/research/phase-2b.4/M11_3_GATE_B_CI_IMPLEMENTATION_REPORT.md   (this file)
```

Pre-existing untracked files, untouched:

```text
nexus/research/phase-2b.4/M11_2_GATE_D2_2_FINAL_PRETAG_REPORT.md
nexus/research/phase-2b.4/M11_2_GATE_D3_RELEASE_BUILD_REPORT.md
nexus/research/phase-2b.4/M11_3_GATE_A_CI_ARCHITECTURE_AUDIT.md
```

The exact diff is the new file, 155 lines, SHA-256
`4a3b30730e5d34039d0aad9aea3e0585434a453e3c30479979d1f47da0df0de5`. To view it:

```text
git diff --no-index /dev/null .github/workflows/ci.yml
```

---

## 13. What the next gate would need

1. The owner's review of this file, then a commit and a push of a branch, then a
   pull request into `main` — the only way this workflow can first run.
2. The first run's log, to settle items 2 and 7 in §11.
3. Only after that: the `webkit-graphical` job (Gate A slice A2) or branch
   protection. Neither is part of this gate.

---

**Stopped.** One workflow file and one report were created. Nothing was
committed, staged, pushed, tagged or executed on GitHub. No repository setting
was changed.
