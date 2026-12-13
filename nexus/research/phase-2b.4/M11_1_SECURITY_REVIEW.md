# M11.1 — Security Review: Artifact Signing and Verification Foundation

Scope: `packaging/release/nexus-release` and its test harness, as delivered by
M11.1. This is a review of the tool's own security behavior, not of NEXUS the
application.

Method: read the implementation, run the 42-case suite, and check each claimed
control against the code path that enforces it. Claims below state what was
observed. Nothing here is a penetration test, and nothing was reviewed by a
second person.

---

## 1. Threats addressed

| # | Threat | Control | Evidence |
|---|---|---|---|
| T1 | A download is altered in transit or on a mirror | SHA-256 over every artifact, checked against the manifest | N1, N2b |
| T2 | The manifest is altered after signing | Detached signature verified before the manifest is used | N2, N3, N3b |
| T3 | A valid signature comes from a look-alike or attacker key | Expected full fingerprint is mandatory and compared with both signing and primary fingerprints | N4, N15 |
| T4 | A key is expired or revoked | GnuPG status `EXPKEYSIG`, `REVKEYSIG`, `EXPSIG` each fail the run | N19, N19b |
| T5 | An attacker adds or removes files from a signed manifest | Duplicate, missing, unexpected and empty checks; optional exact expected set | N5, N6, N7, N11 |
| T6 | A manifest entry reaches outside the artifact directory, or follows a symlink | Filenames restricted to one path component from a strict character set; `lstat` rejects symlinks; realpath must stay inside the directory | N8, N9, N10, N10b |
| T7 | Filename tricks make the manifest mean two things | No escaping, no `./`, no whitespace, no control characters, exactly two spaces; ambiguous lines are rejected, never guessed | N8, N17, N17b |
| T8 | A verification step silently succeeds with a partial result | Signature and checksum results are independent; `RESULT: PASS` only when both pass | N1, N2b |
| T9 | Signing picks the wrong key by default | Key selector is mandatory and must be a full fingerprint or long key ID present in the isolated home; ambiguity is a failure | N14, N20 |
| T10 | A prompt or a keyserver call turns verification into an interactive or network event | `--batch --no-tty --pinentry-mode error --no-auto-key-retrieve`; GnuPG's exit and status are both checked | suite runs non-interactively; status parsing in `verify_signature` |
| T11 | An existing output is silently replaced | Refusal without `--overwrite`; `--yes` passed to gpg only after the tool's own check | N16, N16b, N16c |
| T12 | A private key leaks into the repository or the log | No key generation or export to the repo; no private material printed; suite greps `packaging/` for private blocks | "no private key material in packaging/" case |

## 2. Threats not addressed

| # | Threat | Why out of scope | Where it belongs |
|---|---|---|---|
| U1 | Signing key theft or misuse | No key management exists yet | M11.3 (offline key), owner procedure |
| U2 | Compromised build machine | The tool signs a manifest, not a build | M11.2 provenance, M11.9 reproducibility |
| U3 | Malicious or backdoored source code that builds cleanly | Signature says who signed, not what the code does | Code review, not packaging |
| U4 | Rollback to an older but validly signed release | No update client, no metadata with version constraints | M11.0 downgrade policy; future update design |
| U5 | Replay of a signed manifest with different files that happen to match | Not possible: manifest names and hashes are explicit | — (covered by T5) |
| U6 | GitHub account takeover, asset replacement on the release page | Hosting side; immutability is a GitHub setting | M11.7 checklist |
| U7 | A user who ignores the fingerprint and trusts any key file | Social, not technical | Documentation, M11.4 |
| U8 | Local clock tampering defeating expiry checks | Signature validity dates come from the local clock | System trust |
| U9 | Denial of service: deleting files, corrupting a manifest | Availability is not a security goal here | — |
| U10 | Side channels in Python or GnuPG | Out of scope | — |

## 3. Trust boundaries

```
 signer (offline key)
        |  detached signature over SHA256SUMS
        v
 SHA256SUMS  --- one-way --->  artifact files (.deb)
        ^
        |  expected full fingerprint, supplied out of band
   verifying user
```

Four boundaries:

1. **Signer → manifest.** The signature covers the manifest bytes only. Every
   digest in it is trusted only because the signature is valid and the key is
   the expected one.
2. **Manifest → artifact.** The checksum binds the file bytes to the list. It
   proves nothing about who wrote the list.
3. **User → fingerprint.** The tool accepts a fingerprint on the command line.
   It cannot know whether the user obtained it honestly. This is the weakest
   link and is deliberately left to the human procedure.
4. **Tool → system.** The tool trusts `gpg` and the Python interpreter on the
   verifying machine. It does not trust the artifact directory: every name is
   validated, every file is `lstat`ed, and every path is resolved before use.

The tool does not use the web of trust. A key is "trusted" only by fingerprint
equality, so an imported key that is neither signed nor trusted by anyone still
verifies — and that is the intended, explicit design.

## 4. Key-handling assumptions

- The private key never leaves the isolated GnuPG home named by `--gpg-home`.
  The tool passes that home explicitly and never reads `~/.gnupg`.
- Signing keys are selected by full fingerprint. User IDs and e-mail addresses
  are rejected so GnuPG cannot choose by pattern.
- `--pinentry-mode error` means a key that needs an interactive passphrase
  fails instead of prompting. Production signing must therefore use an
  agent/card or an unprotected offline key, and that decision is M11.3's.
- The tool never exports, copies, prints or logs secret material. It prints
  the user ID and fingerprints only.
