# M11.1 — Publication Readiness

**Milestone:** M11.1 (public repository and release baseline)
**Date:** 2026-12-13
**Companion:** `M11_1_PUBLIC_REPOSITORY_EXECUTION_REPORT.md` (Gate A evidence)
**Gate:** **READY FOR OWNER AUTHORIZATION**

This document answers the seven readiness questions directly. It does not
repeat the execution evidence; see the companion report for measurements.

---

## 1. Is the repository positively identified?

**Yes.** `Kaderraji/NEXUS` exists, is **private**, and is accessible to the
authenticated owner account `Kaderraji`. Anonymous requests return 404 because the
repository is private, not because it is missing. The `origin` remote, the package
`Homepage`, and the AppStream `url-homepage` all use the same correct URL:

`https://github.com/Kaderraji/NEXUS`

No URL correction and no repository creation is needed. Publication requires only
a visibility change from private to public.

## 2. Has the proposed public tree been reviewed?

**Yes, at file level.** All 25 modified tracked files and all 83 untracked
project files were classified (companion report §4). Every file in the proposed
tree is Phase 2B.4 runtime, runtime tests, packaging/release tooling,
desktop/AppStream metadata, documentation, or research evidence. No file is
unrelated or of unclear ownership. The 745 files under root `target/test-tmp/` are
generated test output and are **excluded** from the proposal.

## 3. Do unresolved secrets or sensitive files remain?

**No secrets.** No credential, token or private key was found in the tracked or
untracked project files. No `.env`, key file, database or private GPG material is
present in the project tree.

Sensitive-but-not-secret items that are the **owner's choice**:

- A test literal `--user-data-dir=/home/derka/.config/google-chrome` in
  `nexus/src/chromium/process.rs`.
- `/home/derka/...` paths in already-tracked historical research reports.
- The maintainer email `kaderraji9@gmail.com` in `nexus/packaging/README.md`.

The `audit/` directory is internal material and is **not** in the proposed public
tree.

## 4. Can the source be traced to the existing release candidate?

**Yes, with a stated limit.** The candidate is
`nexus-desktop_0.1.0-4_amd64.deb`, SHA-256
`92a4b9ee…a354214`. All four source hashes recorded in `M10_9_EXECUTION_REPORT.md`
§2 match the current working tree exactly, and no runtime source file postdates
the artifact. Limit: only four files carry recorded hashes, and no reproducible
rebuild was performed in this phase. Traceability rests on those four hashes plus
mtime ordering.

## 5. Is the repository ready for public visibility?

**Ready, after the owner authorizes Gate B operations.** The tree is understood
and free of secrets. Two preparatory actions are recommended before publication:

1. Add `target/` to `.gitignore` so test output cannot be committed.
2. Apply the agreed commit sequence so `git status --porcelain` becomes empty.

Until then, the worktree is dirty and the repository is private.

## 6. Is a new package version required?

**Not necessarily.** Under **Option B** the existing `0.1.0-4` can be tagged
against the reviewed source without rebuilding, because the recorded source
hashes match. A new version `0.1.0-5` is required only under **Option A**, which
applies if the owner chooses to edit runtime source before publishing — for
example, to sanitize the `/home/derka` test literal.

Recommendation: **Option B (retain `0.1.0-4`)**, unless the owner wants a fully
reproduced binary or chooses to change runtime source.

## 7. Precise owner decisions still needed

1. Approve the six-commit sequence and the exact file lists.
2. Authorize `git add` / `git commit` (branch or `main`).
3. Decide the `/home/derka` literal in `process.rs`: keep (Option B) or sanitize
   (Option A).
4. Decide whether to keep the maintainer email in the public README.
5. Decide the fate of `audit/`: public, ignored, or removed.
6. Approve adding `target/` (and optionally `/audit/`) to `.gitignore`.
7. Choose Option A (`0.1.0-5`) or Option B (`0.1.0-4`).
8. Authorize one annotated tag on the reviewed release commit.
9. Authorize the push and the visibility change to public.
10. Authorize the post-publication confirmation checks (HTTP 200 on the repository
    and `/releases`, empty `git status --porcelain`, `git describe --tags` names
    the tag, tagged source matches the M10.9 hashes, validators still exit 0).

---

## Verdict

**READY FOR OWNER AUTHORIZATION.**

The repository is identified, the proposed public tree is reviewed, no unresolved
secret exists, the commit boundaries are justified, and package/source
traceability is understood. The full M11.1 PASS is **not** claimed: it depends on
the authorized commit, clean tree, tag, and the public HTTP checks, which are Gate
B work.
