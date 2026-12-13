# M11.1.1 — Independent Verification and Key-State Hardening: Execution Report

**Milestone:** M11.1.1 (evidence hardening for M11.1, no tool redesign)
**Date:** 2026-12-13
**Gate:** **PASS — SIGNING VERIFICATION HARDENING VERIFIED**

This phase closes the three evidence gaps that kept M11.1 at CONDITIONAL:
automated signing-subkey coverage, genuine (not simulated) expiry and
revocation states, and a second independent environment.

The release tool itself is **unchanged**. Only the test suite and its evidence
grew.

---

## 1. Initial project state

| Item | Value |
|---|---|
| Git top level | `/home/derka/Documents/Proj/light` |
| Branch | `feat/phase-1-foundation` |
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` |
| Staged | 0 |
| Unstaged (tracked) | 25 files |
| Untracked | `git status --porcelain` 84; `-uall` 851 |
| Tags | none |
| Root-level `audit/` | one pre-existing untracked entry, not touched |

**Artifacts (recorded before any work):**

```
e29d5d25f687140197141c1f5a405ce01e0030b25cbef815d4b1802525f1a28a  nexus-desktop_0.1.0-1_amd64.deb
c615180ccda8cd3e407e42839cc7d6d881b80108136ffde74036be43ca64b1cc  nexus-desktop_0.1.0-2_amd64.deb
aed137438f7e93d832160799b3b1bbb13bb76a33527407440c7409f82b6f2062  nexus-desktop_0.1.0-3_amd64.deb
92a4b9ee1442d346543db7450b8d21c1844c973e2baf0bd3ddc2caf11a354214  nexus-desktop_0.1.0-4_amd64.deb
```

**Release tooling (recorded before any work):**

```
adbedfc11786490932a310aa7956c9b2181801adbd9ea2c7a357626cf60ef6c3  packaging/release/nexus-release
e71a0dc1b272fc16a9516ea1fed6a3d2c4287a3646a2d48b9bf299596de550b0  packaging/release/test-nexus-release.sh
```

**M11.1 reports (recorded before any work):**

```
5278cde5c3edd29c0d1c9a231d0c4c495f208a6bfebce258e4376d0c7e2759f9  M11_1_EXECUTION_REPORT.md
0eb73f99ad92690a32f3bd1f16c1973c89046b69beb8a234c4bb84b139005df4  M11_1_SECURITY_REVIEW.md
e222a2ca7ba7b8dfa127e3039cab84d9c6728ec2c865b4b16945d8792eaee066  M11_1_SIGNING_AND_VERIFICATION.md
```

The M11.1 execution report and security review were read again for this phase.
They are preserved unchanged; the new findings live in this report and in
`M11_1_1_SECURITY_REVIEW.md`.

## 2. Tool versions

**Environment A (original host, reference environment):**

| Item | Value |
|---|---|
| Distribution | Ubuntu 26.04.1 LTS |
| Architecture | x86_64 |
| Kernel | 7.0.0-44-generic (container-shared in environment B) |
| GnuPG | 2.4.8, libgcrypt 1.12.0 |
| Python | 3.14.4 |
| `sha256sum` | uutils coreutils 0.10.0 |
| Bash | 5.3.9(1) |

**Environment B (independent, from the existing local `ubuntu:24.04` image):**

| Item | Value |
|---|---|
| Distribution | Ubuntu 24.04.5 LTS (existing local Docker image `ubuntu:24.04`, image ID `168a88cc61bd`) |
| Architecture | x86_64 |
| GnuPG | 2.4.4; `Pubkey: RSA, ELG, DSA, ECDH, ECDSA, EDDSA` |
| Python | 3.12.3 |
| `sha256sum` | GNU coreutils (distribution package) |

No software was installed on the host. Inside the container, `gnupg` and
`python3` were installed with `apt-get` into the throw-away container
filesystem; the image was started with `--rm`, so nothing persists. No QEMU,
no new virtualization, no host package change.

## 3. Changes made

| File | Change | Before | After |
|---|---|---|---|
| `packaging/release/nexus-release` | **none** | `adbedfc1…` | `adbedfc1…` (identical) |
| `packaging/release/test-nexus-release.sh` | added subkey, real-expiry, real-revocation cases; removed the conditional subkey skip; added two helpers | `e71a0dc1…`, 500 lines | `7813380e…`, 746 lines |
| `M11_1_*.md` | none (historical) | unchanged | unchanged |

Case count: **42 → 66**, with **0 skipped** in both environments (M11.1 had one
conditional case, P6, that was skipped with the old key shape).

New helpers:

- `status_contains HOME SIGNATURE MANIFEST KEYWORD` — asserts the GnuPG
  machine-readable status for a signature.
- `wait_until EPOCH` — bounded poll (180 s maximum) used only for the two real
  expiry windows.

New case groups:

- **S1–S8** (14 assertions): dedicated signing subkey, reported fingerprints,
  acceptance policy, unrelated-key rejection.
- **E1–E2** (8 assertions): genuine key expiry and genuine signature expiry.
- **N19b** (now 3 assertions instead of 1): valid before revocation,
  `REVKEYSIG` emitted, rejected after revocation.

`N19` (faked system time) is retained for regression coverage and is now
labelled **SIMULATED** in its test name; the real case is E1.

## 4. Automated signing-subkey results

A dedicated key was generated: an Ed25519 certification-only primary plus an
Ed25519 signing subkey with a one-year lifetime.

All 14 assertions pass in both environments:

| ID | Assertion | Result |
|---|---|---|
| S1 | Primary key owns a dedicated signing subkey | PASS |
| S1b | Subkey has signing capability (`sub` record, field 12 `s`) | PASS |
| S2 | Signing with the primary fingerprint succeeds | PASS |
| S2b | GnuPG reports the intended subkey as `SIGNING_FPR` | PASS |
| S2c | GnuPG reports the primary as `SIGNER_FPR` | PASS |
| S3 | Detached subkey signature is valid | PASS |
| S4 | Primary fingerprint accepted as expected signer | PASS |
| S5 | Signing-subkey fingerprint accepted as expected signer | PASS |
| S6 | Fixture: unrelated key owns a signing subkey | PASS |
| S6b | Unrelated primary fingerprint rejected | PASS (exit 1) |
| S6c | Unrelated signing-subkey fingerprint rejected | PASS (exit 1) |
| S7 | Valid signature from the unrelated subkey produced | PASS |
| S7b | Unrelated subkey signature rejected for the expected signer | PASS (exit 1) |
| S8 | Subkey signature does not bypass the expected fingerprint | PASS (exit 2) |

### Exactly which fingerprint GnuPG reports, and what the tool compares

Observed demonstration (disposable key, primary `4484EC2E…8460E23C`, subkey
`09921089…A5DE6B95`):

```
[GNUPG:] GOODSIG F4073F47A5DE6B95 M11.1.1 Demo (TEST ONLY) <demo@example.invalid>
[GNUPG:] VALIDSIG 09921089C6D0AA28AFE97EA8F4073F47A5DE6B95 2026-12-13 1797176014 0 4 0 22 10 00 4484EC2E579EB77B29FD4C22CCC501308460E23C
```

- `GOODSIG` carries the **long key ID of the signing subkey**
  (`F4073F47A5DE6B95`) and the user ID. The tool uses it only for the printed
  `SIGNER:` name, never for the identity decision.
- `VALIDSIG` field 1 is the **fingerprint that made the signature**, here the
  subkey `09921089…A5DE6B95`. The tool calls this `SIGNING_FPR`.
- `VALIDSIG` field 10 is the **primary key fingerprint**, here
  `4484EC2E…8460E23C`. The tool calls this `SIGNER_FPR`; when a primary key
  signs directly there is no field 10, and the tool sets `SIGNER_FPR` to the
  signing fingerprint.
- The tool's comparison: the `--expected-fingerprint` value must equal
  **either** `SIGNING_FPR` or `SIGNER_FPR` (upper-case, 40 hex). In the demo,
  expecting the primary produced `EXPECTED_FPR: 4484EC2E…8460E23C (primary)`
  and `SIGNATURE: VALID`; expecting the subkey produced a pass marked
  `(signing subkey)`.

This is the M11.0 documented policy: a user pins the long-lived primary
identity, while an operator may pin the specific signing subkey. The S6/S7
cases prove that neither form weakens the check: a fingerprint from any other
key, primary or subkey, is rejected.

**No implementation change was needed, and none was made.**

## 5. Expiry testing method and classification

Two genuinely expired states were produced. No `--faked-system-time`, no
system clock change, no `--ignore-time-conflict`.

### E1 — real key expiry (`EXPKEYSIG`), classification **REAL**

1. Create an Ed25519 key whose expiry is an ISO timestamp **30 seconds** in the
   future (`--quick-generate-key … ed25519 sign <UTC timestamp>`).
2. Create a manifest for a candidate copy and sign it while the key is valid.
3. Verify before expiry → PASS (E1b), and record `expiry_epoch` from the `pub`
   record (field 7).
4. Poll the wall clock until `expiry_epoch + 2`.
5. Assert GnuPG emits `EXPKEYSIG` for that signature (E1c).
6. Assert the tool rejects it with exit 1 (E1d).

Observed: `EXPKEYSIG` emitted; tool exit 1. The positive and negative sides are
both observed in the same run, so the failure is attributable to the expiry.

### E2 — real signature expiry (`EXPSIG`), classification **REAL**

1. Create a non-expiring Ed25519 key.
2. Create the manifest, then sign it with `gpg --default-sig-expire seconds=30`
   (GnuPG accepts `seconds=`; the generated packet says
   `sig expires after 0h0m`).
3. Verify immediately → PASS (E2b).
4. Poll the wall clock for 33 s from signing.
5. Assert GnuPG emits `EXPSIG` (E2c).
6. Assert the tool rejects it with exit 1 (E2d).

Note: the tool has no signature-expiry option, so E2 signs with `gpg`
directly. Only the verification path is under test, which is the path a user
runs.

### N19 — simulated expiry, classification **SIMULATED**

Kept unchanged in behavior: the key is created with `--faked-system-time
20240101T000000` and a 90-day life, and signed with `--faked-system-time
20240301T000000`. GnuPG's expiry arithmetic still uses the real clock, so the
status is real, but the fixture's timestamps are fabricated. It is labelled
`N19 SIMULATED expired signing key` and is never reported as real.

## 6. Revocation testing method and classification

Classification: **REAL**. No faked time and no hand-made key material.

1. Generate a disposable Ed25519 key in an isolated `0700` home.
2. GnuPG writes the key's own revocation certificate to
   `openpgp-revocs.d/<FPR>.rev` at creation. The certificate is kept in the
   temporary home, never in the repository.
3. Create a manifest for a candidate copy and sign it (`sign-manifest`).
4. Verify **before** revocation → PASS (`N19b REAL: signature valid before
   revocation`). This proves the fixture is good.
5. Import the revocation certificate (after removing the protective leading
   `:` that GnuPG writes).
6. Assert GnuPG emits `REVKEYSIG` for the pre-existing signature (`N19b REAL:
   GnuPG emits REVKEYSIG`).
7. Assert the tool rejects the same signature with exit 1.

All four assertions pass in both environments.

**Intentional behavior, now confirmed and documented:** a signature that was
valid when it was made is rejected after the key is revoked. This follows from
GnuPG's revocation semantics and is the desired outcome for a release tool: if
the key is compromised, earlier signatures can no longer be trusted. Users
must see the revocation and switch to the replacement key (see
`M11_1_SIGNING_AND_VERIFICATION.md`, Part F).

## 7. Original environment regression results

Environment A, command `bash packaging/release/test-nexus-release.sh`:

| Metric | Value |
|---|---|
| Total assertions | 66 |
| Passed | 66 |
| Failed | 0 |
| Skipped | 0 |
| Exit status | 0 |
| Result line | `RESULT: PASS` |
| Candidate checksum before/after | `92a4b9ee…4214` / `92a4b9ee…4214` |

All 42 M11.1 assertions are still present (P1–P5, P7, N1–N20), plus 24 new
ones. Nothing was removed except the conditional P6 block, which the S group
replaces with an unconditional test.

Example run evidence:

```
EVIDENCE subkey VALIDSIG: [GNUPG:] VALIDSIG A25FE66D27F8508C57CF2728F2C89E3CA0E7E143 2026-12-13 1797175632 0 4 0 22 10 00 435A0DCEBB23D2035AF85222B48EC95167F0E648
== summary: 66 passed, 0 failed, 0 skipped ==
RESULT: PASS
```

## 8. Independent environment regression results

Environment B: Docker container from the **existing local** `ubuntu:24.04`
image, repository mounted read-only at `/src`, `gnupg` and `python3` installed
inside the throw-away container.

| Metric | Value |
|---|---|
| Distribution | Ubuntu 24.04.5 LTS |
| Architecture | x86_64 |
| GnuPG | 2.4.4 |
| Python | 3.12.3 |
| Command | `bash nexus/packaging/release/test-nexus-release.sh` (from `/src`) |
| Total assertions | 66 |
| Passed | 66 |
| Failed | 0 |
| Skipped | 0 |
| Suite exit | 0 |
| Container exit | 0 |
| Result line | `RESULT: PASS` |

Example run evidence:

```
EVIDENCE subkey VALIDSIG: [GNUPG:] VALIDSIG 5B6C3535243A0B86F16FF6F842C44E3AA0FEBFD3 2026-12-13 1797175910 0 4 0 22 10 00 D672A4447576D75C1B586CC5D29023F0D9B21731
== summary: 66 passed, 0 failed, 0 skipped ==
RESULT: PASS
```

The complete suite ran; no case was omitted or filtered. The only
environment-specific adaption was installing GnuPG and Python inside the
container, because the base image ships neither.

## 9. Test-key cleanup

- Each suite run creates its keys under one `mktemp -d` tree with mode `0700`
  and removes the whole tree on exit (`trap … EXIT INT TERM`).
- After both runs: `ls -d /tmp/nexus-m11-1-tests.*` → 0 entries;
  `find /tmp -maxdepth 3 -name pubring.kbx` → 0 entries.
- Four stale key homes from M11.1 manual probes (`/tmp/tmp.EIN2ndPOJT/…`,
  `/tmp/tmp.X8oYL2i6Gn/…`, `/tmp/tmp.ufaxw3IuQr/…`) were found and deleted
  during this phase. They contained disposable test keys only.
- No private key, revocation certificate or keyring was written into the
  repository. The suite's own check (`no private key material in packaging/`)
  passes.
- The container was removed by `--rm`; `docker ps -a --filter name=m1111`
  lists no container.

## 10. Artifact checksum preservation

| Artifact | Before | After |
|---|---|---|
| `nexus-desktop_0.1.0-1_amd64.deb` | `e29d5d25…f1a28a` | `e29d5d25…f1a28a` |
| `nexus-desktop_0.1.0-2_amd64.deb` | `c615180c…64b1cc` | `c615180c…64b1cc` |
| `nexus-desktop_0.1.0-3_amd64.deb` | `aed13743…6f2062` | `aed13743…6f2062` |
| `nexus-desktop_0.1.0-4_amd64.deb` | `92a4b9ee…a354214` | `92a4b9ee…a354214` |

Every signing and adversarial case used a copy under `/tmp`. The candidate was
never signed, never rebuilt and never modified, and no test signature or
manifest was written beside it.

## 11. Remaining limitations

1. **Same physical machine.** Environment B is a different distribution,
   GnuPG minor version and Python version, but it runs on the same host kernel.
   It is not a separate physical machine or a separate network.
2. **Wall-clock dependency.** E1 and E2 need about 30 s each and use a 30 s
   margin. A machine pause longer than that between signing and the pre-expiry
   check would fail E1b/E2b (fail-closed, but noisy). The new cases add about
   65 s of deliberate waiting (30 s + 33 s) on top of the M11.1 runtime.
3. **GnuPG versions covered:** 2.4.4 and 2.4.8 only. Not tested on GnuPG 2.2
   (Ubuntu 22.04) or on a non-Linux system.
4. **Signature expiry uses `gpg` directly.** The tool has no signature-expiry
   option, so E2 tests the verification path only. This is the path users run.
5. **Long key ID ambiguity** (16-hex selectors matching two keys) is handled in
   code but not tested, because constructing a collision with real keys is not
   practical.
6. **No human second review.** A second person has still not read the code
   (see `M11_1_1_SECURITY_REVIEW.md` §7).
7. **No release key, no publication, no builds.** Unchanged from M11.1 by
   design.

## 12. Final Git state

| Item | Value |
|---|---|
| HEAD | `263a7e8cd44f26f1ae7a1367f7ea69d518321545` (unchanged) |
| Branch | `feat/phase-1-foundation` |
| Staged | 0 |
| Unstaged tracked | 25 |
| Untracked (porcelain / `-uall`) | 86 / 853 (84 / 851 at start + the two new reports) |
| Tags | none |
| Commits, pushes, stashes, resets, rebases | none |
| Modified tracked files | none |
| New files | the two M11.1.1 reports (the test script is an untracked file inside the already-untracked `nexus/packaging/`) |
| `audit/` | untouched |
| Artifacts | identical to §10 |
| Tool | `adbedfc1…` (unchanged) |
| Test suite | `7813380e…` |

## 13. Gate

**PASS — SIGNING VERIFICATION HARDENING VERIFIED.**

- Automated subkey coverage: 14 assertions, all pass, both environments.
- Expiry: genuine `EXPKEYSIG` and genuine `EXPSIG`, produced with the real
  clock; positive and negative sides observed in the same runs.
- Revocation: genuine revocation certificate, `REVKEYSIG` observed, valid
  pre-revocation signature rejected afterwards.
- Two environments: Ubuntu 26.04.1 / GnuPG 2.4.8 / Python 3.14.4 and Ubuntu
  24.04.5 / GnuPG 2.4.4 / Python 3.12.3, full suite, 66/66, exit 0.
- The tool is unchanged; every M11.1 guarantee still holds.

The limitations in §11 do not affect the claims above and are recorded rather
than hidden.

M11.2 is not started.
