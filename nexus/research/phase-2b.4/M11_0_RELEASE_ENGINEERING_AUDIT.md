# NEXUS M11.0 — Release Engineering and Distribution Feasibility Audit

Date: 2026-12-13
Phase: 2B.4 / M11.0
Gate: **PASS: RELEASE ENGINEERING DESIGN APPROVED** (with prerequisites; see §13)
Artifact under audit: `nexus-desktop_0.1.0-4_amd64.deb`
SHA-256: `92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214`

This phase is an audit and a proposal. Nothing was built, signed, published,
installed on the host, or pushed. No package, source, Git or repository state was
changed. No key or credential was created.

---

## 1. Initial project state

Recorded before any investigation.

| Item | Value |
|---|---|
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged changes | none |
| Modified tracked files | 25 |
| Untracked entries | 53 (includes `audit/`, `nexus/data/`, `nexus/packaging/`, phase reports) |
| `git status --porcelain` entries | 78 |
| `git diff \| sha256sum` at audit start | `26d7f61f918ce546978a2c8a1e595efbe0e26035357518bba522e47b6c59972c` |
| Tags | none |
| Remote | `origin https://github.com/Kaderraji/NEXUS.git` (fetch and push) |
| GitHub Actions workflows | **none** — no `.github/` directory at the repository root or under `nexus/`; no workflow file anywhere in the tree |
| Existing release documentation | `nexus/packaging/README.md`, `docs/STATUS.md`, the M10.x reports |

All Phase 2B.4 work from M0 to M10.10 is uncommitted, as the phase rules
required. The only committed history is up to `263a7e8`.

The root-level `audit/` directory was listed for context only and not read in
full. It was not modified, moved or staged.

### 1.1 Historical artifacts

Recalculated at audit start. All three match their recorded values and were not
overwritten, renamed or modified.

| Artifact | Size | SHA-256 (start = end) |
|---|---|---|
| `nexus/target/deb/nexus-desktop_0.1.0-1_amd64.deb` | 977,346 | `e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a` |
| `nexus/target/deb/nexus-desktop_0.1.0-2_amd64.deb` | 977,456 | `c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc` |
| `nexus/target/deb/nexus-desktop_0.1.0-3_amd64.deb` | 975,636 | `aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062` |

---

## 2. Verified release baseline

### 2.1 Candidate identity

| Field | Value | Source |
|---|---|---|
| Package | `nexus-desktop` | `dpkg-deb -f` |
| Version | `0.1.0-4` | `dpkg-deb -f` |
| Architecture | `amd64` | `dpkg-deb -f` |
| Maintainer | `Kader Raji <kaderraji9@gmail.com>` | `dpkg-deb -f` |
| Homepage | `https://github.com/Kaderraji/NEXUS` | `dpkg-deb -f` |
| Section / Priority | `web` / `optional` | `dpkg-deb -f` |
| Installed-Size | 2,760 KiB | `dpkg-deb -f` |
| Depends | `libadwaita-1-0 (>= 1.5~beta)`, `libc6 (>= 2.39)`, `libgcc-s1 (>= 4.2)`, `libglib2.0-0t64 (>= 2.54.0)`, `libgtk-4-1 (>= 4.0.0)`, `libsoup-3.0-0 (>= 3.0.3)`, `libsqlite3-0 (>= 3.44.0)`, `libwebkitgtk-6.0-4 (>= 2.41.4)` | `dpkg-deb -f` |
| Recommends | `x11-utils` | `dpkg-deb -f` |
| File size | 981,196 bytes | `ls -l` |
| SHA-256 | `92a4b9ee…a214` | `sha256sum` |

Archive members: `debian-binary`, `control.tar.zst`, `data.tar.zst`. The control
member holds only `./control` and `./md5sums` — **no** `preinst`, `postinst`,
`prerm`, `postrm`, `conffiles`, `triggers` or `shlibs`.

Payload (six files, all root:root, 0644 except the binary at 0755):

```
/usr/bin/nexus                                       2,756,832 bytes
/usr/share/applications/io.github.kaderraji.Nexus.desktop
/usr/share/metainfo/io.github.kaderraji.Nexus.metainfo.xml
/usr/share/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg
/usr/share/doc/nexus-desktop/copyright
/usr/share/doc/nexus-desktop/changelog.Debian.gz
```

### 2.2 What is verified by prior phases

| Claim | Evidence |
|---|---|
| Install on Ubuntu 24.04.5, dependencies resolved by APT, `dpkg --verify` clean | M10.9 |
| Install of the **same bytes** on Ubuntu 26.04.1, `apt-get check` and `dpkg -C` 0 | M10.10 |
| Desktop entry, icon, AppStream metadata valid; AppStream has no homepage warning because the URL is present | M10.5, M10.10 |
| Dashboard starts, database at schema 3, `integrity_check=ok` | M10.9, M10.10 |
| WebKit page load, direct download, failure and cancellation outcomes | M10.8–M10.10 |
| Chromium launch, window attribution, clean exit | M10.9, M10.10 |
| Upgrade `0.1.0-2 → 0.1.0-3` and `0.1.0-3 → 0.1.0-4` keep user files | M10.7, M10.9 |
| `remove`, `reinstall`, `purge` never touch `$HOME` data | M10.2, M10.7, M10.9 |
| 230 debug / 229 release headless tests, 10 WebKit graphical suites, 2 Chromium suites | M10.9, M10.10 |
| **Not** verified: GNOME Shell grid, icon in a real session, native Wayland, 22.04, arm64 | M10.3, M10.10 |

### 2.3 Source-to-artifact provenance as it stands today

