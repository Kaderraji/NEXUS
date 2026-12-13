# M11.1 — Public Repository and Release Baseline: Execution Report

**Milestone:** M11.1 (public repository and release baseline)
**Date:** 2026-12-13
**Gate:** **READY FOR OWNER AUTHORIZATION** (Gate A complete; no commit, tag, push or visibility change was made)
**Report scope:** five deliverables named in the milestone were reduced to this execution report and `M11_1_PUBLICATION_READINESS.md`. The requested name `M11_1_EXECUTION_REPORT.md` was already used by the historical signing report, so the owner chose the `PUBLIC_REPOSITORY` prefix.
**Repository:** `/home/derka/Documents/Proj/light` (git worktree; `nexus/` is a subdirectory, not a separate repository)
**Remote:** `origin` = `https://github.com/Kaderraji/NEXUS.git` (fetch and push)

> **What this phase did.** It established the facts needed to publish safely. It
> did not commit, stage, tag, push, change visibility, rebuild, sign or modify any
> package. Every proposed change below is a plan that waits for the owner.

---

## 1. Initial Git state

Measured at the start of Gate A, before any validation command ran. The
reported baseline was `feat/phase-1-foundation`, `263a7e8`, 0 staged, 25 modified,
0 tags. The measured state matches it exactly.

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged files | 0 |
| Modified tracked files | 25 |
| Untracked files (`-uall`) | 828 |
| — of which under root `target/` (test output) | 745 |
| — of which project files | 83 |
| Ignored entries | `.freebuff/`, `AGENTS.md`, `docs/MEMORY.md`, `freebuff-chat-2026-12-13T10-14-25.163Z.md`, `nexus/research/phase-0.5/target/`, `nexus/target/` |
| Tags | none (`git tag -l` empty) |
| `git describe --tags` | fails: `No names found, cannot describe anything` |

Local `feat/phase-1-foundation` is **17 commits ahead** of `origin/main`
(`0c1e0e0`); `origin/main` is an ancestor of HEAD and has no commits the local
branch lacks. Only `refs/heads/main` exists on the remote.

Diff statistics of the 25 modified tracked files: **10,776 insertions, 944
deletions**. The 83 untracked project files are 20 `audit/`, 3 `nexus/data/`,
4 `nexus/packaging/`, 53 `nexus/research/phase-2b.4/`, and 3 `nexus/src/`.

Preservation rules were honoured: no `reset`, `clean`, `checkout --`, `restore`,
`stash`, `rebase`, force-push or history rewrite was run. The root-level `audit/`
directory was not modified. No user work was discarded.

---

## 2. Repository identity findings

The M11.0 audit reported that `https://github.com/Kaderraji/NEXUS` returned 404.
This phase resolves that.

| Probe | Result |
|---|---|
| `https://github.com/Kaderraji/NEXUS` (anonymous) | **404** |
| `https://github.com/Kaderraji/NEXUS/releases` (anonymous) | **404** |
| `https://api.github.com/repos/Kaderraji/NEXUS` (anonymous) | **404** |
| `https://github.com/Kaderraji` (profile, anonymous) | **200** |
| `gh api repos/Kaderraji/NEXUS` (authenticated as `Kaderraji`) | **200** |

Authenticated result:

```
full_name        Kaderraji/NEXUS
private          true
fork             false
default_branch   main
created_at       2026-12-09T20:34:39Z
pushed_at        2026-12-09T20:36:45Z
size             128 KiB
has_issues       true
```

**Finding.** The repository **exists and is intact**. It is **private**, which is
why anonymous requests return 404. The owner account `Kaderraji` is authenticated
and has access. The URL used by the package `Homepage`, by the AppStream
`<url type="homepage">`, and by the git remote is **correct**; it is not renamed
or transferred.

Authentication note: `gh` was authenticated in `/home/derka`, but this agent's
`HOME` was `/home/derka/freebuff3`, so the first probe reported "not logged in".
The authenticated probes used `HOME=/home/derka`. No token, credential-helper
content or key was printed.

Remote identity matches the intended destination. Publishing therefore requires
only a **visibility change** from private to public; no URL correction is needed.

---

## 3. Public-content and secret-review findings

Both tracked files and untracked, non-ignored files were scanned. The scan used
`grep` (not `rg`, which is absent on this host and had silently no results in the
first pass). Patterns: private-key headers, GitHub tokens (`ghp_`, `gho_`,
`github_pat_`), AWS access-key IDs, `sk-` keys, Slack tokens, Google API keys.

