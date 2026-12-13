# NEXUS M11.1 — Publication Final Report

**Milestone:** M11.1 (public repository and release baseline)
**Date:** 2026-12-13
**Gate:** **M11.1 COMPLETE — public access verified anonymously**
**Repository:** `https://github.com/Kaderraji/NEXUS` (now public)
**Local checkout:** `/home/derka/Documents/Proj/light`

> **What happened.** The owner authorized six operations. All six succeeded: the
> seventh documentation commit, the annotated tag `v0.1.0-4` on `d3ec8b9`, the
> fast-forward push to `main`, the tag push, the visibility change, and anonymous
> verification. No GitHub Release was created. No package was rebuilt, signed,
> uploaded or modified.

---

## 1. Initial preflight state

Checked before any change; all preconditions passed.

| Check | Result |
|---|---|
| Repository identity | `Kaderraji/NEXUS`, remote `https://github.com/Kaderraji/NEXUS.git` |
| Branch | `feat/phase-1-foundation` |
| HEAD | `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` |
| Six commits present in order | yes, from `7af9703` to `d3ec8b9` |
| Remote `main` | `0c1e0e07b9472cba869a251eba7a71a7f1499594` |
| Fast-forward | yes; `origin/main` an ancestor, 23 commits ahead, 0 behind |
| Unexpected local/remote commits | none |
| Tag `v0.1.0-4` local / remote | absent / absent |
| Untracked files | only `M11_1_GATE_B_EXECUTION_REPORT.md` |
| Staged / unstaged | 0 / 0 |
| `target/` and `/audit/` | ignored, untracked |
| Four `.deb` hashes | match the recorded values |
| Release tool hash | `adbedfc11786490932a310aa7956c9b2181801adbd9ea2c7a357626cf60ef6c3` |
| Historical report hashes | unchanged |
| Four M10.9 source hashes | match the reviewed source |
| Visibility | private |

## 2. Seventh commit

Staged only the Gate B report, reviewed the staged diff (one file, 333
insertions), and committed.

| Item | Value |
|---|---|
| SHA | `19200f9a08982259ec824f7b99ace28c066a413a` |
| Message | `docs(research): record M11.1 Gate B execution` |
| Files | `nexus/research/phase-2b.4/M11_1_GATE_B_EXECUTION_REPORT.md` (1 file, added) |
| Runtime source changed | no |
| Release artifacts changed | no |
| Earlier commits amended | no |

The tag target stayed at `d3ec8b9`; the report commit is the child of the release
commit.

## 3. Final clean-tree evidence

After the seventh commit and before the tag:

```
$ git status --porcelain
(empty)
$ git diff HEAD --
(empty)
```

Seven reviewed commits are present:

```
263a7e8 docs(research): audit the lifecycle and record the M0 checkpoint plan
7af9703 feat(runtime): complete the Phase 2B.4 runtime
a9220c5 test(runtime): cover the Phase 2B.4 lifecycle and persistence
4235316 chore(packaging): add the Debian build and release tooling
1e78fcd docs: record the Phase 2B.4 state and contracts
cdea37d docs(research): record the M0-M11.1 milestone evidence
d3ec8b9 chore: ignore test output and internal audit material
19200f9 docs(research): record M11.1 Gate B execution
```

`d3ec8b9` is an ancestor of HEAD and is the release-source commit.

## 4. Release tag

| Item | Value |
|---|---|
| Name | `v0.1.0-4` |
| Type | annotated (`git cat-file -t` = `tag`) |
| Tag object | `316e2bfda5649213e7f5fb8acc3fb4181c1c9f99` |
| Target commit | `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` |
| Peeled `^{}` | `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` |
| Signed | no (not authorized) |
| Existing tag overwritten | no (none existed) |
| Tagger | `Derkafirst <126201599+Kaderraji@users.noreply.github.com>` |

Annotation:

```
NEXUS 0.1.0-4 - release candidate source baseline

Package: nexus-desktop_0.1.0-4_amd64.deb

SHA-256: 92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214

Source:  d3ec8b9ede75de99d5b8c69424f50cde223a57b6
```

`git describe --tags` now reports `v0.1.0-4-1-g19200f9`.

## 5. Remote branch push

Remote was rechecked immediately before the push: `0c1e0e0`. The push used an
explicit refspec and ordinary fast-forward behavior:

```
$ git push origin feat/phase-1-foundation:refs/heads/main
   0c1e0e0..19200f9  feat/phase-1-foundation -> main
```

Result: remote `main` = `19200f9a08982259ec824f7b99ace28c066a413a`. No force, no
mirror, no other branch, no local-only ref. The full reviewed history (31
commits: 8 old + 23) is now on `main`.

## 6. Remote tag push

```
$ git push origin refs/tags/v0.1.0-4
 * [new tag]         v0.1.0-4 -> v0.1.0-4
```

Anonymous `git ls-remote` now reports:

```
19200f9a08982259ec824f7b99ace28c066a413a  HEAD
19200f9a08982259ec824f7b99ace28c066a413a  refs/heads/main
316e2bfda5649213e7f5fb8acc3fb4181c1c9f99  refs/tags/v0.1.0-4
d3ec8b9ede75de99d5b8c69424f50cde223a57b6  refs/tags/v0.1.0-4^{}
```

