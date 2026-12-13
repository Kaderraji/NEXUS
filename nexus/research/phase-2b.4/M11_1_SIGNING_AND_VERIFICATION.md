# M11.1 — Signing and Verification: Practical Procedure

This document gives the commands for the M11.1 workflow. It separates **test
procedures** (disposable keys, no release meaning) from the **production
procedure** that M11.4 will use.

> **Status.** No NEXUS release key exists. No NEXUS artifact has been signed.
> Every signature produced with the commands in Part A is a test signature and
> must never be presented as an official one.

The tool is `packaging/release/nexus-release` (Python 3, standard library plus
GnuPG). Exit codes: `0` success, `1` verification failed, `2` usage error.

---

## Part A — Test procedure (disposable key)

### A1. Create an isolated test key

```sh
export TESTHOME=$(mktemp -d)
chmod 700 "$TESTHOME"

gpg --homedir "$TESTHOME" --batch --no-tty --pinentry-mode loopback \
    --passphrase '' \
    --quick-generate-key \
    "NEXUS Test Key (TEST ONLY, NOT A RELEASE KEY) <test@example.invalid>" \
    ed25519 sign 0

export TESTFPR=$(gpg --homedir "$TESTHOME" --batch --with-colons --list-keys |
  awk -F: '$1=="fpr"{print $10; exit}')
echo "$TESTFPR"
```

The fingerprint is new on every run. Never publish it.

### A2. Work on copies, never on the historical candidate

```sh
mkdir -m 700 /tmp/release-test
cp nexus/target/deb/nexus-desktop_0.1.0-4_amd64.deb /tmp/release-test/
```

### A3. Create the manifest

```sh
./packaging/release/nexus-release create-manifest --directory /tmp/release-test
```

Writes `/tmp/release-test/SHA256SUMS`, sorted, one entry per artifact. Select
artifacts explicitly if the directory holds anything else:

```sh
./packaging/release/nexus-release create-manifest \
  --directory /tmp/release-test \
  --artifact nexus-desktop_0.1.0-4_amd64.deb
```

An existing `SHA256SUMS` is refused. `--overwrite` replaces it.

### A4. Sign the manifest with the explicit test key

```sh
./packaging/release/nexus-release sign-manifest \
  --manifest /tmp/release-test/SHA256SUMS \
  --signing-key "$TESTFPR" \
  --gpg-home "$TESTHOME"
```

Writes `/tmp/release-test/SHA256SUMS.asc` and verifies its own output. There is
no default key: without `--signing-key` the command fails with exit 2.

### A5. Export the public key for the "user" side

```sh
gpg --homedir "$TESTHOME" --batch --armor --export "$TESTFPR" \
  > /tmp/release-test/nexus-test-key.asc
gpg --show-keys --with-fingerprint /tmp/release-test/nexus-test-key.asc
```

The printed fingerprint must equal `$TESTFPR`. This is the step that makes the
fingerprint, not the key file, the trust anchor.

### A6. Verify as a user would

```sh
./packaging/release/nexus-release verify-release \
  --directory /tmp/release-test \
  --manifest /tmp/release-test/SHA256SUMS \
  --signature /tmp/release-test/SHA256SUMS.asc \
  --public-key /tmp/release-test/nexus-test-key.asc \
  --expected-fingerprint "$TESTFPR"
```

Expected output:

```
SIGNER: NEXUS Test Key (TEST ONLY, NOT A RELEASE KEY) <test@example.invalid>
SIGNER_FPR: <primary fingerprint>
SIGNING_FPR: <fingerprint that made the signature>
EXPECTED_FPR: <primary fingerprint> (primary)
SIGNATURE: VALID
CHECKSUMS: VALID (1 artifact)
RESULT: PASS
```

The same check without the tool, using only standard utilities:

```sh
cd /tmp/release-test
gpg --show-keys --with-fingerprint nexus-test-key.asc   # read the fingerprint
gpg --import nexus-test-key.asc                          # into a scratch home
gpg --verify SHA256SUMS.asc SHA256SUMS                   # signature over the list
sha256sum -c SHA256SUMS                                  # each file against the list
```

### A7. Clean up test material

```sh
gpgconf --homedir "$TESTHOME" --kill all 2>/dev/null
rm -rf "$TESTHOME" /tmp/release-test
```

Deleting the test key makes every test signature unverifiable, which is
intended.

---

## Part B — Reading the result correctly

`SIGNATURE: VALID` means: the manifest was signed by the key whose full
fingerprint equals the one you supplied. Nothing more.

`CHECKSUMS: VALID` means: every file listed in the manifest is present and has
the listed SHA-256, and no listed name is a symlink or a path outside the
directory.

`RESULT: PASS` appears only when both are true. A valid signature over a
manifest that lists a modified file still fails, and a matching checksum
without a valid signature also fails.