| Item | Value |
|---|---|
| Packaged binary SHA-256 | `7d06db369d22e75dd2e95af17e755a19859ff0b5982ebbe02e12fb9f38dc39b2` |
| `src/webkit.rs` | `4f03c3d3357d2e3dc02e223c4ef1916e0cd1c98fc84a6d11efc237e96b54663a` |
| `src/core/coordinator.rs` | `51fddef71d6712d7c3a70cd3c18fb61af34e20c8c38935ddcf52292788d4cc43` |
| `src/ui/app_window.rs` | `953c1b1427320a601efb8e5307fdda6a3e33def13b0707e3161f2923b53e8c5c` |
| `Cargo.lock` | `6ca082a2fb5d4b666f1dcbdd6776d285810c1c9bd7755263df819448a249cb3b` |
| `packaging/build-deb.sh` | `9b26028fd8dac49d75e142858422ba410017fd64234bd5b16070b051159a5b75` |

The three source hashes match the values recorded in `M10_9_EXECUTION_REPORT.md`
§2, so the candidate still maps to the current working tree. The packaged binary
matches the recorded `7d06db36…`, so the artifact is the one M10.9 built.

**Provenance gap found during this audit:** the release binary now in the
working tree, `nexus/target/release/nexus`, is **not** the packaged binary. It is
2,753,672 bytes with SHA-256
`38330e7f44505ba46248373e716b64134a698db5f473361674f231c2fe866e5d`, and its
mtime (10:42) is later than the package build (10:10). It was rebuilt after
packaging, so it must never be used as evidence for the published artifact. No
other record of that later build exists. This is an audit finding, not a defect
in the `.deb`.

**Second provenance gap:** the binary package has no `Source:` field and no
`.buildinfo`. Its control member names only `nexus-desktop 0.1.0-4`. Nothing in
the artifact states the Git commit it came from. That link exists only in the
M10.9 report and in this audit.

---

## 3. Distribution model comparison

### Option A — direct GitHub Releases

| Topic | Assessment |
|---|---|
| Download and install | `wget`/browser, then `sudo apt install ./nexus-desktop_0.1.0-4_amd64.deb`. APT resolves the eight library dependencies. Works today; verified in M10.9/M10.10. |
| Release notes | Markdown body per release. No infrastructure. |
| SHA-256 publication | A `SHA256SUMS` asset, plus the digest GitHub computes automatically for every uploaded asset since June 2025. |
| Authenticity | Only what the project adds: a detached OpenPGP signature over `SHA256SUMS`. A plain `.deb` carries no publisher signature. |
| Provenance | GitHub's release attestation (automatic for an immutable release) plus the published build log and source tag. |
| Upgrade | Manual: download the new `.deb`, install over the old one. Verified to preserve data. |
| Update discovery | None. NEXUS has no update check (`src/` has no updater and `Cargo.toml` has no HTTP client), so the user must watch the Releases page. |
| Rollback | Install an older asset by hand. Not tested; see §7. |
| Maintenance | Near zero: one release per version, assets stay as long as the repository exists. |
| Risk of unsigned package | Real but bounded: the checksum and signature are the only authenticity signal, and only if the user verifies them. A user who skips verification trusts TLS and the GitHub account. |

### Option B — signed APT repository

| Topic | Assessment |
|---|---|
| Hosting | A static tree: `dists/<suite>/InRelease`, `dists/<suite>/main/binary-amd64/Packages{,.gz,.xz}`, `pool/main/n/nexus-desktop/*.deb`. Static hosting is enough; no server code. |
| Metadata | `Release` lists the `Packages` files with SHA-256; `InRelease` is that file signed inline; `Release.gpg` is the legacy detached form. `Packages` carries the SHA-256 of each `.deb`. |
| Package vs repository signing | The `.deb` itself is **not** signed. APT authenticates the index, and the index authenticates the package by hash. Signing the `.deb` separately is optional and is not what APT checks. |
| Key distribution | Public key installed under `/usr/share/keyrings` (if shipped by a package) or `/etc/apt/keyrings` (if the user adds it), referenced with `Signed-By:`. `apt-key` is deprecated since Ubuntu 22.04 (Ubuntu documentation). |
| Key rotation | The repository key must stay valid for the lifetime of the suite. Rotation means publishing a new key, re-signing, and getting users to update their keyring — either by hand or through a `nexus-archive-keyring` package. |
| Metadata generation | Needs a tool (`aptly`, `reprepro`, `apt-ftparchive` + `gpg`) and a repeatable script. None is in the project today. |
| 24.04 and 26.04 | Either one suite per release with a shared pool, or two suites. The single amd64 package already installs on both (verified), so one suite `stable` with both distro codenames in `Suite`/`Codename` semantics is enough at first. |
| Version ordering | Standard `dpkg` ordering (verified locally, §6). |
| Upgrade / downgrade | `apt upgrade` picks the newer version automatically. `apt install pkg=ver` downgrades, but `dpkg` does not check dependencies on a downgrade (dpkg(1) warning). |
| Availability and cost | Static hosting only. GitHub Pages is free but capped at a 1 GB site and a soft 100 GB/month bandwidth (GitHub docs). Each release adds about 1 MB, so size is not a problem for years. Pages gives no uptime guarantee. |
| Compromised signing key | Worst case: the attacker can serve any package to every configured user. Recovery needs a new key, a new keyring package, and a user-visible advisory. This is the main reason not to start here. |

### Option C — staged distribution

1. Manually downloaded GitHub Release packages, with a published checksum.
2. Signed artifact verification (detached OpenPGP signature over `SHA256SUMS`,
   immutable releases, documented verification) and release provenance.
3. A signed APT repository only when update frequency or user count makes manual
   upgrades a real problem.