| Category | Files | Result |
|---|---|---|
| Private key material (`BEGIN … PRIVATE KEY`) | 0 | none found |
| API tokens / cloud keys | 0 | none found |
| `.env`, `*.pem`, `*.key`, `*.p12`, `*.pfx`, `id_rsa*`, `id_ed25519*`, `*.keystore`, `*.asc`, `*.gpg` | 0 | none present in the project tree |
| Database or profile files inside the project tree | 0 | — |

**No credential or private key was found.** The scan is a filter, not proof of
safety; each finding below was checked by reading the file.

Personal-information findings (not secrets, owner decision):

1. **Username path in source.** `nexus/src/chromium/process.rs:594` is a test
   string literal `--user-data-dir=/home/derka/.config/google-chrome`. It uses the
   real local username inside a unit test that simulates an ordinary Chrome
   process. It is not a credential. It is the only such path in `nexus/src/`.
2. **Username path in historical, tracked research.** Several already-tracked
   reports in `nexus/research/phase-0`, `phase-1.1`, `phase-2b.2`, `phase-2b.3`
   and `phase-2b.4` contain `/home/derka/...` paths describing the measured host.
   These are historical evidence. The username `derka` and the account name
   `Kaderraji` are already public through the GitHub profile.
3. **Maintainer email.** `nexus/packaging/README.md` contains
   `kaderraji9@gmail.com`, the maintainer address also fixed in the package
   control file. Publishing it invites unsolicited mail; it is required for a
   Debian-style package, so the owner decides whether the source README keeps it.
4. **`audit/` material.** The root `audit/` directory (20 files, 204 KiB,
   untracked) is an internal third-party-style audit. It contains `/home/derka`
   paths and internal findings. It is **not proposed for the public tree** and
   was not modified.

Machine-specific test output under root `target/test-tmp/` (745 files, ~30 MiB)
holds headless-Chrome test profiles (`SingletonCookie`, `Network Persistent
State`, `TransportSecurity`, `ukm_db`). These are test artifacts, not the user's
real browser profile, but they must never be committed. Root `target/` is
currently **not ignored** (see §5).

**Conclusion.** No unresolved secret exposure exists. The remaining items are
information-disclosure choices for the owner, not blockers.

---

## 4. File-by-file change classification

### 4.1 Modified tracked files (25)

All 25 belong to Phase 2B.4. None is unrelated or unclear.

| Path | Category | Public? | Separate commit? | Notes |
|---|---|---|---|---|
| `nexus/Cargo.toml` | Build/compat (packaging) | yes | yes (with runtime) | Lowers GTK/libadwaita feature floors to `v4_14`/`v1_5` for Ubuntu 24.04 (M10.1). Config only. |
| `nexus/src/application.rs` | Required 2B.4 runtime | yes | runtime | — |
| `nexus/src/chromium/mod.rs` | Required 2B.4 runtime | yes | runtime | Largest change. |
| `nexus/src/chromium/process.rs` | Required 2B.4 runtime | yes | runtime | Contains the test literal in §3 item 1. |
| `nexus/src/config/settings.rs` | Required 2B.4 runtime | yes | runtime | — |
| `nexus/src/core/app_registry.rs` | Required 2B.4 runtime | yes | runtime | Atomic commit-plan API. |
| `nexus/src/core/mod.rs` | Required 2B.4 runtime | yes | runtime | Module wiring. |
| `nexus/src/core/window_manager.rs` | Required 2B.4 runtime | yes | runtime | — |
| `nexus/src/database/connection.rs` | Required 2B.4 runtime | yes | runtime | — |
| `nexus/src/database/migrations.rs` | Required 2B.4 runtime | yes | runtime | Schema change. |
| `nexus/src/database/mod.rs` | Required 2B.4 runtime | yes | runtime | — |
| `nexus/src/database/repositories.rs` | Required 2B.4 runtime | yes | runtime | — |
| `nexus/src/error.rs` | Required 2B.4 runtime | yes | runtime | New error variants. |
| `nexus/src/ui/app_window.rs` | Required 2B.4 runtime | yes | runtime | — |
| `nexus/src/ui/dialogs.rs` | Required 2B.4 runtime | yes | runtime | — |
| `nexus/src/webkit.rs` | Required 2B.4 runtime | yes | runtime | — |
| `nexus/tests/chromium_graphical.rs` | Tests | yes | tests | Graphical, skipped headless. |
| `nexus/tests/database_tests.rs` | Tests | yes | tests | — |
| `nexus/tests/registry_tests.rs` | Tests | yes | tests | — |
| `nexus/tests/webkit_graphical.rs` | Tests | yes | tests | Graphical, skipped headless. |
| `docs/STATUS.md` | Documentation | yes | docs | Status update to 2026-12-12 / Phase 2B.4. |
| `nexus/docs/ARCHITECTURE.md` | Documentation | yes | docs | — |
| `nexus/docs/DATABASE.md` | Documentation | yes | docs | — |
| `nexus/docs/LIFECYCLE.md` | Documentation | yes | docs | — |
| `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md` | Research evidence | yes | research | — |

