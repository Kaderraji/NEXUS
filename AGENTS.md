# AGENTS.md — NEXUS

## 1. Project

NEXUS is a planned native Linux desktop app that hosts independent web apps —
install by URL, one window each, isolated storage — in a GTK4 + libadwaita
shell, defaulting to WebKitGTK 6 with a Chrome/Brave fallback. **No production
application exists yet.** This repo holds the Phase 0 / 0.5 research record, a
disposable measurement harness, and its raw evidence. `nexus/research/**` *is*
the deliverable at this stage; do not scaffold the app without explicit
authorization.

Phase 0.5 verdict (`nexus/research/phase-0.5/ARCHITECTURE_DECISION.md`):
**REDESIGN**. WebKitGTK 6 measured 1.49× Chrome's PSS at 5 apps (+1.4 % / +29 % /
+49 % at 1 / 3 / 5), there is no suspend API, and memory is only reclaimed by
destroying the WebProcess (`terminate_web_process()`, −82 %, at the cost of a
full reload). Never restate the "lighter than browser PWAs" claim without new
measurement.

Stack: Rust 2021, rustc/cargo 1.93.1 (Ubuntu package — **no rustup**, do not add
one), `gtk4` 0.11 (`v4_18`), `webkit6` 0.6 (`gtk_v4_18`), `glib` 0.22,
`serde_json` 1; Python 3.14 and Bash scripts for measurement; Markdown reports.
System: Ubuntu 26.04, GTK 4.22.4, WebKitGTK 2.52.6, libadwaita 1.9.1 (installed;
the harness does not use it).

## 2. Commands

Run from the repo root. Nothing needs installing; GTK4/WebKitGTK dev packages
are already present. A **cold** build still downloads crates from crates.io
(several minutes on this host, and it prints nothing until it finishes);
`Cargo.lock` is committed, so dependency versions are pinned.

- **Full check: `make check`** — builds the harness with `--locked`, runs
  `cargo test`, then syntax-checks every Python and Bash script. `rustfmt` and
  `clippy` are **not installed**, so no Rust formatting/lint step exists; do not
  pretend otherwise. If you add a check, make it real and add the tool.
- Build: `make build` → `nexus/research/phase-0.5/target/release/nexus-bench-harness`
- Harness bench (windowed): `bash nexus/research/phase-0.5/scripts/run_harness_bench.sh <label> <url> [<url>...]`
- Browser bench (windowed): `bash nexus/research/phase-0.5/scripts/run_web_app_bench.sh chrome|brave <label> <url> [<url>...]`
- Ad-hoc sampling: `python3 nexus/research/phase-0.5/scripts/measure_tree.py --root <pid> --settle 20 --window 10 --samples 5 --json <out.json>`
- Tunables (env): `NEXUS_SETTLE` (25), `NEXUS_WINDOW` (10), `NEXUS_HOLD` (45).

Benchmarks need a live GUI session, open real windows, and cost ~1 GiB RAM per
run. Announce a full matrix before starting it, and leave no stray
`nexus-bench-harness`, `WebKitWebProcess`, or `--user-data-dir=/tmp/...`
processes behind.

## 3. Structure

```
nexus/research/phase-0/       audit + first benchmark (superseded where 0.5 re-measured)
nexus/research/phase-0.5/     12 reports — the authoritative record
  ARCHITECTURE_DECISION.md    the decision that governs current work
  harness/                    Rust crate (273 lines, single src/main.rs, Cargo.lock committed)
  scripts/                    measure_tree.py, pss_timeline.py, two bench drivers
  raw/                        61 unmodified measurement files (some are JSONL, not JSON)
  target/                     cargo output — generated, never edit or commit
```

## 4. Git rules

- Small, atomic commits: one logical change each. Docs-only, harness-only, and
  tooling-only changes do not share a commit.
- Conventional Commits (`type: summary`, e.g. `docs: add unload caveats`). This
  repo has no prior history to imitate.
- **No signature of any kind**: no `Co-authored-by`, no "Generated with", no
  agent attribution, no emoji footers.
- Work on a branch, never on `main`. Never force-push or rewrite history.
- Never commit secrets or `.env` files. There are none today; keep it that way.

## 5. Memory

- `docs/MEMORY.md` is the project's living memory. Read it at the start of every
  session.
- At session start, read `docs/MEMORY.md` and `docs/STATUS.md`, and verify
  STATUS.md against `git log`; if they disagree, tell me.
- At the end of every task, add durable items only: decisions and why, gotchas,
  conventions found, current status, next steps.
- Keep it concise: merge or delete stale entries instead of only appending.

## 6. Code quality

- Plan first and wait for approval on any change touching more than 3 files.
- Minimal diffs. No drive-by refactors, renames, or reformatting.
- Follow existing patterns (PSS sampling, one `NetworkSession` per app, 3
  repetitions) before inventing new ones.
- No new dependencies without asking. In particular, do not reintroduce Tokio,
  a second async runtime, or a web framework into the harness.
- Add or update tests with every behavior change. The harness currently has no
  tests; a lifecycle change needs one.
- Never claim "done" without running `make check` and reporting its real output.
- No swallowed errors, no dead or commented-out code, validate input at
  boundaries (CLI args in `harness/src/main.rs`).
- Don't guess APIs. Check the installed crate source under
  `$CARGO_HOME/registry/src/*/webkit6-0.6.1/src/auto/` — several plausible APIs
  do not exist (`release_memory()`, `WebContext::website_data_manager()`,
  `gtk::main()`, active-call detection).

## 7. Boundaries

Never touch: `nexus/research/phase-0.5/raw/**` (evidence is immutable — add new
files, never edit or delete), `phase-0.5/target/**` (generated), `Cargo.lock` by
hand (regenerate with cargo), or past reports (append a new dated document
instead of rewriting measured numbers). Never run the NEXUS app as production,
and never authenticate to the six target sites on the user's behalf.

Ask before: deleting any file, changing the harness's measurement methodology,
adding dependencies, installing system packages, or running anything privileged.
`sudo` has no TTY here — privileged steps must be handed to the user as text.

Operational gotchas: `cd dir && cmd &` backgrounds the whole compound, so later
commands run in the old directory; `cd` separately or set the tool's cwd. Track
Chromium processes by `--user-data-dir` in `/proc/*/cmdline`, never by parent
PID. Brave is not in `PATH` on this machine — use `/opt/brave.com/brave/brave`.

## 8. Definition of done

`make check` passes, the diff is minimal and scoped, `docs/MEMORY.md` and
`docs/STATUS.md` are updated, and the change is committed in small commits with
no signature.

## 9. Handoff

Before ending any task, or when I say "handoff":

- Run the full check and record the result.
- Rewrite `docs/STATUS.md` (don't append): done / in progress with exact
  stopping point / next steps / blockers.
- Add new decisions or gotchas to `docs/MEMORY.md`.
- Commit in small commits, no signature.