Does this minimize early complexity without compromising security? **Yes, with
one condition.** A repository is a *delivery* mechanism; a signature is an
*authenticity* mechanism. Manual download with a verified signature is as
authentic as an APT repository, and simpler to operate correctly. The condition
is that step 2 must actually be implemented before the first public release. If
step 1 were published with checksums only, the project would be asking users to
trust the same HTTPS channel and GitHub account that an attacker would use.

The loss is update discovery and one-command upgrades. For a 0.1.0 desktop
application with no update checker, that loss is acceptable and honest.

**Comparison summary**

| Criterion | A (Releases only) | B (signed APT) | C (staged) |
|---|---|---|---|
| Security ceiling | Medium; depends on signing discipline | High | High from step 2 |
| Authenticity mechanism present at first release | No | Yes | Yes |
| Operational work before first release | Low | High (keyring, metadata, hosting) | Medium |
| Ongoing work | Very low | Medium (metadata, keyring, uptime) | Very low, then medium |
| Automatic upgrades | No | Yes | No, until step 3 |
| Recovery from key compromise | Re-sign a new release | Re-key the whole archive | Same as A, then B |
| Fit for this project now | Incomplete | Premature | **Best fit** |

---

## 4. Signing architecture

### 4.1 What each mechanism proves

| Mechanism | Proves | Does **not** prove |
|---|---|---|
| SHA-256 checksum (published) | The bytes you have equal the bytes the publisher listed | Who the publisher is; that the file is safe. If the listing is altered, the checksum is altered too |
| GitHub asset digest (automatic) | The asset bytes equal what GitHub received at upload and still stores | That the uploader was the real project; GitHub's own record is the trust anchor |
| OpenPGP detached signature over `SHA256SUMS` | The holder of the private key signed exactly that digest list | That the code is correct or safe; that the key is not stolen; that the signer is the person you think unless you checked the fingerprint |
| APT `InRelease` signature | The signed index is from the archive key, and the index's hashes cover the packages | Anything about a package installed from a `.deb` file by hand |
| Immutable release + release attestation | The tag and assets are unchanged since publication, and GitHub attests tag, commit and asset digests through OIDC | That the build was honest; only that the published bytes are GitHub's record |
| Reproducible build | An independent party can recreate the same bytes from the same source and environment | That the source is good; and only if the build environment is fully specified |

### 4.2 Proposed architecture

- **Transport:** GitHub Releases, with *release immutability* enabled before the
  first release. GitHub states that enabling it affects only future releases, and
  that immutable releases automatically get a signed release attestation
  (GitHub Docs, "Immutable releases"; Changelog, 2025-08-28).
- **Asset set per release:** the `.deb`, a `SHA256SUMS` file, and
  `SHA256SUMS.asc` (detached OpenPGP signature over `SHA256SUMS`). Optionally a
  build log and the provenance record from §6.
- **Key type:** one dedicated OpenPGP **release key** with a primary
  certification key kept offline and a signing subkey used for releases.
  Ed25519 is sufficient and small; RSA 4096 is the conservative alternative and
  is what Ubuntu's archive uses today (Ubuntu security documentation). Choose one
  and record it; do not mix.
- **Key storage:** generated and kept offline (encrypted removable medium or a
  hardware token). The passphrase is not stored with the key. The key is not in
  Git, not in the repository, and **not** in ordinary CI secrets for the first
  release. Signing is a human step on a separate machine.
- **Separation of duties:** the GitHub account credential must not be able to
  produce a valid signature. That is why the key is offline: compromising GitHub
  then yields an artifact that fails signature verification.
- **Public key distribution:** the fingerprint in the release notes and in
  `nexus/README.md`, the key file as a release asset **and** in the repository.
  Both paths must agree, and the fingerprint is the check that matters.
- **Rotation:** a signing subkey valid for about one year, renewed from the
  offline primary before it expires. The primary key is long-lived. Every
  rotation publishes the new fingerprint in the notes.
- **Revocation:** a revocation certificate is generated at key creation, stored
  offline separately from the key, and is the only allowed way to invalidate the
  key. The public key stays published after revocation.
- **Compromise recovery:** publish an advisory, revoke the key with the stored
  certificate, generate a new key on a clean machine, re-sign the *new* release
  only (never re-upload old assets), and tell users which versions are affected.
  An immutable release cannot be edited, so recovery is always a new version.
- **APT key (later):** a **separate** archive key for `InRelease`. It has a
  different lifetime and a different distribution path (a keyring package), so
  it must be revocable independently of the artifact key.
- **What is explicitly rejected for the first release:** signing keys in GitHub
  Actions secrets; a key that is valid for ten years; a checksum-only release.

### 4.3 Verification procedure (what the user runs)

```sh
# 1. Download the three assets from the release page.
sha256sum -c SHA256SUMS --ignore-missing          # bytes match the list
gpg --verify SHA256SUMS.asc SHA256SUMS            # list signed by the release key
gpg --fingerprint <RELEASE_KEY_FINGERPRINT>       # key is the published one
sudo apt install ./nexus-desktop_<version>_amd64.deb
dpkg --verify nexus-desktop                       # installed files match the manifest
sudo apt remove nexus-desktop                     # user data is kept
```

`dpkg --verify` compares installed files with the package's own `md5sums`. It
detects local corruption or tampering after install; it is **not**
authentication and it is not a substitute for the signature.

---

## 5. Threat model

Impact is ranked by what a user loses. Likelihood assumes a small project with
one maintainer, a public repository, and an offline release key.

