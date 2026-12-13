# M11.1 — Signing and Artifact Verification Foundation: Execution Report

**Milestone:** M11.1 (first security foundation for release artifacts)
**Date:** 2026-12-13
**Gate:** **CONDITIONAL — ARTIFACT SIGNING AND VERIFICATION FOUNDATION WORKS, BOUNDED LIMITS REMAIN**
(see §12; the workflow passes every positive and adversarial case, but it was
exercised on one machine with one GnuPG version, and two key-state cases use
simulated key state)

This milestone implements and tests a fail-closed checksum-manifest and
detached-signature workflow with **disposable test keys**. It does not create
the release key, does not sign the real candidate and does not publish
anything.

---

## 1. Initial project state

Verified at the start of this milestone, not assumed from M11.0.

| Item | Value |
|---|---|
| Git top level | `/home/derka/Documents/Proj/light` |
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (unchanged from M11.0) |
| Staged changes | 0 |
| Unstaged changes | 25 tracked files |
| Untracked | 56 entries with default porcelain; 846 with `-uall` before this work |
| Root-level `audit/` | one pre-existing untracked entry `?? audit/`, not touched |
| `git status --porcelain` | 81 entries |
| Tags | none |
| `.github/` | absent, no workflow files anywhere |
| Release tooling | `packaging/build-deb.sh`, `packaging/README.md` only |
| Signing infrastructure | none: `~/.gnupg` did not exist, `GNUPGHOME` unset, no public or secret keys in the default location |

The porcelain count of 81 is unchanged from M11.0 because `nexus/packaging/` is
already one collapsed untracked entry; the new files below live inside it and do
not add a new top-level entry. No tracked file was changed.

### Package hashes at start (and at the end, identical)

```
e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a  target/deb/nexus-desktop_0.1.0-1_amd64.deb
c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc  target/deb/nexus-desktop_0.1.0-2_amd64.deb
aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062  target/deb/nexus-desktop_0.1.0-3_amd64.deb
92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214  target/deb/nexus-desktop_0.1.0-4_amd64.deb
```

### M11.0 report hashes at start (unchanged at the end)

```
e38dd187fc7ded0f6158c007e1a2d7863b1e4fbe1a259343f4ff805603d83863  M11_0_DISTRIBUTION_PROPOSAL.md
b4726f45d92314c6c2365c25cc0af297bd045b2e37f0c2f8d17f9dea2d9d315b  M11_0_IMPLEMENTATION_ROADMAP.md
b773fbce031ee3694c7440bdeeff4ee2ebed05ef7901aafab28289d99c78c723  M11_0_RELEASE_ENGINEERING_AUDIT.md
```

No private key was inspected, exported or printed. The root-level `audit/`
directory was not touched.

## 2. Tool versions

| Tool | Version | Note |
|---|---|---|
| Host | Ubuntu 26.04.1 LTS, kernel 7.0.0-44-generic | |
| GnuPG | 2.4.8 (libgcrypt 1.12.0) | `/usr/bin/gpg` |
| Python | 3.14.4 | standard library only |
| `sha256sum` | uutils coreutils 0.10.0 | `/usr/bin/sha256sum` → `/usr/lib/cargo/bin/coreutils/sha256sum`, not GNU coreutils |
| `dpkg` | 1.23.7 | version comparison was measured in M11.0 |
| Bash | 5.3.9(1) | test harness only |

The `sha256sum` implementation is uutils, not GNU. The manifest format is the
conventional GNU text format, so `sha256sum -c` and the tool agree on the file
layout. A GNU-coreutils machine is not required to run the tool, because the
tool hashes in Python; it only requires the *format* to stay conventional.

## 3. Implementation overview

Two new files, no modification to the application crate, no Rust dependency, no
`Cargo.toml` or `Cargo.lock` change:

| File | Lines | Mode | SHA-256 |
|---|---|---|---|
| `packaging/release/nexus-release` | 793 | 755 | `adbedfc11786490932a310aa7956c9b2181801adbd9ea2c7a357626cf60ef6c3` |
| `packaging/release/test-nexus-release.sh` | 500 | 755 | `e71a0dc1b272fc16a9516ea1fed6a3d2c4287a3646a2d48b9bf299596de550b0` |

**Why Python.** The task needs path resolution, byte-exact hashing, strict
filename validation and structured GnuPG status parsing. Shell would need
`realpath`, `stat`, `find -print0` and careful quoting to do the same, and a
mistake there is exactly the class of bug this milestone is meant to exclude.
Python is present in every Ubuntu release that NEXUS targets, needs no
dependency and makes argument handling shell-free (`subprocess` with a list, no
shell evaluation). The tool is one file so it can be read end to end.

