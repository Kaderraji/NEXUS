# M11.1.1 — Security Review Update

Supersedes nothing. This document **adds** to
`M11_1_SECURITY_REVIEW.md` (SHA-256 `0eb73f99…9005df4`) and
`M11_1_EXECUTION_REPORT.md` (`5278cde5…2759f9`), which stay unchanged as the
historical record of M11.1. Where the two disagree, this document is newer;
where this document is silent, M11.1 still stands.

Scope: the unchanged release tool `packaging/release/nexus-release`
(`adbedfc1…ef6c3`) and the extended test suite
`packaging/release/test-nexus-release.sh` (`7813380e…04c31`).

The implementation was **not** modified in this phase. Every statement below
is about evidence, not new code.

---

## 1. Signer identity verification

**Assessment: unchanged and now better evidenced.**

The identity decision is made from `VALIDSIG`, not from `GOODSIG` or from a
trust calculation:

- `VALIDSIG` field 1 = the key that made the signature;
- `VALIDSIG` field 10 = the primary key, when a subkey signed;
- the expected fingerprint must equal one of them, case-normalised, 40 hex;
- no expected fingerprint is a usage error (exit 2);
- a valid signature from any other key is a verification failure (exit 1).

New observation worth recording: `GOODSIG` reports the **long key ID of the
signing subkey**, not the primary. A verifier that compared `GOODSIG`'s ID
would be wrong twice: it would reject a correct primary pin, and it would
accept a subkey of a different key. The tool uses `GOODSIG` only for the
displayed user ID. Confirmed by S2b/S2c and the S6/S7 rejection cases.

Evidence: S2–S8 in both environments, including a valid signature from an
unrelated key's subkey rejected for the expected signer (S7b).

## 2. Primary and subkey behavior

**Assessment: explicit, documented, and tested.**

| Expected fingerprint | Accepted | Reason |
|---|---|---|
| Signing key's primary | Yes | The primary identity is what a user pins; it certifies the subkey binding |
| The signing subkey itself | Yes | An operator may pin the operational signing key |
| Any other primary | No | S6b |
| Any other subkey | No | S6c, S7b |
| Absent | No (exit 2) | S8 |

The policy was already in the M11.0 design and in `M11_1_SECURITY_REVIEW.md`
§3; it was not changed to make a test pass. Before this phase the subkey path
was verified by hand and was a stated test gap (M11.1 §10 item 3, R4). It is
now automated and runs in both environments.

No ambiguity was found that would require a policy change. Pinning the primary
remains the recommended form; pinning the subkey is allowed but must be
announced, because it breaks silently when the signer rotates the subkey.

## 3. Expiry and revocation

**Assessment: materially stronger. Both states are now genuine, not simulated.**

### Expiry

- `EXPKEYSIG` and `EXPSIG` were previously only reachable through fabricated
  timestamps (M11.1 N19) or not tested at all.
- Now: a key with an ISO expiry 30 s ahead, and a signature with
  `--default-sig-expire seconds=30`, are both allowed to expire against the
  real clock. Pre-expiry acceptance and post-expiry rejection are both
  observed in the same run, plus the raw status line.
- The tool maps `EXPKEYSIG`, `EXPSIG`, `REVKEYSIG` and `ERRSIG` to distinct
  failures. That mapping is now exercised by real states.

No `--faked-system-time`, no clock change, no `--ignore-time-conflict`. The
simulated N19 case remains, clearly labelled SIMULATED, and is never reported
as a real key state.

Residual risk: verification of expiry depends on the verifier's clock. A
verifier with a wrong clock can reject a fresh signature or accept an expired
one. This is inherent to offline verification and is unchanged by this phase.

### Revocation

- The revocation certificate is the one GnuPG generates for the disposable key
  at creation; it is imported after a valid signature exists.
- The pre-revocation signature verifies (proving the fixture), `REVKEYSIG` is
  emitted, and the same signature is then rejected.
- This is intentional: revocation invalidates historical signatures so that a
  stolen key cannot keep old releases trusted.

Residual risk, worth stating plainly: revocation only takes effect for a
verifier that **imports the updated key**. A user who keeps the old public key
and never refreshes it will keep accepting signatures from the revoked key.
The tool cannot fix that; the release notes must tell users to update the key
file when a revocation is announced.

## 4. Fail-closed guarantees