| # | Threat | Impact | Likelihood | Mitigation |
|---|---|---|---|---|
| 1 | Compromised GitHub account | **High** — attacker can publish or replace artifacts and edit the repository | Medium | Passkey/2FA, hardware key, minimal sessions; immutable releases; offline signing key so a forged asset fails verification; protected branch and review before a release tag |
| 2 | Compromised build environment | **High** — the binary itself is malicious, signature still valid | Medium | Clean pinned container, build from a tagged commit, `--locked`, recorded toolchain and package versions, build log retained; independent rebuild check before a major release |
| 3 | Compromised signing key | **High** — attacker forges any release; worst case for trust | Low–Medium | Offline key, passphrase, expiry, revocation certificate stored separately, published fingerprint, hardware token when available; separate artifact and archive keys |
| 4 | Substituted release artifact | **High** — malware under the real name | Medium | Signature over `SHA256SUMS`; immutable assets; compare the digest shown by GitHub, the checksum file and the local file |
| 5 | Compromised APT repository (later) | **High** — every configured system is exposed | Medium | `InRelease` signature, HTTPS, separate archive key, key rotation, monitoring of the published index |
| 6 | Interrupted or corrupted download | Low–Medium — install failure, or a silently truncated asset if unverified | Medium | SHA-256 check before install, signature check, APT's own hash check; `dpkg-deb --info` sanity check |
| 7 | Wrong version published (prerelease as stable, or the wrong build) | Medium — users get behavior that was not tested, or a version that cannot be ordered correctly | Medium | Human approval step, version/tag consistency check, prerelease rule (`~`/`-rc` must be marked pre-release), install test on 24.04 and 26.04 before publication, immutable release (a mistake requires a new version, which is visible) |

Threats 1–4 are the ones that decide whether a release is trustworthy. 5 applies
only after the APT stage. 6 and 7 are process failures; they are cheap to
mitigate and expensive to discover late.

Not in scope for this threat model: a compromised user machine, a malicious
dependency maintainer (crates.io), and a compromised Ubuntu archive. The first is
outside the project's control; the second is partly covered by `Cargo.lock` and
threat 2; the third is inherited from the distribution and mitigated by APT.

---

## 6. Versioning proposal

### 6.1 Current model

- Upstream application version: `0.1.0` in `nexus/Cargo.toml`.
- Debian version: `0.1.0-4` — upstream `0.1.0`, Debian revision `4`.
- A Debian revision counts *packaging* changes of the same upstream source.
- The revision is passed to `packaging/build-deb.sh --version`; it is not derived
  from `Cargo.toml`. Nothing enforces the two matching today.

### 6.2 Ordering, measured on this host

`dpkg --compare-versions` (dpkg 1.23.7, apt 3.2.1):

| Comparison | Result |
|---|---|
| `0.1.0-4` vs `0.1.0-5` | `0.1.0-4 < 0.1.0-5` |
| `0.1.0-4` vs `0.1.1` | `0.1.0-4 < 0.1.1` |
| `0.1.0-4` vs `0.1.0-10` | `0.1.0-4 < 0.1.0-10` (numeric, not lexical) |
| `0.1.0-4` vs `0.1.0-4.1` | `0.1.0-4 < 0.1.0-4.1` |
| `0.1.0-4` vs `0.1.0-4ubuntu1` | `0.1.0-4 < 0.1.0-4ubuntu1` |
| `0.1.0-4` vs `0.1.0-4+nmu1` | `0.1.0-4 < 0.1.0-4+nmu1` |
| `0.1.0~rc1` vs `0.1.0` | `0.1.0~rc1 < 0.1.0` |
| `0.1.0-4` vs `1:0.1.0-1` | `0.1.0-4 < 1:0.1.0-1` (epoch wins) |

### 6.3 Rules

1. **Upstream version** (`X.Y.Z`) changes when the source changes: behavior,
   bug fixes, dependencies, UI. `Cargo.toml` is the single source of truth, and
   the packaging script must refuse a version that does not start with it.
2. **Debian revision** (`-N`) changes only for packaging-only changes: control
   fields, desktop/metainfo/icon content, dependency line, build script, or a
   rebuild of identical source. Reset to `-1` when the upstream version changes.
3. **Rebuild, no source change:** `0.1.0-4 → 0.1.0-5`. Never reuse `-4`.
4. **Security fix:** new upstream patch version, `0.1.1-1`. Do not ship a
   behavior fix as a revision-only bump, because the upstream version would then
   lie about the source.
5. **Prerelease:** `0.2.0~rc1-1` sorts *before* `0.2.0-1`, so a prerelease can
   never be selected over the final release. The GitHub release must also be
   flagged as a pre-release; the two markers must agree.
6. **Epoch:** only to repair an ordering mistake that cannot otherwise be fixed
   (`1:0.1.1-1`). It is permanent and every future version must carry it. Avoid.
7. **Backports and series-specific builds:** prefer one binary built on the
   lowest supported series. If a per-series rebuild is unavoidable, use
   `+noble1` / `+resolute1`, which sort *after* the plain version, and keep each
   series in its own APT suite. Do not use `~` for a backport of a *newer* source,
   because it would sort before the release it is based on.
8. **Never publish two different files under one version.** With immutable
   releases this is enforced by the host; without it, it is a policy.

### 6.4 Concrete examples for this project

| Situation | Version |
|---|---|
| Next packaging-only fix (metadata, dependency line) | `0.1.0-5` |
| First behavior fix | `0.1.1-1` |
| First public release, if the current candidate is accepted | `0.1.0-4` **only if** the source at the release tag is exactly the source built for it. Otherwise rebuild as `0.1.0-5` |
| Release candidate for a future 0.2.0 | `0.2.0~rc1-1`, marked pre-release |
| Security fix on 0.1.x while 0.2.x is current | `0.1.1-1` (or `0.1.0-5` if packaging-only) |