### 4.2 Untracked project files (83)

| Group | Count | Category | Public? | Notes |
|---|---|---|---|---|
| `audit/` | 20 | Internal audit material | **no** | Excluded. Keep untracked; consider ignore rule (§5). |
| `nexus/data/desktop/*` (2) and `nexus/data/icons/.../*.svg` (1) | 3 | Packaging metadata | yes | Desktop entry, AppStream metainfo, icon. Validated in §9. |
| `nexus/packaging/README.md`, `build-deb.sh`, `release/nexus-release`, `release/test-nexus-release.sh` | 4 | Packaging / release tooling | yes | Release tool and its 66-case suite (M11.1/1.1). |
| `nexus/src/chromium/owner.rs`, `nexus/src/core/coordinator.rs`, `nexus/src/core/instance_lock.rs` | 3 | Required 2B.4 runtime (new files) | yes | Referenced by the modified modules; must be committed with them. |
| `nexus/research/phase-2b.4/M*.md` | 53 | Research evidence | yes by default | Historical milestone reports M0–M11.1.1. Preserve. |
| root `target/test-tmp/**` | 745 | Generated test output | **no** | Must be ignored, never committed. |

No file is classified as "unrelated work" or "unclear ownership". The 53 research
reports are evidence, not build output; they should be published unless the owner
objects.

---

## 5. Git hygiene assessment

Current `.gitignore` (tracked) ignores `nexus/target/`,
`nexus/research/phase-0.5/target/`, `__pycache__/`, `*.pyc`, `freebuff-chat-*.md`,
`AGENTS.md` and `docs/MEMORY.md`.

Gap: **root `target/` is not ignored.** `git check-ignore` confirms it. It holds
745 untracked test-output files (~30 MiB) that make `git status` noisy and must
never be published.

Minimal proposed change (one line), not applied here:

```gitignore
# Test scratch output produced by the runtime test suites (never commit)
target/
```

Effects:

- Ignores root `target/test-tmp/**` and any root `target/` build output. It does
  **not** affect `nexus/target/` (already ignored) or source, tests, docs,
  packaging or research.
- Adding an ignore rule does **not** untrack files that are already tracked;
  nothing in root `target/` is tracked, so no tracked file changes.

Optional, owner decision: add `/audit/` to keep internal audit material out of
the public tree by construction. This does not delete the directory and does not
change any tracked file. Recommended only if the owner wants a hard guard.

---

## 6. Proposed atomic commit sequence

Order matters only where stated. Each commit must leave `cargo check --locked`
and the suites green. Do not commit the worktree as one change. Commit messages
follow the repository's existing style (`feat:`, `test:`, `docs:`, `chore:`).

**Commit 1 — Phase 2B.4 runtime**
- Files: the 15 modified `nexus/src/**` files + 3 new `nexus/src/` files
  (`chromium/owner.rs`, `core/coordinator.rs`, `core/instance_lock.rs`) +
  `nexus/Cargo.toml`.
- Why together: the new modules are imported by the modified modules; the crate
  does not compile with part of the set. `Cargo.toml` carries the feature-floor
  change required to build this source on Ubuntu 24.04.
- Depends on: nothing.
- Pre-commit checks: `cargo check --locked`, `cargo build --locked`.
- Concern: none.

**Commit 2 — Runtime test coverage**
- Files: `nexus/tests/chromium_graphical.rs`, `database_tests.rs`,
  `registry_tests.rs`, `webkit_graphical.rs`.
- Why together: tests that exercise commit 1.
- Depends on: commit 1.
- Pre-commit checks: `cargo test --locked` (headless; graphical suites skip
  without a display).
- Concern: graphical suites are not executed headless; this is recorded, not
  hidden.