Only `refs/heads/main` and the tag exist on the remote. `refs/original/*` and
`refs/t3/*` were not pushed.

## 7. Visibility change

The first attempt used
`gh repo edit Kaderraji/NEXUS --visibility public --accept-visibility-change-consequences`.
This `gh` version does not accept that flag; it printed its help text and the
repository stayed private. No push was repeated.

The change was then made through the GitHub REST API:

```
$ gh api -X PATCH repos/Kaderraji/NEXUS -f visibility=public
{"default_branch":"main","full_name":"Kaderraji/NEXUS","private":false,"visibility":"public"}
```

No credential or token was printed.

## 8. Anonymous HTTP verification

All checks ran without authentication.

| Check | Result |
|---|---|
| `https://github.com/Kaderraji/NEXUS` | **200** |
| Page title | "GitHub - Kaderraji/NEXUS: Native Linux web-app manager: Phase 0/0.5 feasibility research, WebKitGTK 6 vs Chromium measurements, and a benchmark harness." |
| `/tree/main` | **200** |
| `/releases` | **200** |
| `/releases/tag/v0.1.0-4` | **200** |
| API repo | `private=false`, `visibility=public`, `default_branch=main`, `fork=false`, `archived=false` |
| Tag ref via API | `refs/tags/v0.1.0-4`, type `tag`, object `316e2bf…` |
| Tag object via API | `v0.1.0-4` → commit `d3ec8b9ede75de99d5b8c69424f50cde223a57b6` |
| Default branch | `main` |
| Public refs | `main` and `v0.1.0-4` only |
| Root tree on `main` | `.gitignore`, `Makefile`, `docs`, `nexus` |
| `contents/audit` | **404** (absent) |
| `contents/target` | **404** (absent) |
| `contents/audit?ref=d3ec8b9` | **404** (absent in the tagged tree) |
| `contents/target?ref=d3ec8b9` | **404** (absent in the tagged tree) |

No GitHub Release was created. No asset was uploaded.

## 9. Final package hashes

Unchanged through the whole operation:

| Artifact | SHA-256 |
|---|---|
| `nexus-desktop_0.1.0-1_amd64.deb` | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` |
| `nexus-desktop_0.1.0-2_amd64.deb` | `c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc` |
| `nexus-desktop_0.1.0-3_amd64.deb` | `aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062` |
| `nexus-desktop_0.1.0-4_amd64.deb` | `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214` |

The release tool and the historical reports also keep their hashes:
`nexus-release` `adbedfc11786490932a310aa7956c9b2181801adbd9ea2c7a357626cf60ef6c3`,
`M10_9_EXECUTION_REPORT.md` `879a9a8a2aee2de73eef78fec6d8e6955287088754bd46ca3a8ba6c238f7f3db`,
`M11_1_EXECUTION_REPORT.md` `5278cde5c3edd29c0d1c9a231d0c4c495f208a6bfebce258e4376d0c7e2759f9`.

## 10. Final Git state

Local:

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `19200f9a08982259ec824f7b99ace28c066a413a` |
| Staged / modified | 0 / 0 |
| Tags | `v0.1.0-4` |
| Local refs | 12 (3 branches, 3 `refs/original`, 4 `refs/t3`, 2 remote-tracking) |
| Ignored | `target/`, `audit/`, `nexus/target/`, `AGENTS.md`, `docs/MEMORY.md`, `.freebuff/`, chat exports |

Remote:

| Item | Value |
|---|---|
| `main` | `19200f9a08982259ec824f7b99ace28c066a413a` |
| Tags | `v0.1.0-4` → `d3ec8b9` (tag object `316e2bf`) |
| Other refs | none |
| Visibility | public |
| Default branch | `main` |
| Releases | 0 |

## 11. Deviations and remaining limitations

1. **Visibility command changed.** The documented `gh repo edit` flag was
   rejected by the installed `gh` version. I used `gh api -X PATCH` with the same
   authorized effect (private → public). The repository stayed private until that
   call succeeded, so no window existed with public content and wrong state.
2. **Repository description is out of date.** The GitHub About text still says
   "Phase 0/0.5 feasibility research…". The public tree now contains the full
   Phase 2B.4 runtime and release tooling. Editing the description was not
   authorized; the owner may update it later.
3. **This report is not committed.** It did not exist before the tag and push,
   and committing it now would put the local branch one commit ahead of the
   remote and need another push, which was not authorized. It stays untracked.
   `git status --porcelain` therefore shows this one file, not an empty list.
4. **Four hashes, not full reproducibility.** The package association rests on
   four recorded source hashes plus unchanged file content and modification
   times. No reproducible-build comparison was done, and the package was not
   rebuilt, signed or uploaded.
5. **No GitHub Release.** Deliberate: not authorized. `v0.1.0-4` exists as a tag
   only, with no assets.
6. **Graphical tests were not run** (no display): 37 WebKit and 27 Chromium
   graphical tests were skipped. `rustfmt` and `clippy` were not installed.
7. **Local-only refs and reflogs remain on this host.** They were never pushed.
   Do not use `git push --mirror` later.

---

**M11.1 result:** public repository `Kaderraji/NEXUS` with a clean 31-commit
`main`, the annotated tag `v0.1.0-4` on the release-source commit `d3ec8b9`, and
verified anonymous access. The package `0.1.0-4` is unchanged and not published.