Semantic versioning is not promised while the major version is 0. The policy
above is about *ordering* and honesty of the source, not about API stability.

---

## 7. Build provenance and reproducibility

### 7.1 What the current artifact records

| Evidence | Present? |
|---|---|
| Exact source revision | **No** in the artifact; only in `M10_9_EXECUTION_REPORT.md` and this audit |
| Clean working tree at build time | Not enforced and not recorded; the tree is in fact dirty (78 entries) |
| Toolchain version | Recorded in the report (`rustc`/`cargo` 1.93.1), not in the artifact |
| System dependency versions | Recorded in the report (GTK 4.14.5, libadwaita 1.5.0, Noble 24.04.5), not in the artifact |
| Build log | Not retained as a release asset |
| Binary hash | Recorded (`7d06db36…`), not published |
| Package hash | Recorded (`92a4b9ee…`), not published |
| Source package / `.buildinfo` | **None** — no `debian/` source package exists |

### 7.2 Reproducibility: assessed, not claimed

Byte-identical reproducibility was **not** measured in this phase. Three
observed properties of the current build make it unlikely without changes:

1. The packaged binary embeds absolute build paths from the build container:
   `strings` shows 0 occurrences of `/home/`, but many of
   `/root/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/…` (chrono, gio,
   glib and others). A different build user or container path changes the bytes.
2. `packaging/build-deb.sh` writes `date -u -R` into the changelog, so the
   changelog content depends on build time.
3. The staging tree inherits build-time mtimes, which `dpkg-deb` stores in the
   data tar. No `SOURCE_DATE_EPOCH` is set anywhere in the script.

For context, Rust programs are often reproducible when the toolchain is matched
and paths are normalized (reproducible-builds.org, "Rust"); the general
requirement is a fully specified environment, and Debian records it in
`.buildinfo` files (reproducible-builds.org, "Formal definition"). None of that
mechanism exists here.

**Feasibility:** *documented provenance* is achievable now with low effort.
*Byte-identical reproducibility* is plausible for the Rust binary with path
trimming and a fixed `SOURCE_DATE_EPOCH`, but the `.deb` wrapper (mtimes,
compression, build user) adds work, and it can only be claimed after two
independent rebuilds produce the same SHA-256. That experiment is a candidate
milestone (§ `M11_0_IMPLEMENTATION_ROADMAP.md`), not a claim.

### 7.3 Minimum acceptable release evidence

For the first public release, attach or record:

1. Git tag and commit SHA, with a clean tree at the tagged commit.
2. Build environment: Ubuntu 24.04.5 image digest, `rustc`/`cargo` versions,
   GTK/libadwaita/WebKitGTK versions, the exact `build-deb.sh` invocation.
3. `cargo build --release --locked` log and the resulting binary SHA-256.
4. Package SHA-256 and size; `dpkg-deb -I` and `dpkg-deb -c` output.
5. Test summary: headless counts, WebKit/Chromium graphical runs, and the
   install test on 24.04 and 26.04 with the exact artifact.
6. `SHA256SUMS` and its detached signature.
7. `Cargo.lock` and the packaging script hashes.

An SBOM is not required at this size. `Cargo.lock` plus the `Depends` line
already lists the build-time and run-time inputs; a generated SBOM would add a
maintenance step without a consumer. Revisit if a distributor or a user asks.

---

## 8. Upgrade, rollback and user-data policy

### 8.1 Verified behavior

- **APT upgrade:** `apt` selects the higher version; user data is under
  `$XDG_DATA_HOME/nexus` and is not package content, so it is untouched.
  Measured across `0.1.0-2 → 0.1.0-3` and `0.1.0-3 → 0.1.0-4`.
- **Manual `.deb` upgrade:** `apt install ./newer.deb` behaves the same way;
  `dpkg -i` works but does not resolve new dependencies (M10.2 used APT).
- **Remove vs purge:** both delete only package files. M10.2, M10.7 and M10.9
  verified that `~/.local/share/nexus` survives removal, reinstall and purge.
- **Database:** schema 3; migrations 1→2→3 run at startup; startup refuses a
  database whose `user_version` is higher than the build supports, before WAL is
  enabled and before any write (`src/database/migrations.rs`,
  `src/database/connection.rs`). A refused database stays unchanged.
- **Profiles and downloads:** both live under the data directory and survive
  package operations.

### 8.2 Downgrade

`dpkg(1)` warns that it does not check dependencies on a downgrade, and the
Debian Reference states that downgrading is not officially supported. In
addition, an older NEXUS **cannot use** a database written by a newer schema: it
refuses to start and leaves the file unchanged.

Consequences:

- Downgrade within the same schema version (today: any `0.1.0-x`) would pass the
  schema guard, but **no downgrade has been tested** in any phase. It must not be
  described as safe.
- A downgrade that crosses a future schema bump will fail to start. Recovery
  requires restoring a backup taken before the upgrade.
- The release notes must say this plainly: **do not downgrade after a release
  that changes the schema; restore a backup instead.**

The schema guard is the only technical protection. It is a good one — it fails
closed and does not corrupt anything.

### 8.3 Backup guidance (documentation only)

- Quit NEXUS, then copy the whole `~/.local/share/nexus` directory (database,
  `-wal` and `-shm`, profiles, downloads, icons, logs).
- Prefer `sqlite3 ~/.local/share/nexus/nexus.db ".backup /path/backup.db"` if
  only the database is needed; copying a live WAL database by hand can lose
  transactions.
- The config directory (`~/.config/nexus`) holds settings only.

