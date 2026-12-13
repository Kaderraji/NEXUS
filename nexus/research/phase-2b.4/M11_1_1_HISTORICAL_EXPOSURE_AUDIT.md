# NEXUS M11.1.1 — Historical Git Exposure Audit

**Date:** 2026-12-13
**Mode:** read-only. No worktree, index, ref, object or history change was made.
**Scope:** every blob reachable from every local ref, plus refs that a publication push could expose.
**Verdict:** **CONDITIONAL**

---

## 1. Initial Git state

Checked at the start, in `/home/derka/Documents/Proj/light`.

| Item | Value |
|---|---|
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Current branch | `feat/phase-1-foundation` |
| Tracked modifications | 25 |
| Staged changes | 0 |
| `git status --porcelain` lines | 88 |
| Tags | 0 |
| Stashes | 0 |
| Notes | 0 |
| Shallow or partial clone | no (`--is-shallow-repository` = false) |
| Local refs | 12 |
| Remote | `https://github.com/Kaderraji/NEXUS.git` (no credentials in the URL) |
| Remote refs (GitHub API) | `refs/heads/main` only |
| Repository visibility | private, default branch `main`, 0 releases |

The reported state from the earlier M11.1 report is confirmed: 25 modified tracked files, 0 staged, no tags, branch 17 commits ahead of `origin/main`.

## 2. Complete ref inventory

Local refs, from `git for-each-ref`:

