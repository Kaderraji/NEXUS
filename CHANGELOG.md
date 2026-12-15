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
  unsigned and remain unpublished. They were not built
  on the oldest supported distribution (Ubuntu 24.04) and should be superseded
  by a Noble build before any release decision. Nothing was uploaded.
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
- Hosted runs verified the job, including run `49506076958` and the final audit
  run `49543152648` on commit `aa8bd79`. Local commits after `aa8bd79` in this
  remediation have not been pushed or run in hosted CI yet.

## Known limits

- No independent review, no merge authorization and no release authorization.
- Packages are unsigned; no repository, upload or update mechanism exists.
- Native Wayland Chromium attribution and GNOME Shell integration are untested.
- The WebKit runtime is not a memory saver; no suspension feature exists.