**Automatic database backup is not warranted yet.** There are no migrations
pending beyond schema 3, the guard is fail-closed, and a backup adds a file
lifecycle (retention, permissions, disk use) to a package that currently has no
maintainer scripts. Revisit before the first schema bump after publication.

---

## 9. Release workflow

Proposed stages. "Human" means an explicit approval; "Auto" means a recorded
machine check. No stage publishes on its own.

| # | Stage | Control | Notes |
|---|---|---|---|
| 1 | Release authorization | **Human** | A written decision naming the version and the commit |
| 2 | Source-state verification | Auto + **Human** | Tag exists on the intended commit; worktree clean; all changes committed; `Cargo.toml` version matches the Debian upstream part |
| 3 | Clean build | Auto | Pinned container image digest; `cargo build --release --locked`; record toolchain and package versions |
| 4 | Test execution | Auto | 230 headless tests; WebKit graphical suite; Chromium suite on a machine with a browser; `make check` |
| 5 | Package construction | Auto | `packaging/build-deb.sh` with the exact version |
| 6 | Package integrity validation | Auto | `dpkg-deb -I/-c`, `md5sum -c` from the package root, `dpkg --verify` after install; **install on 24.04 and 26.04** with the exact artifact |
| 7 | Checksum generation | Auto | `sha256sum` over the `.deb` into `SHA256SUMS`; record binary hash too |
| 8 | Signing | **Human, offline** | Detached signature over `SHA256SUMS` on a separate machine |
| 9 | Independent verification | **Human, separate machine** | Re-check signature and checksum from the downloaded assets; optionally rebuild from the tag and compare |
| 10 | Release notes | Auto draft + **Human** edit | Version, changes, known issues, upgrade/rollback warning, key fingerprint |
| 11 | Publication | **Human approval environment** | Create the release with immutability enabled, upload all assets in one step, verify each digest after upload |
| 12 | Post-publication install | Auto, from the public URL | Download the published asset, verify checksum and signature, install on 24.04 and 26.04, start the app |
| 13 | Rollback / withdrawal | **Human** | Publish an advisory; mark the release; issue a new version. Never replace an asset |

### 9.1 How the required failures are prevented

| Failure to prevent | Mechanism |
|---|---|
| Publishing unreviewed working-tree changes | Stage 2 refuses a dirty tree; the tag is the only build input. The current tree is dirty, so the first release requires committing M0–M10.10 first |
| Replacing an existing artifact | Release immutability (assets and tag locked); policy forbids re-upload anyway |
| Publishing with an incorrect checksum | `SHA256SUMS` generated in the same job as the artifact; post-upload digest comparison against GitHub's recorded digest; post-publication download check (stage 12) |
| Publishing before signature verification | Stage 11 requires the stage 9 result; the signature is a release asset produced in stage 8 |
| Publishing a prerelease as stable | Version rule (`~`, `-rc`) must match the release's pre-release flag; stage 2 checks both |
| Releasing without the Ubuntu tests | Stage 6 requires both 24.04 and 26.04 install results for the exact artifact; missing evidence stops the release |

Automation boundary: stages 3–7 and 12 can run in CI. Stages 1, 2, 8, 9, 10
(edit) and 11 must stay human. Stage 4 may be split: headless tests in CI,
graphical tests on a controlled machine, because hosted runners cannot reliably
run WebKitGTK and Chrome app windows.

---

## 10. GitHub and hosting feasibility

### 10.1 Findings

- The remote is `https://github.com/Kaderraji/NEXUS.git`, but the public URL
  returns **HTTP 404** while `https://github.com/Kaderraji` returns 200. The
  repository is therefore private or renamed. **No public release, no public
  source and no Actions history exist today.**
- No `.github/` directory and no workflow file exist in the tree. Actions is not
  configured.
- The package `Homepage` and the AppStream `url-homepage` are that same 404 URL.
  `appstreamcli` accepts it because it is present, but it does not resolve.
- A local static host or a separate page is not required for the first release.

### 10.2 Suitability

| Question | Answer |
|---|---|
| Is GitHub Releases sufficient for the first release? | **Yes.** Assets are a few MB; digests are shown automatically; immutable releases lock assets and tags; attestations are automatic on immutable releases |
| Is Actions configured? | No |
| Can Actions build a Noble package reliably? | Probably, with caveats. `ubuntu-24.04` is a current standard runner label (GitHub Docs), and standard runners are free and unlimited on public repositories. The build needs the GTK/WebKit dev packages (~1–2 GB of downloads) and a full `cargo build --release`; that fits a 4 vCPU / 16 GB / 14 GB SSD runner. The **graphical** suites are the weak point: they need a display (Xvfb) and, for Chromium, an installed Chrome/Brave. M10.10 already showed the prebuilt Chromium suite is path-bound and fails outside its build machine. Treat CI as source-level and headless only, and keep the graphical/install verification as a separate controlled step |
| Can assets be retained immutably? | Yes, with release immutability enabled **before** the first release; it applies to future releases only |
| Does a separate APT repository need extra hosting? | Yes, but only static hosting. GitHub Pages is one option: free for public repositories, 1 GB published site, soft 100 GB/month bandwidth, 10-minute deploy timeout. A dedicated repository with a `gh-pages` branch, or any static host, also works |
| Is Pages suitable? | Adequate for a small archive. It has no uptime SLA, and a Pages site belongs to one repository, so the archive should be its own repository rather than the source repository |
| Recurring cost | None on GitHub for public repositories and standard runners. A domain is optional |

### 10.3 Consequence

The public repository is a **prerequisite**, not an option. Until it is public,
there is no release page, no attestation to verify and no place to publish the
key or the checksums. That is the first item in the roadmap.

---

## 11. Ubuntu support policy