| Ref | Commit | Type |
|---|---|---|
| `refs/heads/main` | `0c1e0e07b9472cba869a251eba7a71a7f1499594` | branch (= `origin/main`) |
| `refs/heads/feat/phase-1-foundation` | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` | branch (HEAD) |
| `refs/heads/docs/agent-guidelines` | `2da9496f60d93501fa5c95251c30d5e9d7ebc940` | branch (ancestor of `main`) |
| `refs/remotes/origin/main` | `0c1e0e07b9472cba869a251eba7a71a7f1499594` | remote-tracking |
| `refs/remotes/origin/HEAD` | `0c1e0e07b9472cba869a251eba7a71a7f1499594` | symbolic |
| `refs/original/refs/heads/main` | `9787e719586e681a24e5e87b77e52f4800b3f404` | backup ref from a past history rewrite |
| `refs/original/refs/heads/docs/agent-guidelines` | `b12db051af26a7452c7568acd345dcf4c66c0319` | backup ref from a past history rewrite |
| `refs/original/refs/remotes/origin/main` | `9787e719586e681a24e5e87b77e52f4800b3f404` | backup ref from a past history rewrite |
| `refs/t3/orchestration-v2/checkpoints/ZTI5…/ordinal/1` | `4bcff0966be836bc88a5ea6f4e036209ac194c55` | tool checkpoint |
| `refs/t3/orchestration-v2/checkpoints/ZTI5…/ordinal/2` | `963d6029e74ee2320d7943e816641b3a00b9221c` | tool checkpoint |
| `refs/t3/orchestration-v2/checkpoints/ZTI5…/ordinal/3` | `d8434096ec244da5bff95745fc658085fedf5bcd` | tool checkpoint |
| `refs/t3/orchestration-v2/checkpoints/ZTI5…/ordinal/4` | `e8b1c68aa6292bf208c173813526dc4bcffa00e5` | tool checkpoint |

No tags exist. No `refs/notes`, no `refs/pull`, no other namespaces.

**What becomes public.** A visibility change alone publishes only what the server has: `refs/heads/main` and its 8 commits. Pushing the release branch adds 17 commits, for 25 commits in total. `refs/original/*` and `refs/t3/*` are local only. They are not pushed by `git push origin <branch>` or by `git push --all` (branches only). They **would** be pushed by `git push --mirror`, so that command must not be used.

## 3. Commit ranges and counts

| Range | Commits |
|---|---|
| `origin/main` | 8 |
| `origin/main..feat/phase-1-foundation` | 17 |
| Union of both (proposed public history) | 25 |
| All refs (`git rev-list --all`) | 37 |
| Reflog-only, unreachable from every ref | 8 |
| `git rev-list --all` object store | 1296 loose objects, 6.99 MiB |

The 17-commit branch range changes 77 files: 74 added, 3 modified (`.gitignore`, `Makefile`, `docs/STATUS.md`), 0 deleted, 0 renamed, 0 binary (every `--numstat` entry has both counts numeric).

Deleted files in the full history: `AGENTS.md` and `docs/MEMORY.md`, removed by `0c1e0e0` on the current chain and by `9787e71` on the older chain. No other path was ever deleted. No file was ever renamed.

## 4. Historical blob coverage and method

Method, all read-only:

- `git rev-list --all` → 37 commits; `git log --all --name-only` → 1013 distinct historical paths.
- `git grep -I -n -E <pattern> <all commits>` for secret patterns, home paths, emails, IPs, connection strings, tokens.
- `git ls-tree -r` on every ref tip and on the 4 checkpoint commits to list historical file versions.
- `git cat-file blob` for the Chromium/WebKit databases in the checkpoint trees, then SQLite inspection of table row counts in `/tmp` (not in the repository).

Coverage:

- every commit of all 12 refs, including the two rewritten chains;
- all added, modified and deleted historical versions, not only tip files;
- the branch range, which is all text;
- binary blobs in the checkpoint trees: Chromium `Cookies`, `Login Data`, `Web Data`, `Account Web Data`, `History`, `Local State`, `Preferences`, WebKit `cookies.sqlite`, `*.db`/`-wal` files and `.binarypb` files.

The SQLite check found **zero rows** in `cookies`, `logins`, `autofill`, `autofill_profiles` and `urls` in every inspected database. The other rows are schema `meta` rows only. The checkpoint trees hold test-run browser state, not user browsing data.

## 5. Secret scanner availability

`gitleaks`, `trufflehog`, `detect-secrets`, `git-secrets` and `ripgrep` are **not installed**. No scanner was installed, per the read-only rule. This is a recorded limitation, not a skipped step.

Alternatives used: `git grep` over all 37 commits with these patterns, plus a manual review of every match and of every binary database named above.

Patterns with zero matches: AWS `AKIA…`, GitHub `ghp_/gho_/ghs_/ghr_/github_pat_`, Slack `xox…`, OpenAI `sk-…`, Stripe `sk_live_…`, Google `AIza…`, SendGrid `SG.…`, GitLab `glpat-…`, npm and PyPI tokens, `-----BEGIN … PRIVATE KEY`, SSH public-key bodies, JWTs, `Authorization: Basic/Bearer`, `password|secret|api_key|token = "…"`, `postgres|mysql|mongodb|redis://` with credentials, `https://user:pass@`, and Facebook token prefixes.

Matches that need a decision: 343 text files contain a 40+ character base64-like run. Every hit is a `Cargo.lock` checksum or a SHA-256 in the research evidence. None is a credential. The maintainer email address does **not** appear in any historical blob; it exists only in the untracked `nexus/packaging/README.md`.

## 6. Confirmed and probable findings

**Confirmed credentials or private keys: none.**

| # | Finding | Reachable from a public ref? | In current tree? | Class |
|---|---|---|---|---|
| 1 | `AGENTS.md` (local agent operating instructions) exists in the history of `main` and of the release branch, added by `b03b80c` and deleted by `0c1e0e0` | **yes** — `main` history (already on GitHub) and branch history | no (deleted, ignored) | probable: internal material |
| 2 | `docs/MEMORY.md` (internal project memory, contains `/home/derka/freebuff4/.cargo`) exists in the same history | **yes** — same commits | no (deleted, ignored) | probable: internal material + approved path |
| 3 | Full working-tree snapshots in `refs/t3/*`: 745 `target/` files, 20 `audit/` files, Chrome test profiles | no — local refs only, never pushed | no | bounded: only a `--mirror` push would expose it |
| 4 | Pre-rewrite chain in `refs/original/*` (same trees as the current chain, invalid author email) | no | no | bounded: local only |
| 5 | Reflog-only commits with identity `derka <derka@localhost>` | no | no | bounded: local only |

Findings 1 and 2 are the only items that change the public-history decision. They are not credentials, private keys or personal contact data. They are internal working documents that the owner deliberately untracked at the tip. Their content is process guidance, tooling notes and measurement decisions. It contains no email address, no secret, and one approved `/home/derka` path.

## 7. Approved disclosure findings

| Item | Where in history | Status |
|---|---|---|
| `/home/derka/...` paths | research reports in `origin/main` (phase-0, phase-0.5) and branch (phase-1.1, 2b.2, 2b.3, 2b.4), `nexus/src/chromium/mod.rs`, `nexus/src/chromium/process.rs`, `nexus/tests/chromium_tests.rs` | owner approved retaining |
| `/home/derka/freebuff4/.cargo` in `docs/MEMORY.md` | `b03b80c` … `0c1e0e0` (`main` and branch history) | same approved path category |
| Test literal `--user-data-dir=/home/derka/.config/google-chrome` (`process.rs`) | branch commits from `23b09de` onward | owner approved retaining |
| Maintainer email `kaderraji9@gmail.com` | **not in any historical blob**; only in the untracked `nexus/packaging/README.md` | not a history exposure |
| Tool names (`freebuff`, `t3`, `codebuff`) in reports and `.gitignore` | `main` and branch | disclosure of the AI-assisted workflow, not a security risk |

Note: `/home/derka` paths are already public in `origin/main` today, so a branch push adds no new category.

## 8. Commit metadata findings

| Identity | Commits | Where |
|---|---|---|
| `Derkafirst <126201599+Kaderraji@users.noreply.github.com>` | 25 | current chains (public) |
| `Derkafirst <126201599>` (invalid email, no domain) | 8 | `refs/original/*` (local only) |
| `derka <derka@localhost>` | 8 | reflog-only (local only) |
| `DeepAI Code <t3code@users.noreply.github.com>` | 4 | `refs/t3/*` (local only) |

Commit messages are conventional and contain no secrets, no URLs with credentials and no personal data. Messages name internal tooling only in the four checkpoint commits (`t3 checkpoint ref=…`), which are local only.

The public 25 commits carry only a GitHub noreply address. That address is already visible on `origin/main`. No GPG or SSH signature exists. Timestamps are UTC and consistent.

## 9. Root-level `audit/` history and exposure

- **Tracked now:** no. `git ls-files audit` returns 0 entries. The directory is untracked working-tree content.
- **Tracked ever:** yes, in three tool checkpoint commits — `963d602` (`audit/AUDIT_REPORT.md`), `d843409` and `e8b1c68` (all 20 files). Never in `main`, never in the release branch, never in `refs/original`.
- **On GitHub:** no. The API returns 404 for `contents/audit` and 422 ("No commit found") for the checkpoint SHAs, so the server holds neither the files nor those commits.
- **Content:** an internal audit of the project (verdict "READY WITH CONDITIONS", 7.4/10). It contains `/home/derka` paths, file:line references and process notes. It contains no credentials; it states that the repository has none.
- **Is the proposed ignore rule sufficient?** For the future, yes: `/audit/` in `.gitignore` stops a plain `git add`. It does **not** delete an already-tracked file and does **not** erase historical blobs. Here no file is tracked, so the rule is enough. The only way `audit/` can reach GitHub is an explicit `--mirror` push of `refs/t3/*`, which must not be used. `git gc` with reflog expiry would drop those local commits; that is optional, not required.

## 10. Public-history decision

**CONDITIONAL.**

Reason: no credential, private key, personal contact data or user browsing data was found in any reachable blob. The only open item is bounded: `AGENTS.md` and `docs/MEMORY.md` remain readable in the history of `main` and of the release branch, although they are deleted and ignored in the current tree. The owner must choose one of these options before publication:

1. **Accept the disclosure** and publish without a history rewrite. The files are internal process notes with no secrets. This is the smallest action.
2. **Remove them from history** with a deliberate rewrite (`git filter-repo` or an equivalent), then force-push. This changes all commit IDs of `main`, needs a new tag and a new source check, and is out of scope for this read-only audit. Do not start it without a separate decision.

The same choice applies to the `docs/MEMORY.md` `/home/derka/freebuff4/.cargo` line; the owner already approved that path category.

Two conditions also apply to any future push:

- push the branch by name or by `HEAD`; never use `git push --mirror`;
- do not add `refs/t3/*` or `refs/original/*` to the remote.

## 11. Remaining limitations

- No dedicated secret scanner was available. The pattern set is broad but not equal to an entropy-based scanner.
- Binary blobs were handled by listing and by SQLite row inspection of the browser databases. Other binaries (caches, `.binarypb`, `-wal`, journals) were not decoded; their names and sizes show Chrome/WebKit test cache, not credential stores.
- GitHub keeps unreachable objects for a period after a force-push. The API returned 422 for the pre-rewrite and checkpoint commits, which shows they are not reachable; it cannot prove that no copy exists in a server-side quarantine.
- Reflog and `refs/original` content is local. It cannot leak through a normal branch push, only through a mirror push or a full `.git` archive.
- This audit does not cover the four `.deb` files or the untracked working tree; the earlier M11.1 report did and found no secrets there.

## 12. Final Git state and proof of no modification

The audit ran only read-only commands: `status`, `log`, `rev-list`, `ls-tree`, `cat-file`, `grep`, `diff`, `for-each-ref`, `fsck`, `tag`, `notes`, `stash`, `symbolic-ref`, and authenticated read-only `gh api` calls (repo metadata, refs, releases, commit lookups, contents).

Temporary SQLite copies were written to `/tmp/nexus_audit_probe/` only. Nothing was written inside the repository except this report file.

State after the audit:

| Item | Before | After |
|---|---|---|
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` | unchanged |
| Branch | `feat/phase-1-foundation` | unchanged |
| Staged changes | 0 | 0 |
| Modified tracked files | 25 | 25 |
| Tags | 0 | 0 |
| Commits created | — | 0 |
| Pushes | — | 0 |
| Visibility | private | private |
| Local refs | 12 | 12 |
| Artifact `0.1.0-1` | `e29d5d25…5f1a28a` | unchanged |
| Artifact `0.1.0-2` | `c615180c…ca64b1cc` | unchanged |
| Artifact `0.1.0-3` | `aed13743…b6f2062` | unchanged |
| Artifact `0.1.0-4` | `92a4b9ee…a354214` | unchanged |

The only change is the addition of this untracked report. Gate B has not been started.