**Commit 3 — Packaging and distribution metadata**
- Files: `nexus/packaging/README.md`, `build-deb.sh`,
  `release/nexus-release`, `release/test-nexus-release.sh`,
  `nexus/data/desktop/*` (2), `nexus/data/icons/hicolor/scalable/apps/*.svg`.
- Why together: the release tool, its test suite and the desktop/AppStream/icon
  metadata that `build-deb.sh` installs.
- Depends on: commit 1 (the tool packages the runtime).
- Pre-commit checks: `bash -n` on both scripts; `appstreamcli validate --no-net`;
  `desktop-file-validate`.
- Concern: none. No package is built here.

**Commit 4 — Documentation**
- Files: `docs/STATUS.md`, `nexus/docs/ARCHITECTURE.md`,
  `nexus/docs/DATABASE.md`, `nexus/docs/LIFECYCLE.md`.
- Depends on: commits 1–2 (describes them).
- Pre-commit checks: review only.
- Concern: none.

**Commit 5 — Research evidence**
- Files: `nexus/research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md` and the 53
  untracked `M*.md` reports, plus this report and
  `M11_1_PUBLICATION_READINESS.md`.
- Depends on: commits 1–4 (reports reference them).
- Pre-commit checks: review only.
- Concern: confirm the owner accepts the `/home/derka` and maintainer-email
  disclosures in historical reports (§3).

**Commit 6 — Repository hygiene**
- Files: `.gitignore` (+ optional `/audit/` line).
- Why last: the ignore rule only matters once other work is committed; it is
  independent of the source.
- Pre-commit checks: `git status --porcelain` shows root `target/` no longer
  listed.
- Concern: requires owner approval of the ignore change.

After commit 6, the goal is `git status --porcelain` empty (excluding the ignored
`audit/` if the owner keeps it out and does not want it ignored, in which case it
must be removed from the worktree by the owner or accepted as untracked).

---

## 7. Package/source relationship

Candidate: `nexus/target/deb/nexus-desktop_0.1.0-4_amd64.deb`, SHA-256
`92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214`.

`M10_9_EXECUTION_REPORT.md` §2 records four source hashes for that build. All
four **match the current working tree exactly**:

| File | M10.9 recorded | Current | Match |
|---|---|---|---|
| `nexus/src/core/coordinator.rs` | `51fddef7…d4cc43` | `51fddef7…d4cc43` | yes |
| `nexus/src/webkit.rs` | `4f03c3d3…54663a` | `4f03c3d3…54663a` | yes |
| `nexus/src/ui/app_window.rs` | `953c1b14…3e8c5c` | `953c1b14…3e8c5c` | yes |
| `nexus/tests/webkit_graphical.rs` | `861f3146…d9e3bf` | `861f3146…d9e3bf` | yes |

Supporting evidence: every runtime source file under `nexus/src` and
`nexus/tests` has an mtime **before** the `0.1.0-4` artifact
(`2026-12-13 11:52`); the newest source mtime is `2026-12-13 09:09`. No runtime
source changed after packaging. The M11.1 signing work added only
`nexus/packaging/release/` and research reports, which are not runtime source.

Limit: only four source files carry recorded hashes. The complete tree match is
inferred from those four hashes plus the mtime ordering, not from a full per-file
record and not from a reproducible-build experiment. A rebuild was not performed
(it is not allowed in Gate A). `nexus/target/release/nexus` on disk is **not** the
packaged binary; §7 of `M11_0_RELEASE_ENGINEERING_AUDIT.md` shows its hash
differs, and it was rebuilt during this phase's validation anyway.

---

## 8. Version recommendation

**Recommendation: Option B — retain `0.1.0-4`**, conditional on the owner's
acceptance of §3 disclosures and on publishing the exact reviewed tree.

Reasoning:

- The four recorded source hashes match, and no runtime source postdates the
  package, so the package can be associated with an annotated tag on the reviewed
  commit without changing runtime source.
- The extra M11 tooling in the tagged commit does not affect the package bytes,
  because the package is built from the runtime binary only.
- Option A (`0.1.0-5`) becomes necessary **if** the owner chooses to change
  runtime source before publishing — for example to replace the `/home/derka`
  test literal in `process.rs`. That edit would make the tagged tree differ from
  the packaged source, so a rebuild would then be required.

If the owner wants the tag to certify a fully reproduced binary, prefer Option A
and treat the `0.1.0-4` artifact as superseded. Do not create or move a tag in
this phase.

---

## 9. Validation results

All checks were non-destructive. None built, signed or modified a `.deb`.