| Area | Ubuntu 24.04 LTS | Ubuntu 26.04 LTS | Later LTS |
|---|---|---|---|
| Package installation | **Supported** — verified with this artifact | **Supported** — verified with the same artifact | Not supported until tested |
| Runtime (GTK, libadwaita, WebKitGTK, SQLite) | **Supported** — verified | **Supported** — verified | Expected to work above the declared floors, not promised |
| Graphical integration under X11 | **Supported** — verified under Xvfb | **Supported** — verified under Xvfb | Not promised |
| GNOME Shell (grid, icon, launcher association, window grouping) | **Not verified, not supported as a claim** | **Not verified, not supported as a claim** | — |
| Native Wayland window identity and Chromium attribution | **Not verified, not supported as a claim** | **Not verified, not supported as a claim** | — |
| Chromium integration (Chrome/Brave, X11/XWayland) | **Supported with `x11-utils`** — verified | **Supported with `x11-utils`** — verified | Not promised |
| Native build of the source on the series | Verified (Noble build) | Not verified (the 26.04 test used the Noble-built package) | — |
| Derivatives (Kubuntu, Xubuntu, Mint, Pop!_OS, …) | Not promised | Not promised | Not promised |

Support commitment of the project: best effort, for the latest published release,
on the two LTS series above, under X11. Security fixes go to the latest release
only. No support is promised for a series after its standard support ends.

Two releases tested is not "all Ubuntu versions supported". A later LTS may be
added only after the same install-and-run test M10.10 performed.

---

## 12. Security and operational maintenance

| Responsibility | Minimum realistic policy |
|---|---|
| Signing-key custody | Offline, encrypted, passphrase-protected, with a documented owner; revocation certificate stored separately |
| Key rotation | Signing subkey renewed yearly, before expiry; fingerprint published each time; new key on suspicion |
| Artifact retention | Keep every published release and its assets; never delete or replace; keep local copies of the `.deb` and `SHA256SUMS` off GitHub |
| Vulnerability reporting | `SECURITY.md` with a private contact; GitHub private advisories; acknowledge within about 7 days, fix or explain |
| Dependency updates | Monthly `cargo update` review plus Dependabot; rebuild and re-test; release as a revision or patch version |
| Security patch release | Upstream patch version, revision `-1`; release notes say what is fixed and which versions are affected |
| Release withdrawal | Publish an advisory, mark the release, ship a fixed version. Immutable assets cannot be edited; a bad release stays visible with its advisory |
| Repository downtime (APT stage) | Not applicable before the APT stage; afterwards, static hosting is the only dependency |
| Package metadata consistency | One `metainfo` `<release>` entry per published version, matching the package version; homepage must resolve |
| User-facing security notices | Release notes plus the repository's security advisory; no mailing list or feed until there is demand |

Enterprise infrastructure — a build farm, a signing service, HSM, multiple
reviewers, an archive mirror — is not justified by the current size. The single
highest-value controls are the offline key, immutable releases and a repeatable
build script.

---

## 13. Gate decision

**PASS: RELEASE ENGINEERING DESIGN APPROVED**

The three distribution options are compared with evidence; the signing
architecture names the key type, custody, rotation, revocation and recovery
paths; seven threats are ranked with practical mitigations; version ordering is
measured with `dpkg`; provenance and reproducibility are separated and the
current gaps are measured (embedded `/root/...` paths, build-time changelog,
build-time mtimes, no `.buildinfo`, a rebuilt local binary that is not the
packaged one); the upgrade path is verified and the downgrade path is explicitly
declared untested and unsupported; and the workflow has human gates and named
failure preventions.

This is **not** a PASS on the current release *readiness*. Six prerequisites
remain, and the roadmap puts them before publication:

1. The GitHub repository must be public (currently 404).
2. The M0–M10.10 work must be committed and tagged; the tree is dirty today.
3. The package `Homepage`/AppStream URL must resolve.
4. A release signing key must be created offline by the owner (not in this
   phase).
5. A release must be rebuilt from the tag if the tag is not the exact source of
   `0.1.0-4` — today the source matches the candidate, but the candidate was
   built from a dirty tree, so this must be re-established after the commit.
6. Verification documentation (checksums, signature, known issues, rollback
   warning) must be published with the release.

None of these is a security or provenance *defect in the package* that forbids a
credible plan. They are preconditions with clear stop conditions in the roadmap.
The APT repository is deliberately deferred.

---

## 14. Unresolved questions

1. **Repository visibility:** is `Kaderraji/NEXUS` intentionally private, or is
   the intended URL different? Every distribution step depends on the answer.
2. **Release key custodian:** the owner holds the key. Is a hardware token
   available, or is an encrypted offline file the practical choice?
3. **Key algorithm:** Ed25519 (small, modern) or RSA 4096 (like Ubuntu's
   archive)? Choose once.
4. **Project URL:** keep the GitHub URL as the homepage, or add a small site?
   The AppStream entry needs one that resolves.
5. **First public version:** publish the current source as `0.1.0-4` after
   committing, or rebuild as `0.1.0-5` to keep "new version = new release" clean?
   Rebuilding is the safer and clearer choice.
6. **Upstream versioning:** stay at `0.1.0` with revision bumps, or move to
   `0.1.1` for the first behavior fix after publication?
7. **Downgrade policy:** is "restore a backup" acceptable to users, or does a
   future release need a migration-compatibility layer?
8. **Test host:** where do the graphical and install tests run for each release,
   now that they cannot run in ordinary hosted CI?
9. **APT trigger:** what user count or release cadence justifies the APT stage?
   Proposed: more than about one release a month, or repeated user requests.