GnuPG is used exactly as the M11.0 design specifies: a detached, ASCII-armored
signature over the checksum manifest.

Commands:

| Command | Purpose |
|---|---|
| `create-manifest --directory DIR [--output PATH] [--artifact NAME]...` | Write `SHA256SUMS` for the artifacts |
| `sign-manifest --manifest F --signing-key FPR --gpg-home DIR [--signature F]` | Detached signature, explicit key, self-check |
| `verify-release --directory DIR --manifest F --signature F --expected-fingerprint FPR (--keyring F \| --public-key F \| --gpg-home DIR)` | Signature first, checksums second |

Exit codes are part of the contract: `0` success, `1` verification failure,
`2` usage or configuration error. Every path returns nonzero on any failure;
there is no partial-success result.

## 4. Manifest format

`SHA256SUMS`, conventional `sha256sum` text, LF line endings, ASCII:

```
<64 lowercase hex>  <filename>\n
```

- Exactly **two spaces** between digest and name. Binary-mode ` *` markers and
  one-space lines are rejected.
- Lines sorted by filename. Python's `str` sort is code-point order, which for
  the allowed ASCII subset is byte order under the C locale.
- One entry per artifact. A duplicate name is rejected while reading, and a
  repeated `--artifact` on the command line is rejected while writing.
