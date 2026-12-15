# NEXUS release notes

**No public release exists.** No package has been published or uploaded. There
is no APT repository and no signing key.

This file separates engineering milestones from a public release. A candidate
is an artifact built and tested locally; it is not a published release.

## Candidate status

- **`0.1.0-5` — local unsigned candidate, not published.** Built in release
  mode from tagged clean source, tag `v0.1.0-5` (peeled commit `118a622`), on
  Ubuntu 26.04. Its provenance record reports `source-clean: yes` and
  `release-candidate: yes`. This is a release-mode candidate build, not a
  published release. The local artifacts live outside the repository, are
  unsigned and remain unpublished. They were not built or installed on the
  oldest supported distribution (Ubuntu 24.04) and should be superseded by a
  Noble build before any release decision. CI run `49649990734` tested branch
  commit `072b6081`, not `0.1.0-5` or `118a622`; it did not test this
  candidate. The tag remains local and unpushed. Nothing was signed or
  uploaded.
- **`0.1.0-4` — historical release candidate, not published.** Tagged
  `v0.1.0-4` (annotated tag `316e2bf`, peeled commit `d3ec8b9`). Built and
  tested on Ubuntu 24.04 (Noble) and checked on Ubuntu 26.04. It is kept as a
  historical candidate and is not a public release.

## Engineering milestones

### Publication remediation (2026-12-15)

- `make prov-test` now also runs the 66-case signed-manifest verifier suite
  (`test-nexus-release.sh`), using disposable test keys only. CI's packaging and
  Noble compatibility jobs call the same aggregate target.
- CI now runs the optional Brave discovery test with `--nocapture`, so a host
  without Brave prints an explicit skip line instead of hiding it. Chrome
  discovery stays required.
- Added the root README, MIT license and these release notes. The packaging
  README now marks the `0.1.0-4` install command as historical and states that
  `0.1.0-5` is a local unsigned candidate, not a published package.
- Corrected the provenance format document: path-remap fields legitimately
  record the local compiler prefix maps used at build time. The record and its
  hashes are unchanged, and the verifier passes.
- Updated `docs/STATUS.md` and `docs/MEMORY.md` through this work.
- Documentation synchronization (M11.4F.14A, 2026-12-15) corrected the status
  and release notes to record the pushed branch head `072b6081` and hosted CI
  run `49649990734`. No artifact was signed, built or published, and no
  release authorization was granted.

### Release tooling and provenance (M11.2, 2026-12-13 to 2026-12-14)

- Added the release entry point, provenance writer/verifier and package
  builder safety rules: required version matching `Cargo.toml`, atomic output,
  deterministic timestamps, clean-source requirements, annotated-tag
  requirements and payload verification.
- Two test-mode builds from the same commit in different directories produced
  byte-identical executable and `.deb` files on one host.

### Hosted CI and Ubuntu 24.04 compatibility (M11.3, M11.4A, M11.4B)

- Added hosted CI jobs `lint`, `unit` and `packaging` with pinned actions,
  read-only permissions and no secrets or artifact upload.
- Added the `noble-compatibility` job: it builds on Ubuntu 24.04, packages a
  disposable `0.1.0-ci` package, installs it and verifies clean startup and
  shutdown under Xvfb and openbox.
- Enabled formatting and Clippy checks in CI with Rust 1.93.1.
- PR #1 remains open and unmerged. Branch protection requires `lint`, `unit`,
  `packaging` and `noble-compatibility` with strict up-to-date checks.
  Independent review has not been done.

### WebKit graphical CI (M11.4F, 2026-12-14 to 2026-12-15)

- Added the `graphical-webkit` CI job. It runs 37 WebKit graphical tests under
  Xvfb with no window manager or session bus, and requires 37 started tests and
  the exact `37 test(s) passed` summary.
- Hosted runs verified the job, including run `49506076958` and the final
  audit run `49543152648` on commit `aa8bd79`.
- Run `49649990734` (2026-12-15) passed all five jobs on commit
  `072b6081d9a1203f7e7ce143cde3f6873bf70bdd`, the current head of PR #1. The
  jobs were `lint`, `unit` (233 tests), `packaging` (provenance 61, release
  entry 44, package builder 55 passed + 2 skipped, release verifier 66),
  `noble-compatibility` and `graphical-webkit` (37/37). This run tested the
  current branch commit only; it did not test `v0.1.0-5`.
- In run `49649990734`, `noble-compatibility` on Ubuntu 24.04.5 built,
  verified and installed the disposable `0.1.0-ci` package, launched NEXUS,
  reached schema version 3 readiness, showed a visible window and shut down
  cleanly. `0.1.0-ci` is a CI test package, not a published release and not
  release candidate `0.1.0-5`. The run did not build or install `0.1.0-5` on
  Noble.

## Known limits

- No independent review, no merge authorization and no release authorization.
- Packages are unsigned; no repository, upload or update mechanism exists.
- Native Wayland Chromium attribution and GNOME Shell integration are untested.
- The WebKit runtime is not a memory saver; no suspension feature exists.