10. **arm64:** not built or tested. Is it in scope, or explicitly out?
11. **`changelog.Debian.gz` suite:** the script writes `unstable`, which is the
    Debian suite name, not a NEXUS channel. Should it name the target series
    (e.g. `noble`) or a neutral value? A policy decision, not changed here.
12. **CI:** no workflow exists. Does the owner want Actions at all, given the
    build and graphical-test caveats?

---

## 14. Evidence and source references

### 14.1 Local evidence (this audit)

| Check | Command | Result |
|---|---|---|
| Git state | `git branch/rev-parse/status --porcelain` | values in §1 |
| Candidate hash | `sha256sum target/deb/*.deb` | §1.1, §2.1 |
| Control fields | `dpkg-deb -f target/deb/nexus-desktop_0.1.0-4_amd64.deb` | §2.1 |
| Payload | `dpkg-deb -c`, `dpkg-deb --ctrl-tarfile \| tar -t` | six payload files; only `control`, `md5sums` |
| Packaged binary | `dpkg-deb -x` then `sha256sum usr/bin/nexus` | `7d06db36…` |
| Build paths in binary | `strings usr/bin/nexus \| grep` | many `/root/.cargo/registry/src/…`; zero `/home/` |
| Local release binary | `sha256sum target/release/nexus` | `38330e7f…`, mtime 10:42 — not the packaged binary |
| Build-time content | `zcat changelog.Debian.gz`, `dpkg-deb -c` timestamps | build date in changelog; build-time mtimes |
| Version ordering | `dpkg --compare-versions` | §6.2 |
| Schema guard | `src/database/migrations.rs`, `src/database/connection.rs` | refuses newer schema before WAL |
| No updater / no HTTP client | `grep` in `src/` and `Cargo.toml` | none |
| Public repo reachability | `curl` to the repository and `/releases` | 404; owner profile 200 |
| CI configuration | filesystem search for workflow files | none |

### 14.2 External sources

- GitHub Docs, "Immutable releases" — assets and tag locked, automatic release
  attestation: https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases
- GitHub Changelog, 2025-08-28, "Immutable releases are now generally available":
  https://github.blog/changelog/2025-08-28-immutable-releases-are-now-generally-available
- GitHub Docs, "Verifying the integrity of a release" (`gh release verify`,
  `gh release verify-asset`):
  https://docs.github.com/en/code-security/how-tos/secure-your-supply-chain/secure-your-dependencies/verify-release-integrity
- GitHub Changelog, 2025-06-03, "Releases now expose digests for release assets":
  https://github.blog/changelog/2025-06-03-releases-now-expose-digests-for-release-assets
- GitHub Docs, "Artifact attestations" (workflow, repository, commit SHA, OIDC):
  https://docs.github.com/en/actions/concepts/security/artifact-attestations
- GitHub Docs, "GitHub-hosted runners reference" (`ubuntu-24.04`; standard
  runners free and unlimited on public repositories):
  https://docs.github.com/en/actions/reference/runners/github-hosted-runners
- GitHub Docs, "GitHub Pages limits" (1 GB site, 100 GB/month soft bandwidth,
  10-minute deploy timeout):
  https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits
- Debian Handbook §6.6, "Checking Package Authenticity" (`InRelease` inline
  signature, `Release` + `Release.gpg`, `Packages` hashes):
  https://www.debian.org/doc/manuals/debian-handbook/sect.package-authentication.en.html
- `apt-secure(8)` (`Signed-By`, `/etc/apt/keyrings` vs `/usr/share/keyrings`,
  `.asc` vs `.gpg`):
  https://manpages.debian.org/testing/apt/apt-secure.8.en.html
- Ubuntu Server docs, "Third party repository usage" (`Signed-By`, `apt-key`
  deprecated):
  https://ubuntu.com/server/docs/explanation/software/third-party-repository-usage/
- Ubuntu security docs, "Archive integrity verification" (embedded PGP signature
  in `InRelease`, RSA 4096 archive keys as of January 2026):
  https://documentation.ubuntu.com/security/software-integrity/archive-verification
- Debian Policy §7.3–7.4 (`Breaks`, `Conflicts`):
  https://www.debian.org/doc/debian-policy/ch-relationships.html
- `dpkg(1)`, downgrade warning (no dependency checking on downgrades):
  https://man7.org/linux/man-pages/man1/dpkg.1.html
- Debian Reference §2, "Downgrading is not officially supported":
  https://www.debian.org/doc/manuals/debian-reference/ch02.en.html
- reproducible-builds.org, "Rust" (matched toolchain, path normalization):
  https://reproducible-builds.org/docs/rust/
- reproducible-builds.org, "Formal definition" (`.buildinfo`, specified
  environment): https://reproducible-builds.org/docs/formal-definition

No claim in this report relies on a web page for a fact that was measurable
locally. The external sources support policy options (hosting limits, APT
metadata, GitHub controls), not claims about NEXUS behavior.

---

## 15. Final Git and artifact state

| Item | Value |
|---|---|
| Branch / HEAD | `feat/phase-1-foundation` / `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged changes | none |
| Porcelain entries | 81 (was 78; +3 new M11.0 reports) |
| Candidate `.deb` | unchanged, 981,196 bytes, `92a4b9ee…a214` |
| Historical `.deb` files | unchanged (three hashes in §1.1) |
| Source files | unchanged |
| `nexus/target/release/nexus` | unchanged by this phase (`38330e7f…`, not the packaged binary) |
| Root `audit/` | untouched |
| Git history | unchanged; no commit, tag, push, stash, reset or rebase |
| Signing keys, credentials, releases, repositories, workflows | none created |
| Host packages | none installed or removed |

The only files created by this phase are the three M11.0 documents.