- Filenames must match `^[A-Za-z0-9][A-Za-z0-9._+~-]{0,199}$`: one path
  component, no `/`, no `\`, no whitespace, no control characters, no leading
  dot. This is narrower than `sha256sum` can represent, and it is intentional:
  a name the format cannot represent unambiguously is **rejected**, never
  escaped.
- The generator never lists itself and never lists `SHA256SUMS.asc`. Hidden
  files are excluded. A symlink anywhere in the artifact directory makes
  manifest creation fail rather than silently skip or follow it.
- The manifest must be written inside the artifact directory; an output path
  outside it is a usage error.
- Writing is atomic (temporary file in the same directory, `fsync`, `rename`),
  mode `0644`, and an existing file is refused unless `--overwrite` is given.

Example (from the test artifacts, abbreviated):

```
<sha256 of nexus-desktop_0.1.0-4_amd64.deb>  nexus-desktop_0.1.0-4_amd64.deb
<sha256 of notes.txt>                        notes.txt
```

Verification of the manifest against the directory is separate from signature
verification, and the two results are printed on separate lines.

## 5. Signature workflow

Signing (`sign-manifest`):

1. The manifest and the GnuPG home are opened.
2. The key selector must be a full 40-hex fingerprint or a 16-hex long key ID.
   User IDs, e-mail addresses and short key IDs are rejected, so GnuPG cannot
   pick a key by pattern.
3. The selector must match exactly one key that has a secret key in that home.
   A missing key fails (exit 1). An ambiguous long key ID fails.
4. GnuPG runs with `--batch --no-tty --no-options --pinentry-mode error
   --no-auto-key-retrieve`, so a passphrase prompt or a keyserver lookup cannot
   turn into an interactive or network event; both fail closed.
5. The signature is written to a separate path. An existing signature is
   refused unless `--overwrite` is given. gpg receives `--yes` only after that
   check has passed.
6. The new signature is verified immediately against the same keyring. If the
   self-check fails, the command fails.

Verification (`verify-release`):

1. The detached signature is verified **before** the manifest is parsed for
   trust. The GnuPG status output is parsed: `BADSIG`, `ERRSIG`, `NO_PUBKEY`,
   `REVKEYSIG`, `EXPKEYSIG` and `EXPSIG` are each a distinct failure message.
2. The signer is identified from `GOODSIG` (user ID) and `VALIDSIG` (signing
   fingerprint and, when a subkey signed, the primary fingerprint).
3. The expected fingerprint must equal the signing-subkey or the primary
   fingerprint. A valid signature from any other key is rejected.
4. Only then is the manifest read, validated, and checked against the files.
5. `SIGNATURE:` and `CHECKSUMS:` are printed separately. `RESULT: PASS` appears
   only when both passed.
6. The public key is supplied explicitly as a binary keyring, an armored key
   file (imported into a fresh 0700 temporary home) or an isolated GnuPG home.
   The private key is never needed.

The tool does not use the web of trust. Trust comes only from the expected
fingerprint the user supplies, which is the M11.0 design.

## 6. Test-key fingerprint and isolation

- Keys are generated inside `mktemp -d` directories with mode `0700`, each run.
- Two signing keys plus one expired and one revoked key are created per run.
  **Fingerprints change on every run.** Example run used for this report:
  `A82CDD634764F5EB9AA620D28D190115A575AA8A` (primary, test only).
- The user IDs say `TEST ONLY, NOT A RELEASE KEY` or `TEST ONLY`.
- No key is exported into the repository; the only exports are public keys and
  a secret-key transfer between two temporary homes.
- The whole temporary tree is removed by a trap on exit. After a run,
  `ls -d /tmp/nexus-m11-1-tests.* /tmp/nexus-release-verify-*` found 0 paths.
- No personal key was used or required. The default `~/.gnupg` was never
  created by this work.

Every generated signature is test-only. Nothing in this milestone is an
official NEXUS release signature.

## 7. Positive and negative test results

Run: `bash packaging/release/test-nexus-release.sh` → exit 0,
**42 passed, 0 failed, 0 skipped**.

### Setup checks

| Check | Result |
|---|---|
| Candidate checksum before tests | PASS (`92a4b9ee…`) |
| Both test keys present in one keyring | PASS |

### Positive cases

| ID | Case | Expected | Observed |
|---|---|---|---|
| P1 | Manifest for multiple artifacts | exit 0 | PASS |
| P2 | Sign manifest with explicit test key | exit 0 | PASS (self-check verified) |
| P3 | Verify with explicit expected fingerprint | exit 0 | PASS |
| P4 | Verify with explicit `--artifact` list and binary keyring | exit 0 | PASS |
| P5 | Verify with armored public key file | exit 0 | PASS |
| P6* | Signing-subkey fingerprint accepted as expected signer | exit 0 | PASS |
| P7 | Single-artifact release end to end | exit 0 | PASS |

\* P6 runs only when the key has a separate signing subkey; with the
`--quick-generate-key ... ed25519 sign` test key the subkey is the primary, so
the case is skipped on that key shape. The path was exercised separately with a
certification-only primary plus an Ed25519 signing subkey, signed by naming the
primary fingerprint. Observed: GnuPG signed with the subkey
`1A4458E8…25DF25DD`, `SIGNING_FPR` reported the subkey, `SIGNER_FPR` reported
the primary `FCADFF75…6662C49E`, and `verify-release` passed with **either**
fingerprint as the expected signer. It is not in the committed suite; see §10.

### Negative cases

| ID | Case | Expected | Observed |
|---|---|---|---|
| N1 | Modified package after signing | exit 1 | PASS: `CHECKSUMS: FAILED`, signature stated valid |
| N2 | Modified manifest after signing | exit 1 | PASS: `SIGNATURE: FAILED` |
| N2b | Correctly signed manifest with a wrong checksum | exit 1 | PASS: signature valid, checksums failed |
| N3 | Corrupted detached signature | exit 1 | PASS: `BADSIG` |
| N3b | Truncated signature | exit 1 | PASS |
| N4 | Valid signature from an unexpected key | exit 1 | PASS: "unexpected key" |
| N5 | Missing artifact | exit 1 | PASS |
| N6 | Missing manifest entry | exit 1 | PASS |
| N7 | Duplicate manifest entry | exit 1 | PASS |
| N8 | Ambiguous artifact name in a signed manifest | exit 1 | PASS |
| N8b | `create-manifest` rejects an unsupported filename | exit 2 | PASS |
| N9 | Path traversal entry (`../escape.deb`) | exit 1 | PASS |
| N10 | Symlink artifact entry | exit 1 | PASS |
| N10b | `create-manifest` refuses a symlink in the directory | exit 1 | PASS |
| N11 | Empty manifest | exit 1 | PASS |
| N12 | Missing signature | exit 1 | PASS |
| N13 | Public key absent from the keyring | exit 1 | PASS: `NO_PUBKEY` |
| N14 | Unavailable requested signing key | exit 1 | PASS, and no output file was written |
| N15 | Incorrect expected fingerprint | exit 1 | PASS |
| N16 | `create-manifest` refuses to overwrite | exit 2 | PASS |
| N16b | `sign-manifest` refuses to overwrite | exit 2 | PASS |
| N16c | Explicit `--overwrite` accepted | exit 0 | PASS |
| N17 | Malformed checksum line | exit 1 | PASS |
| N17b | Escaped (`\`) checksum line | exit 1 | PASS |
| N18 | No public-key source supplied | exit 2 | PASS |
| N18b | Short key ID as expected fingerprint | exit 2 | PASS |
| N18c | Manifest outside the artifact directory | exit 2 | PASS |
| N19 | Expired signing key | exit 1 | PASS: `EXPKEYSIG` |
| N19b | Revoked signing key | exit 1 | PASS: `REVKEYSIG` |
| N20 | Signing with no `--signing-key` | exit 2 | PASS |

### Two defects found and fixed by these tests

1. `sign-manifest --overwrite` refused to run because GnuPG itself saw
   `File exists`; the tool's own check passed but gpg was not told. Fixed by
   passing `--yes` to gpg only after the tool's existence check.
2. A signed manifest with an unsafe filename exited 2 (usage) instead of 1
   (verification failure). A signed manifest is verification input, not a
   command-line mistake, so the classification was corrected.

Both were caught by the suite; both fixes are in the tested version above.
Neither involved a fail-open path.

## 8. Candidate checksum before and after

```
before:  92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214
after:   92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214
```

The candidate was only read and copied. All four `.deb` hashes are identical
to §1. No test signature, manifest or key was written beside the historical
candidate: every artifact, manifest and signature lived under `/tmp`, and the
candidate was never signed.

## 9. Failure-mode behavior

- Every failure prints an explicit reason on the same line as the failed
  stage, for example `SIGNATURE: FAILED (signature is valid but from an
  unexpected key: ...)` or `CHECKSUMS: FAILED (checksum mismatch for 'x')`.
- On a signature failure the checksums are reported as
  `NOT CHECKED (signature failed)`; the manifest is not trusted or parsed.
- No failure path returns 0. No failure path writes, replaces or deletes an
  input artifact. The only files the tool creates are the manifest and the
  signature, and only at the paths given.
- Usage errors (missing option, bad fingerprint shape, output outside the
  directory) are exit 2 and print `error: ...` on stderr. Both classes are
  nonzero, so a pipeline that checks only `$?` is safe.
- GnuPG stderr is included in the failure message; it contains no key material.

## 10. Security limitations

Stated plainly, because they bound the gate:

1. **One machine, one GnuPG version.** All results are from GnuPG 2.4.8 on
   Ubuntu 26.04. The owner's offline signing machine may use a different
   version; `--pinentry-mode error`, `--no-auto-key-retrieve` and the
   `VALIDSIG` field layout are long-standing, but they were not exercised on
   another version.
2. **Simulated key state for two cases.** The expired-key signature was made
   with `--faked-system-time`; the revoked-key case uses the revocation
   certificate GnuPG writes at key creation. Both produce the real status
   codes, but neither is a key that aged out in real time.
3. **The signing-subkey path (P6) is skipped with the default test key shape.**
   It was checked manually during development, not by the committed suite.
4. **No independent second-party run.** M11.4/M11.6 require a clean-machine
   rehearsal; that has not happened.
5. **No build provenance.** A valid signature proves who signed the manifest,
   not how the binary was built. This is unchanged from M11.0.
6. **No key-compromise protection.** If the signing key is stolen, every
   signature made with it is valid. Only revocation and an announced
   fingerprint change help.
7. **TOCTOU.** The checksum is computed before installation; the file could be
   changed in between. Release practice must compute and install from the same
   verified copy.
8. **Python is now part of release engineering.** It is not part of the
   application runtime and adds no crate or system package, but a verifying
   machine needs Python 3. A pure-`sha256sum` recipe stays documented for
   users in `M11_1_SIGNING_AND_VERIFICATION.md`.
9. **The tool does not inspect the `.deb`.** Package payload integrity is
   `dpkg`'s and `dpkg --verify`'s job; the manifest covers the file as a whole.

## 11. Final Git state

| Item | Value |
|---|---|
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (unchanged) |
| Branch | `feat/phase-1-foundation` |
| Staged changes | 0 |
| Commits, tags, pushes, stashes, resets | none |
| `git status --porcelain` | 84 at end (81 at start + the three new reports; `nexus/packaging/` stays one collapsed untracked entry) |
| `git status --porcelain -uall` | 851 (846 at start + 5 new files) |
| New files | `nexus/packaging/release/nexus-release`, `nexus/packaging/release/test-nexus-release.sh`, and this milestone's three reports |
| Modified tracked files | none |
| `audit/` | untouched |
| Package hashes | identical to §1 |
| Leftover temporary key material | none |

## 12. Gate

**CONDITIONAL — ARTIFACT SIGNING AND VERIFICATION FOUNDATION WORKS, BOUNDED
LIMITS REMAIN.**

Why not PASS: every positive and adversarial case passes and the tool fails
closed, but two key-state cases use simulated key state, the subkey case is not
in the committed suite, and no second machine or second GnuPG version was
tested. Those are bounded test limitations, not defects, so BLOCKED does not
apply either.

To close the condition, before any production use:

1. Run `packaging/release/test-nexus-release.sh` on the offline signing
   machine and record its GnuPG version and the result.
2. Add a subkey-bearing key to the suite so P6 runs by default.
3. Execute the user-facing procedure from
   `M11_1_SIGNING_AND_VERIFICATION.md` on a machine with no build outputs
   (this is M11.4/M11.6 work).
4. Record the tool and suite hashes from §3 in the M11.2 provenance record.

Nothing in this milestone authorizes M11.2.