- Verification needs only public material. `--keyring` and `--public-key`
  paths never touch a secret key; the `--gpg-home` form may contain one, and
  the tool makes no promise about that home's contents.
- The test keys are disposable, are created in `0700` temporary directories,
  are never committed, and are removed with the temporary tree.
- The tool assumes the keyring it is given is the intended one. It cannot
  detect a malicious public key file; the fingerprint comparison is what makes
  that irrelevant for acceptance.

## 5. Path and filename protections

- Manifest names must match `^[A-Za-z0-9][A-Za-z0-9._+~-]{0,199}$`. This
  excludes `/`, `\`, whitespace, `.`/`..`, leading dots, control characters,
  and non-ASCII.
- The manifest line must be exactly `<64 lowercase hex><two spaces><name>`. A
  leading `\` (sha256sum escaping), a ` *` binary marker, CR, NUL, invalid
  UTF-8 and extra fields are all rejected.
- Duplicate names are rejected. A name equal to the manifest or signature
  basename is rejected (a manifest cannot list itself).
- Before hashing, each artifact is `lstat`ed: a symlink or non-regular file is
  a verification failure.
- `os.path.realpath` of each artifact must stay inside the artifact directory,
  and its parent must be that directory.
- Manifest creation refuses an output path outside the artifact directory, and
  refuses to list any symlink found in the directory.
- No shell is involved: GnuPG and file operations receive argument lists, so
  a filename with metacharacters cannot become a command. (Such names are
  rejected anyway.)
- Writes are atomic: temp file in the same directory, `fsync`, `rename`. A
  failed run cannot leave a half-written manifest at the final path.

Residual path risk: a race between `lstat`/realpath and `open` (TOCTOU). A
local attacker who can write to the artifact directory could swap a file
between the check and the hash. The directory is the user's own download
folder, so the practical impact is limited, and the fix (open then `fstat`)
would not change the outcome for an attacker who controls both files.

## 6. Fail-closed guarantees

Every observed failure returned nonzero and printed a reason:

1. **Exit codes.** `0` only on full success; `1` verification failure; `2`
   usage/configuration error. There is no success value for a partial check.
2. **No partial pass.** A signature failure prints
   `CHECKSUMS: NOT CHECKED (signature failed)` and returns 1 without parsing
   the manifest.
3. **GnuPG exit status and status lines are both required.** A valid status
   line with a nonzero exit, or the reverse, fails.
4. **No implicit key.** Missing `--signing-key` is exit 2. A key ID that is
   absent or ambiguous in the home is a failure, and no signature is written.
5. **No implicit trust.** Missing `--expected-fingerprint` is exit 2. A
   signature from any other key is failure T3.
6. **No implicit key source.** `verify-release` requires exactly one of
   `--keyring`, `--public-key`, `--gpg-home`; none is a usage error. Two is
   also an error.
7. **No overwrite by default.** Manifest and signature outputs are refused if
   present, and the check happens before gpg runs.
8. **Inputs are never modified.** The only writes are the two output paths.
9. **Unexpected exceptions** propagate and make Python exit nonzero (with a
   traceback). This is noisy but not fail-open.
10. **Empty inputs fail.** An empty manifest, a missing signature and an empty
    artifact are each an error.

One deliberate exception to "exit 2 means the tool is misconfigured": an unsafe
filename inside a signed manifest is a *verification* failure (exit 1), because
the manifest is attacker-reachable input, not a user mistake.

## 7. Remaining security risks

| # | Risk | Severity | Note |
|---|---|---|---|
| R1 | Single signing key, single holder | High | One theft or mistake compromises every signature |
| R2 | No reproducible builds | Medium | A valid signature over a non-reproducible build cannot be checked by a third party |
| R3 | Test coverage is one GnuPG version, one host | Medium | Status line formats and `--pinentry-mode` behavior were not re-tested on another version |
| R4 | Subkey path not in the default suite | Low | Exercised manually; a subkey-bearing key should be added |
| R5 | Expired/revoked cases use simulated state | Low | Real status codes, artificial time and a generator-produced revocation |
| R6 | TOCTOU in the artifact directory | Low | Requires local write access; see §5 |
| R7 | Python 3 required on the verifying machine | Low | A pure `sha256sum`/`gpg` recipe is documented as the fallback |
| R8 | Signature file mode is chosen by GnuPG | Low | The manifest is `0644`; signatures are public data, so this matters little |
| R9 | Local clock decides expiry | Low | A wrong clock can reject or accept an expired key |
| R10 | No second-person review | High for a release tool | See §8 |

R1 and R10 are the reasons the gate is CONDITIONAL, not PASS.

## 8. Recommendation for independent review

Before this tool signs anything that other people trust:

1. **Second-person code review** of three functions: `read_manifest` (manifest
   parsing), `verify_signature` (GnuPG status parsing) and `sign_with_key`
   (key selection and overwrite handling). These are where a fail-open bug
   would live.
2. **Run the suite on the offline signing machine** and record its GnuPG and
   Python versions. Treat a different GnuPG output format as a stop condition,
   not a patch to the parser.
3. **Add a subkey-bearing key** to the suite so the primary/subkey comparison
   is tested by default.
4. **Rehearse the user procedure on a clean machine** with the files from
   M11.4, including one deliberate failure, and keep the transcript.
5. **Review the release checklist** that surrounds the tool: who builds, who
   signs, who verifies, who publishes, and what stops the process at each step.

Until those are done, the correct statement is: the workflow is implemented,
it fails closed under the tests in this milestone, and it has not yet been
used to sign or verify an official NEXUS release.