**Assessment: unchanged in code, now re-verified in two environments.**

The M11.1 list (execution report §9, security review §6) is intact. The new
cases add:

| Guarantee | New evidence |
|---|---|
| Expired key rejected | E1d, real `EXPKEYSIG` |
| Expired signature rejected | E2d, real `EXPSIG` |
| Revoked key rejected | N19b, real `REVKEYSIG` |
| Subkey signature cannot skip the signer check | S8, exit 2 |
| Foreign subkey cannot satisfy the signer check | S7b, exit 1 |
| Results still separated | E1b passes, E1d fails on the same artifacts; checksum lines are unaffected |

No failure path was weakened, and no assertion was relaxed. The suite still
exits nonzero on any failure: the host run exited 1 while S1b was wrong during
development, which is how the field-index mistake was found.

## 5. Cross-environment behavior

**Assessment: consistent on the two versions tested; still a narrow sample.**

| | Environment A | Environment B |
|---|---|---|
| Distribution | Ubuntu 26.04.1 LTS | Ubuntu 24.04.5 LTS |
| GnuPG | 2.4.8 | 2.4.4 |
| Python | 3.14.4 | 3.12.3 |
| Assertions | 66 | 66 |
| Passed / failed / skipped | 66 / 0 / 0 | 66 / 0 / 0 |
| Exit | 0 | 0 |

The observable GnuPG behavior used by the tool (`VALIDSIG` field layout,
`GOODSIG`, `EXPKEYSIG`, `EXPSIG`, `REVKEYSIG`, `--status-fd`,
`--pinentry-mode error`, `--default-sig-expire seconds=`) was identical on
2.4.4 and 2.4.8.

Not covered: GnuPG 2.2 (Ubuntu 22.04), non-Linux systems, and a separate
physical host. The container shares the host kernel, so this is distribution
and userspace independence, not hardware independence.

## 6. Re-assessment of the M11.1 risk list

| # | M11.1 risk | Status after M11.1.1 |
|---|---|---|
| R1 | Single signing key, single holder | **Open.** Not addressable in a test phase; M11.3 decision |
| R2 | No reproducible builds | **Open.** M11.9 |
| R3 | One GnuPG version, one host | **Reduced.** 2.4.4 and 2.4.8, two distributions; still one kernel |
| R4 | Subkey path not in the suite | **Closed.** 14 automated assertions |
| R5 | Expiry/revocation used simulated state | **Closed.** Both are genuine; the simulated case is retained and labelled |
| R6 | TOCTOU in the artifact directory | **Open, unchanged.** Local write access required |
| R7 | Python required to verify | **Open, unchanged.** Fallback recipe documented |
| R8 | Signature file mode from GnuPG | **Open, cosmetic** |
| R9 | Local clock decides expiry | **Open, inherent** |
| R10 | No second-person review | **Open.** Still the main non-technical risk |

## 7. Remaining security assumptions

1. The verifier obtains the expected fingerprint from a channel they trust.
   Nothing in the tool can check that.
2. The verifier imports the current public key, including any revocation. An
   offline verifier with a stale keyring still accepts revoked-key signatures.
3. GnuPG on the verifying machine is not compromised. The tool parses its
   status output; a malicious `gpg` could report anything.
4. The artifact directory is not writable by an attacker during verification
   (see R6).
5. Wall-clock time is roughly correct.
6. The test suite's fixtures are not shipped as release material. They are not:
   every key lives in `/tmp` and is deleted, and the suite greps
   `packaging/` for private-key blocks.
7. Pinning the primary fingerprint is the recommended user practice; pinning a
   signing subkey is supported but more brittle across rotations.

## 8. Recommendation

The evidence gap that justified CONDITIONAL in M11.1 is closed for the claims
made: subkey behavior is automated, expiry and revocation are genuine, and the
suite passes in two distributions.

Before production use, still required:

1. A second person reads `read_manifest`, `verify_signature` and
   `sign_with_key` (R10).
2. The suite runs on the actual offline signing machine, with its GnuPG
   version recorded (R3).
3. The user procedure is rehearsed on a machine with no build outputs
   (M11.4/M11.6).
4. `M11_1_SIGNING_AND_VERIFICATION.md` gains a note that a revocation must be
   distributed with the key, and that stale keyrings defeat it.

Nothing in this review authorizes M11.2 or any production signing.