`SIGNATURE: VALID` does **not** mean the file is safe, the build is
reproducible, or the uploader is honest. It means one key holder vetted this
list.

---

## Part C — Handling a failed verification

| Message | Meaning | Action |
|---|---|---|
| `SIGNATURE: FAILED (signature is invalid (BADSIG))` | The manifest or the signature changed after signing | Delete both, download again |
| `SIGNATURE: FAILED (public key ... is not in the keyring)` | The key file you supplied is not the signer | Get the published key; check the fingerprint out of band |
| `SIGNATURE: FAILED (the signing key has expired)` | Key past its expiry | Ask the maintainer for a re-signed release |
| `SIGNATURE: FAILED (the signing key is revoked)` | Key withdrawn | Do not install; the key holder may be compromised |
| `SIGNATURE: FAILED (valid but from an unexpected key)` | You pinned a different fingerprint | Re-check the fingerprint you were given |
| `CHECKSUMS: FAILED (missing ...)` | A listed file is absent | Re-download the complete asset set |
| `CHECKSUMS: FAILED (checksum mismatch ...)` | File bytes differ from the list | Delete the file; do not install |
| `CHECKSUMS: FAILED (duplicate entry ...)` | The manifest is malformed or tampered | Treat the whole release as suspect |
| `error: ... (exit 2)` | Wrong command line | Fix the invocation; no check was made |

A failed check means: do not install, keep the evidence, tell the maintainer.
Never "retry until it passes".

---

## Part D — Production procedure (not yet authorized)

Differences from Part A, to be implemented in M11.4:

1. The signing key is the offline release key from M11.3. It is never generated
   or stored on the build machine and never in CI secrets.
2. The release machine is offline. YubiKey or an encrypted offline home; the
   passphrase never appears on a command line.
3. The artifact set is the one produced from the tagged commit, with the
   provenance record from M11.2.
4. Asset names are fixed: the `.deb`, `SHA256SUMS`, `SHA256SUMS.asc` and the
   public key file.
5. Signature and checksums are verified again on a second machine before
   publication.
6. Publication happens only after the approval in the M11.0 proposal, with
   release immutability enabled first.

Production signing command shape (same tool, real key):

```sh
./packaging/release/nexus-release create-manifest --directory "$RELEASE_DIR"
./packaging/release/nexus-release sign-manifest \
  --manifest "$RELEASE_DIR/SHA256SUMS" \
  --signing-key "$RELEASE_KEY_FPR" \
  --gpg-home "$OFFLINE_GNUPGHOME"
```

---

## Part E — Fingerprint authentication

The fingerprint is the only trust anchor. Before the first verification:

1. Read the fingerprint from a channel you trust: the project page, a signed
   announcement, or the maintainer directly — not the same download that
   carried the `.deb`.
2. Compare the whole 40 hex digits. Do not compare the last 8.
3. Confirm that the key file's fingerprint (`gpg --show-keys
   --with-fingerprint`) matches.
4. Only then run `verify-release` with `--expected-fingerprint`.

The tool does not consult the web of trust and does not fetch keys from a
keyserver (`--no-auto-key-retrieve`), so a missing key is a failure, not a
silent download.

---

## Part F — Rotation, revocation, compromise

### Rotate the signing key

1. Create the new key offline, keep the old public key published.
2. Publish the new fingerprint in the release notes, the key asset and the
   README, all at once.
3. Sign the first release under the new key; state in the notes that the old
   key is retired but not revoked.
4. Old signatures remain verifiable with the old public key. Keep it archived.

Rotation is planned and announced; users must see it before it matters.

### Revoke a key

1. Keep the revocation certificate (created at key creation) offline and
   separate from the key.
2. Import the certificate, export the revoked key, publish it and announce it.
3. Re-sign the affected release with the replacement key and bump the package
   version. Do not overwrite the old assets; release immutability forbids it
   anyway.

### Respond to a compromised key

1. Revoke first, explain second. The revocation is what stops the damage.
2. Announce on every channel used to publish the fingerprint.
3. Treat every artifact signed with the key as suspect, including older ones
   that were fine: an attacker with the key could have signed anything.
4. Rebuild and re-sign from a known-good commit, publish a new version, and
   never reuse the compromised version number.

---

## Part G — What each layer proves

| Check | Proves | Does not prove |
|---|---|---|
| SHA-256 matches the manifest | The bytes are the bytes that were listed | Who listed them |
| Signature over the manifest is valid | A key holder signed this list | The key belongs to the project |
| Fingerprint matches the published one | The signature came from the expected key | The build is reproducible or free of backdoors |
| `dpkg --verify` after install | Installed files match the package | The package came from an honest build |

Each layer depends on the one before it. Only the fingerprint, obtained out of
band, ties the chain to a person.