| Check | Command | Result |
|---|---|---|
| Locked dependency resolution | `cargo check --locked` (in `nexus/`) | **exit 0** |
| Locked release build | `cargo build --release --locked` | **exit 0**, 2m30s |
| Locked test suite | `cargo test --locked` | **exit 0**; unit/integration suites pass; 37 WebKit graphical tests skipped (no display) |
| Full gate | `make check` | **exit 0** |
| AppStream | `appstreamcli validate --no-net nexus/data/desktop/io.github.kaderraji.Nexus.metainfo.xml` | **exit 0** ("Validation was successful", one pedantic note) |
| Desktop entry | `desktop-file-validate nexus/data/desktop/io.github.kaderraji.Nexus.desktop` | **exit 0** (no output) |

Unavailable tools, recorded honestly:

- `rustfmt` and `cargo-clippy` are **not installed**. `make check` printed
  `fmt: SKIPPED` and `clippy: SKIPPED`. No formatting or lint result is claimed.
- Graphical suites (`chromium_graphical`, `webkit_graphical`) were **not run**;
  they require a display and were skipped by the suites themselves. No graphical
  test result is claimed.
- No system package was installed to obtain any tool.

The release binary was rebuilt by the build/check commands. That is expected and
does not touch `nexus/target/deb/*.deb`.

---

## 10. Artifact checksum preservation

All four historical `.deb` files are unchanged after every command in this phase:

| Artifact | SHA-256 (start = end) |
|---|---|
| `nexus/target/deb/nexus-desktop_0.1.0-1_amd64.deb` | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` |
| `nexus/target/deb/nexus-desktop_0.1.0-2_amd64.deb` | `c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc` |
| `nexus/target/deb/nexus-desktop_0.1.0-3_amd64.deb` | `aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062` |
| `nexus/target/deb/nexus-desktop_0.1.0-4_amd64.deb` | `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214` |

`dpkg-deb -f` of `0.1.0-4` reports `Package: nexus-desktop`,
`Version: 0.1.0-4`, `Architecture: amd64`.

Final git state equals the start state: HEAD `263a7e8`, 0 staged, 25 modified
tracked, 86 porcelain entries (the original 84 plus the two new reports), 0 tags.
No package was rebuilt, signed or published.

---

## 11. Unresolved risks and blockers

1. **No authenticated second reviewer.** This phase was executed on one host by
   the owner's agent. Independent review of every public file remains outstanding.
2. **Partial source-hash coverage.** Only four files have recorded hashes; full
   reproducibility is not proven (§7). A lockfile-locked rebuild comparison would
   close this in a later milestone.
3. **Disclosure choices.** The `/home/derka` test literal, the username paths in
   historical reports, and the maintainer email are the owner's decisions (§3).
4. **`audit/` exposure.** It is not proposed for the public tree. If the owner
   later commits it, it leaks internal findings and local paths.
5. **Root `target/` not ignored** until the proposed `.gitignore` line is applied.
6. **Repository is private.** Publication is a visibility change that the owner
   must perform or authorize; anonymous HTTP checks return 404 until then.

No blocker prevents progression. All are owner decisions or later-milestone work.

---

## 12. Exact operations requiring owner authorization

Gate B consists of these specific operations. None was performed.

1. **Approve the commit sequence in §6** (six commits, exact file lists).
2. **Authorize `git add` and `git commit`** for those files on
   `feat/phase-1-foundation` (or approve committing to `main`).
3. **Decide the `/home/derka` literal** in `process.rs`: leave it (Option B) or
   sanitize it (forces Option A, rebuild `0.1.0-5`).
4. **Decide the maintainer email** in `packaging/README.md`: keep or remove.
5. **Decide whether `audit/` is public, ignored, or removed from the worktree.**
6. **Approve the `.gitignore` change** adding `target/` (and optionally `/audit/`).
7. **Choose Option A or Option B** for the public version (§8).
8. **Authorize creating one annotated tag** pointing at the exact reviewed
   release commit; never move an existing tag (none exists yet).
9. **Authorize the push** of the branch/tag and the **visibility change** to
   public.
10. **Authorize confirmation checks** after publication: repository and
    `/releases` return HTTP 200, `git status --porcelain` empty,
    `git describe --tags` names the tag, tagged source matches M10.9 §2 hashes,
    `appstreamcli` and `desktop-file-validate` still exit 0.

This report stops at Gate A. The full M11.1 PASS is **not** claimed; it requires
the authorized commit, clean tree, tag and public-repository checks above.
