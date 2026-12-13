# NEXUS M11.0 — Distribution Proposal

Date: 2026-12-13
Audit: `M11_0_RELEASE_ENGINEERING_AUDIT.md`
Status: proposal only. Nothing is implemented, signed or published.

---

## 1. Recommended initial model

**Staged distribution, step 2: GitHub Releases with a signed checksum list and
immutable releases.**

Publish manually installed `.deb` files on GitHub Releases. For every release
publish the `.deb`, `SHA256SUMS` and `SHA256SUMS.asc` (detached OpenPGP signature
over the checksum list). Enable release immutability before the first release.
Do not build an APT repository yet.

## 2. Why it is preferred

- **It is the smallest secure step.** A signature over the checksums gives the
  same authenticity that an APT repository would give, without metadata
  generation, keyring packaging, hosting or downtime responsibility.
- **It fits the use.** NEXUS has no update checker and no network client. A user
  who wants the application can download and verify one file; an APT repository
  would add operational work with no current user benefit.
- **It is reversible.** Manual installs are verified to preserve user data. A
  later move to APT does not change the package, only its delivery.
- **It uses what exists.** The package installs with `apt install ./file.deb` on
  24.04 and 26.04, verified. The build script and its checks already exist.
- **It is honest about its limits.** The main loss is update discovery. Saying
  so is better than presenting a half-maintained repository as automatic updates.

Not chosen now, and why:

- **Releases without signing** — the user would trust only TLS and the GitHub
  account. Threat model item 1 has no second barrier.
- **Signed APT repository first** — premature. Its key must stay valid for the
  life of the suite, key rotation requires a keyring package, and operating it
  correctly is more work than releasing is today.

## 3. Signing approach

- One dedicated **OpenPGP release key**, generated offline by the owner, not
  linked to the GitHub account and not stored in the repository.
- Long-lived primary key (certification only) plus a signing subkey that expires
  in about one year.
- Ed25519 or RSA 4096. Choose once and record it. Do not mix.
- Sign `SHA256SUMS`, not each `.deb`. One signature covers every published
  digest, and a new asset is covered by regenerating the list.
- Public key published in three places that must agree: release notes, the key
  file as a release asset, and `nexus/README.md`. Announce the fingerprint.
- Revocation certificate generated at key creation and stored separately offline.
- Signing is a human step on an offline machine. Do not put the key in GitHub
  Actions secrets for the first release. Revisit only with a written threat model
  that justifies it.
- A **separate archive key** is created only if and when the APT stage starts.

## 4. Artifact verification procedure

Publish this in the release notes, and test it from a clean machine before
announcing the release.

```sh
# from the release page directory
sha256sum -c SHA256SUMS --ignore-missing
gpg --verify SHA256SUMS.asc SHA256SUMS
gpg --fingerprint <RELEASE_KEY_FINGERPRINT>     # must match the published one
sudo apt install ./nexus-desktop_<version>_amd64.deb
dpkg --verify nexus-desktop
```

Rules:

- The fingerprint, not the key file, is the trust anchor. Check it out of band.
- GitHub's own asset digest must equal the line in `SHA256SUMS`.
- A failed check means: delete the file, report it, do not install.

## 5. Versioning rules

- Debian version = `<upstream>-<revision>`. Upstream comes from
  `nexus/Cargo.toml`; the revision changes only for packaging-only changes.
- Source change → new upstream version (`0.1.1-1`). Packaging-only change or
  rebuild → revision bump (`0.1.0-5`).
- Prereleases use `~`, for example `0.2.0~rc1-1`, and must be marked as a
  pre-release on GitHub. The two markers must agree.
- Never reuse a version, never re-upload an asset. A mistake gets a new revision.
- Epoch only to repair a broken ordering, and then forever.
- Preferred first public version: rebuild from the release tag as `0.1.0-5`
  rather than publishing `0.1.0-4`, which was built from a dirty tree. If the
  owner keeps `0.1.0-4`, the tag must be the exact source and that must be
  recorded.

## 6. Build and test gates

Before a release may be published:

1. Clean tree, tag on the intended commit, `Cargo.toml` version matches the
   Debian upstream part.
2. `cargo build --release --locked` in a pinned Noble container; record the
   image digest, `rustc`/`cargo` versions and the GTK/libadwaita/WebKitGTK
   versions.
3. 230 headless tests; the WebKit graphical suite (37 tests); the Chromium suite
   on a machine with Chrome or Brave; `make check`.
4. `packaging/build-deb.sh` with the exact version; `dpkg-deb -I`/`-c` reviewed;
   `md5sums` verified inside the build.
5. Install the exact `.deb` on Ubuntu 24.04 **and** Ubuntu 26.04: dependency
   resolution, `dpkg --verify`, desktop/metainfo/icon present, dashboard starts,
   one WebKit page, one download, one Chromium launch.
6. Publish the binary hash, the package hash, the build log and the source
   hashes with the release.

No release without step 5 on both series, even if the change looks small.

## 7. Publication approval requirements

| Step | Who | Required |
|---|---|---|
| Release decision | Owner | Written, names the version and commit |
| Build and test | Automated, reviewed | All gates green |
| Signing | Owner, offline | Signature verified locally |
| Independent check | Second machine | Signature, checksum, install |
| Publication | Owner, explicit action | Not automatic from a branch build |
| Post-publication install | Automated or owner | Downloads the public asset and repeats verification |

Publication is never a consequence of a successful build. It needs a human
decision, a signature and an independent check.

## 8. Upgrade and rollback policy

- Upgrade: install the newer `.deb`, or later `apt upgrade` once a repository
  exists. User data is under `~/.local/share/nexus` and is untouched.
- Removal and purge keep all user data. Verified.
- **Downgrade is unsupported.** No downgrade was tested. An older build refuses
  a database from a newer schema and exits; the file stays intact. Tell users to
  restore a backup instead.
- Backups: quit NEXUS, copy `~/.local/share/nexus` (or use
  `sqlite3 … ".backup"`). Document it; do not automate it yet.
- Interrupted upgrade: reinstall the same version or `dpkg --configure -a`.
  Untested; treat as recovery guidance, not a guarantee.
- A future release that changes the schema must say so in its notes and must
  warn against downgrading.

## 9. Criteria for adding the APT repository

Start the APT stage only when at least one is true:

1. More than about one release a month, or
2. Repeated user requests for automatic upgrades, or
3. A security release that must reach users quickly, and manual download is
   judged too slow.

When it starts, the minimum shape is:

- Static hosting (for example a separate repository with GitHub Pages, or any
  static host). One suite for both LTS series at first.
- `InRelease` generated by a scripted, repeatable step; `Packages` carries the
  `.deb` hashes.
- A dedicated archive key, published under `/usr/share/keyrings` through a
  keyring package or installed to `/etc/apt/keyrings` and referenced with
  `Signed-By:`.
- A documented key-rotation and key-compromise procedure.
- The same human publication gate as the GitHub release.

## 10. Explicitly deferred

Not part of M11.0 and not authorized by it:

- Release signing, key generation, key distribution.
- Any publication, tag or GitHub release.
- APT repository, `InRelease`, keyring package, hosting.
- Automatic updates, an update checker, telemetry, crash reporting.
- CI workflows and GitHub settings changes.
- Version or package metadata changes.
- Reproducible-build claims. An experiment may be proposed later; no claim now.
- SBOM generation.
- arm64, 32-bit, non-Ubuntu distributions, Flatpak, Snap, AppImage, Windows.
- GNOME Shell and native Wayland support claims.
- Database migrations, automatic backups, downgrade support.
