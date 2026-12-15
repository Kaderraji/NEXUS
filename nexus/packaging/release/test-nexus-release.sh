#!/usr/bin/env bash
# Deterministic tests for packaging/release/nexus-release (M11.1).
#
# Disposable test keys and a deterministic test package fixture only.
# Everything is created in a temporary directory that is removed on exit. No
# real key, no repository file and no historical package is read or modified.
#
# Usage: bash packaging/release/test-nexus-release.sh
# Exit: 0 if every case passed, nonzero otherwise.

set -u
umask 077

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
TOOL="$HERE/nexus-release"
BUILD_DEB="$REPO/packaging/build-deb.sh"
FIXTURE_VERSION="0.1.0-9"
FIXTURE_ARCH="amd64"
FIXTURE_NAME="nexus-desktop_${FIXTURE_VERSION}_${FIXTURE_ARCH}.deb"
FIXTURE_SDE=1797156000

TMP=$(mktemp -d "${TMPDIR:-/tmp}/nexus-m11-1-tests.XXXXXX")
chmod 700 "$TMP"
cleanup() { rm -rf -- "$TMP"; }
trap cleanup EXIT INT TERM

for tool in dpkg-deb dpkg-shlibdeps gpg python3; do
  command -v "$tool" >/dev/null 2>&1 || {
    echo "error: $tool is required by this suite and is not installed" >&2
    exit 1
  }
done
[ -x /bin/true ] || { echo "error: /bin/true is missing" >&2; exit 1; }

PASSED=0
FAILED=0
SKIPPED=0
CASE_LOG="$TMP/cases.log"
: >"$CASE_LOG"

pass() { PASSED=$((PASSED + 1)); printf 'PASS  %s\n' "$1" | tee -a "$CASE_LOG"; }
fail() { FAILED=$((FAILED + 1)); printf 'FAIL  %s -- %s\n' "$1" "${2:-}" | tee -a "$CASE_LOG"; }
skip() { SKIPPED=$((SKIPPED + 1)); printf 'SKIP  %s -- %s\n' "$1" "${2:-}" | tee -a "$CASE_LOG"; }

# expect_ok NAME -- command...
expect_ok() {
  local name=$1; shift; [ "$1" = "--" ] && shift
  local out rc
  out=$("$@" 2>&1); rc=$?
  if [ "$rc" -eq 0 ]; then pass "$name"; else
    fail "$name" "expected exit 0, got $rc: $(printf '%s' "$out" | tail -3 | tr '\n' ' ')"
  fi
}

# expect_fail NAME EXPECTED_CODE -- command...
expect_fail() {
  local name=$1 code=$2; shift 2; [ "$1" = "--" ] && shift
  local out rc
  out=$("$@" 2>&1); rc=$?
  if [ "$rc" -eq 0 ]; then
    fail "$name" "expected exit $code, got 0"
  elif [ "$rc" -ne "$code" ]; then
    fail "$name" "expected exit $code, got $rc: $(printf '%s' "$out" | tail -2 | tr '\n' ' ')"
  else
    pass "$name (exit $rc)"
  fi
}

# status_contains HOME SIGNATURE MANIFEST KEYWORD
# True when GnuPG's machine-readable status contains KEYWORD for that signature.
status_contains() {
  gpg --homedir "$1" --batch --status-fd 1 --verify "$2" "$3" 2>/dev/null |
    grep -q "GNUPG:] $4"
}

# wait_until EPOCH -- poll until the wall clock passes EPOCH (bounded).
wait_until() {
  local target=$1 deadline
  deadline=$(( $(date +%s) + 180 ))
  while [ "$(date +%s)" -le "$target" ]; do
    [ "$(date +%s)" -ge "$deadline" ] && return 1
    sleep 1
  done
  return 0
}

# ---------------------------------------------------------------------------
# 0. Preconditions and disposable keys
# ---------------------------------------------------------------------------

echo "== M11.1 tool tests =="
echo "tool: $("$TOOL" --help 2>&1 | head -1 || true)"

# Self-contained deterministic package fixture. It is built inside the
# temporary directory with the repository packaging script, an explicit test
# version and architecture, a fixed SOURCE_DATE_EPOCH and a real executable
# payload. No ignored artifact from target/deb is used.
FIXTURE_DIR="$TMP/fixture-package"
mkdir -p "$FIXTURE_DIR"
if ! bash "$BUILD_DEB" --binary /bin/true --version "$FIXTURE_VERSION" \
    --arch "$FIXTURE_ARCH" --out "$FIXTURE_DIR" \
    --source-date-epoch "$FIXTURE_SDE" >"$TMP/fixture-build.log" 2>&1; then
  fail "build deterministic release fixture" "$(tail -2 "$TMP/fixture-build.log")"
  exit 1
fi
FIXTURE="$FIXTURE_DIR/$FIXTURE_NAME"
if [ ! -s "$FIXTURE" ]; then
  fail "build deterministic release fixture" "missing $FIXTURE_NAME"
  exit 1
fi
if [ "$(dpkg-deb -f "$FIXTURE" Package)" != "nexus-desktop" ] || \
   [ "$(dpkg-deb -f "$FIXTURE" Version)" != "$FIXTURE_VERSION" ] || \
   [ "$(dpkg-deb -f "$FIXTURE" Architecture)" != "$FIXTURE_ARCH" ]; then
  fail "deterministic release fixture metadata" "unexpected Package/Version/Architecture"
  exit 1
fi
FIXTURE_SHA=$(sha256sum "$FIXTURE" | awk '{print $1}')

# The generated fixture is the only candidate this suite reads. These checks
# guard its initial and final state.
BEFORE_SHA=$(sha256sum "$FIXTURE" | awk '{print $1}')
if [ "$BEFORE_SHA" = "$FIXTURE_SHA" ]; then
  pass "candidate checksum before tests"
else
  fail "candidate checksum before tests" "$BEFORE_SHA"
fi

KEY_HOME="$TMP/gnupg-primary"
mkdir -m 700 "$KEY_HOME"
gpg --homedir "$KEY_HOME" --batch --no-tty --pinentry-mode loopback --passphrase '' \
  --quick-generate-key "NEXUS Test Release Key (TEST ONLY, NOT A RELEASE KEY) <test@example.invalid>" \
  ed25519 sign 0 >"$TMP/keygen1.log" 2>&1 || {
  fail "generate test key 1" "$(tail -2 "$TMP/keygen1.log")"; exit 1; }

TEST_FPR=$(gpg --homedir "$KEY_HOME" --batch --with-colons --list-keys |
  awk -F: '$1=="fpr"{print $10; exit}')
echo "test key fingerprint: $TEST_FPR"

SECOND_HOME="$TMP/gnupg-secondary"
mkdir -m 700 "$SECOND_HOME"
gpg --homedir "$SECOND_HOME" --batch --no-tty --pinentry-mode loopback --passphrase '' \
  --quick-generate-key "NEXUS Second Test Key (TEST ONLY) <second@example.invalid>" \
  ed25519 sign 0 >"$TMP/keygen2.log" 2>&1
SECOND_FPR=$(gpg --homedir "$SECOND_HOME" --batch --with-colons --list-keys |
  awk -F: '$1=="fpr"{print $10; exit}')
if [ -z "$SECOND_FPR" ]; then
  fail "generate test key 2" "$(tail -2 "$TMP/keygen2.log")"
  exit 1
fi

# Bring the second secret key into the primary home so one keyring holds both.
gpg --homedir "$SECOND_HOME" --batch --pinentry-mode loopback --passphrase '' \
  --export-secret-keys "$SECOND_FPR" 2>"$TMP/export2.log" |
  gpg --homedir "$KEY_HOME" --batch --import >"$TMP/import2.log" 2>&1
gpg --homedir "$KEY_HOME" --batch --export >"$TMP/pub-both.gpg" 2>/dev/null
gpg --homedir "$KEY_HOME" --batch --armor --export >"$TMP/pub-both.asc" 2>/dev/null
if ! gpg --homedir "$KEY_HOME" --batch --with-colons --list-secret-keys |
     awk -F: '$1=="fpr"{print $10}' | grep -qx "$SECOND_FPR"; then
  fail "import test key 2 into the primary keyring" "$(tail -2 "$TMP/import2.log")"
  exit 1
fi
if gpg --homedir "$KEY_HOME" --batch --armor --export "$SECOND_FPR" 2>/dev/null |
     grep -q "BEGIN PGP PUBLIC KEY BLOCK"; then
  pass "both test keys present in one keyring"
else
  fail "both test keys present in one keyring" "key 2 not exported"
fi

EMPTY_HOME="$TMP/gnupg-empty"
mkdir -m 700 "$EMPTY_HOME"

# ---------------------------------------------------------------------------
# 1. Artifacts: copies only, never the historical candidate in place
# ---------------------------------------------------------------------------

ART="$TMP/artifacts"
mkdir -m 700 "$ART"
cp -- "$FIXTURE" "$ART/$FIXTURE_NAME"
printf 'release notes placeholder\n' >"$ART/notes.txt"

# ---------------------------------------------------------------------------
# Positive cases
# ---------------------------------------------------------------------------

expect_ok "P1 create manifest for multiple artifacts" -- \
  "$TOOL" create-manifest --directory "$ART"
expect_ok "P2 sign manifest with explicit test key" -- \
  "$TOOL" sign-manifest --manifest "$ART/SHA256SUMS" \
    --signature "$ART/SHA256SUMS.asc" --signing-key "$TEST_FPR" --gpg-home "$KEY_HOME"
expect_ok "P3 verify release with explicit expected fingerprint" -- \
  "$TOOL" verify-release --directory "$ART" --manifest "$ART/SHA256SUMS" \
    --signature "$ART/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"
expect_ok "P4 verify with an explicit expected artifact list" -- \
  "$TOOL" verify-release --directory "$ART" --manifest "$ART/SHA256SUMS" \
    --signature "$ART/SHA256SUMS.asc" --keyring "$TMP/pub-both.gpg" \
    --expected-fingerprint "$TEST_FPR" \
    --artifact "$FIXTURE_NAME" --artifact notes.txt
expect_ok "P5 verify with an armored public key file" -- \
  "$TOOL" verify-release --directory "$ART" --manifest "$ART/SHA256SUMS" \
    --signature "$ART/SHA256SUMS.asc" --public-key "$TMP/pub-both.asc" \
    --expected-fingerprint "$TEST_FPR"

# NEXUS-typical layout: one artifact, default manifest and signature names.
ONE="$TMP/one"
mkdir -m 700 "$ONE"
cp -- "$FIXTURE" "$ONE/$FIXTURE_NAME"
expect_ok "P7 single-artifact release end to end" -- bash -c '
  set -e
  "'"$TOOL"'" create-manifest --directory "'"$ONE"'" >/dev/null
  "'"$TOOL"'" sign-manifest --manifest "'"$ONE"'/SHA256SUMS" --signing-key "'"$TEST_FPR"'" --gpg-home "'"$KEY_HOME"'" >/dev/null
  "'"$TOOL"'" verify-release --directory "'"$ONE"'" --manifest "'"$ONE"'/SHA256SUMS" \
    --signature "'"$ONE"'/SHA256SUMS.asc" --gpg-home "'"$KEY_HOME"'" \
    --expected-fingerprint "'"$TEST_FPR"'" >/dev/null
'

# ---------------------------------------------------------------------------
# Negative cases
# ---------------------------------------------------------------------------

# N1 modified artifact after signing
N1="$TMP/n1"; mkdir -m 700 "$N1"
cp -- "$ART"/* "$N1"/ 2>/dev/null
printf 'x' >>"$N1/$FIXTURE_NAME"
expect_fail "N1 modified package after signing" 1 -- \
  "$TOOL" verify-release --directory "$N1" --manifest "$N1/SHA256SUMS" \
    --signature "$N1/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N2 modified manifest after signing
N2="$TMP/n2"; mkdir -m 700 "$N2"
cp -- "$ART"/* "$N2"/
sed -i '1s/^\(.\{60\}\)[0-9a-f]/\1f/' "$N2/SHA256SUMS"
expect_fail "N2 modified manifest after signing" 1 -- \
  "$TOOL" verify-release --directory "$N2" --manifest "$N2/SHA256SUMS" \
    --signature "$N2/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N2b correctly signed manifest with a wrong checksum: signature valid, checksum must fail
N2B="$TMP/n2b"; mkdir -m 700 "$N2B"
cp -- "$N1"/* "$N2B"/ 2>/dev/null
cp -- "$ART/SHA256SUMS.asc" "$N2B/"
"$TOOL" sign-manifest --manifest "$N2B/SHA256SUMS" \
  --signature "$N2B/SHA256SUMS.asc" --signing-key "$TEST_FPR" --gpg-home "$KEY_HOME" \
  --overwrite >/dev/null 2>&1
expect_fail "N2b valid signature over wrong checksum" 1 -- \
  "$TOOL" verify-release --directory "$N2B" --manifest "$N2B/SHA256SUMS" \
    --signature "$N2B/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N3 invalid detached signature
N3="$TMP/n3"; mkdir -m 700 "$N3"
cp -- "$ART"/* "$N3"/
python3 - "$N3/SHA256SUMS.asc" <<'PY'
import sys
path = sys.argv[1]
data = bytearray(open(path, "rb").read())
i = data.find(b"\n\n")
data[i + 40] ^= 0x01          # corrupt the armored body
open(path, "wb").write(data)
PY
expect_fail "N3 corrupted detached signature" 1 -- \
  "$TOOL" verify-release --directory "$N3" --manifest "$N3/SHA256SUMS" \
    --signature "$N3/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N3b truncated signature
N3B="$TMP/n3b"; mkdir -m 700 "$N3B"
cp -- "$ART"/* "$N3B"/
head -c 120 "$ART/SHA256SUMS.asc" >"$N3B/SHA256SUMS.asc"
expect_fail "N3b truncated signature" 1 -- \
  "$TOOL" verify-release --directory "$N3B" --manifest "$N3B/SHA256SUMS" \
    --signature "$N3B/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N4 signature from an unexpected key
N4="$TMP/n4"; mkdir -m 700 "$N4"
cp -- "$ART"/* "$N4"/
if "$TOOL" sign-manifest --manifest "$N4/SHA256SUMS" \
  --signature "$N4/SHA256SUMS.asc" --signing-key "$SECOND_FPR" --gpg-home "$KEY_HOME" \
  --overwrite >/dev/null 2>"$TMP/n4-sign.log"; then
  pass "N4 second-key signature produced"
else
  fail "N4 second-key signature produced" "$(tail -2 "$TMP/n4-sign.log")"
fi
expect_fail "N4 valid signature from an unexpected key" 1 -- \
  "$TOOL" verify-release --directory "$N4" --manifest "$N4/SHA256SUMS" \
    --signature "$N4/SHA256SUMS.asc" --keyring "$TMP/pub-both.gpg" \
    --expected-fingerprint "$TEST_FPR"

# N5 missing artifact
N5="$TMP/n5"; mkdir -m 700 "$N5"
cp -- "$ART"/* "$N5"/
rm -- "$N5/notes.txt"
expect_fail "N5 missing artifact" 1 -- \
  "$TOOL" verify-release --directory "$N5" --manifest "$N5/SHA256SUMS" \
    --signature "$N5/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N6 missing manifest entry
expect_fail "N6 missing manifest entry" 1 -- \
  "$TOOL" verify-release --directory "$ART" --manifest "$ART/SHA256SUMS" \
    --signature "$ART/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR" --artifact absent-file.deb

# N7 duplicate manifest entry
N7="$TMP/n7"; mkdir -m 700 "$N7"
cp -- "$ART"/* "$N7"/
head -1 "$ART/SHA256SUMS" >>"$N7/SHA256SUMS"
"$TOOL" sign-manifest --manifest "$N7/SHA256SUMS" \
  --signature "$N7/SHA256SUMS.asc" --signing-key "$TEST_FPR" --gpg-home "$KEY_HOME" \
  --overwrite >/dev/null 2>&1
expect_fail "N7 duplicate manifest entry" 1 -- \
  "$TOOL" verify-release --directory "$N7" --manifest "$N7/SHA256SUMS" \
    --signature "$N7/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N8 ambiguous / unsupported artifact name in a manifest
N8="$TMP/n8"; mkdir -m 700 "$N8"
cp -- "$ART"/* "$N8"/
HASH=$(sha256sum "$N8/notes.txt" | awk '{print $1}')
printf '%s  notes with space.txt\n' "$HASH" >"$N8/SHA256SUMS"
"$TOOL" sign-manifest --manifest "$N8/SHA256SUMS" \
  --signature "$N8/SHA256SUMS.asc" --signing-key "$TEST_FPR" --gpg-home "$KEY_HOME" \
  --overwrite >/dev/null 2>&1
expect_fail "N8 ambiguous artifact name in manifest" 1 -- \
  "$TOOL" verify-release --directory "$N8" --manifest "$N8/SHA256SUMS" \
    --signature "$N8/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N8b create-manifest refuses an unsupported artifact name
N8B="$TMP/n8b"; mkdir -m 700 "$N8B"
printf 'x\n' >"$N8B/bad name.deb"
expect_fail "N8b create-manifest rejects an unsupported filename" 2 -- \
  "$TOOL" create-manifest --directory "$N8B"

# N9 path traversal
N9="$TMP/n9"; mkdir -m 700 "$N9"
cp -- "$ART"/* "$N9"/
printf '%s  ../escape.deb\n' "$HASH" >"$N9/SHA256SUMS"
"$TOOL" sign-manifest --manifest "$N9/SHA256SUMS" \
  --signature "$N9/SHA256SUMS.asc" --signing-key "$TEST_FPR" --gpg-home "$KEY_HOME" \
  --overwrite >/dev/null 2>&1
expect_fail "N9 path traversal entry" 1 -- \
  "$TOOL" verify-release --directory "$N9" --manifest "$N9/SHA256SUMS" \
    --signature "$N9/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N10 symlink to a file outside the artifact directory
N10="$TMP/n10"; mkdir -m 700 "$N10"
cp -- "$ART"/* "$N10"/
cp -- "$FIXTURE" "$TMP/outside.deb"
ln -s "$TMP/outside.deb" "$N10/$FIXTURE_NAME.link"
HASH_OUT=$(sha256sum "$TMP/outside.deb" | awk '{print $1}')
printf '%s  %s.link\n' "$HASH_OUT" "$FIXTURE_NAME" >"$N10/SHA256SUMS"
"$TOOL" sign-manifest --manifest "$N10/SHA256SUMS" \
  --signature "$N10/SHA256SUMS.asc" --signing-key "$TEST_FPR" --gpg-home "$KEY_HOME" \
  --overwrite >/dev/null 2>&1
expect_fail "N10 symlink artifact entry" 1 -- \
  "$TOOL" verify-release --directory "$N10" --manifest "$N10/SHA256SUMS" \
    --signature "$N10/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N10b symlink in the directory must be refused by manifest creation
N10B="$TMP/n10b"; mkdir -m 700 "$N10B"
cp -- "$FIXTURE" "$N10B/real.deb"
ln -s "$TMP/outside.deb" "$N10B/link.deb"
expect_fail "N10b create-manifest refuses a symlink in the directory" 1 -- \
  "$TOOL" create-manifest --directory "$N10B"
rm -f "$N10B/link.deb"

# N11 empty manifest
N11="$TMP/n11"; mkdir -m 700 "$N11"
cp -- "$ART"/* "$N11"/
: >"$N11/SHA256SUMS"
"$TOOL" sign-manifest --manifest "$N11/SHA256SUMS" \
  --signature "$N11/SHA256SUMS.asc" --signing-key "$TEST_FPR" --gpg-home "$KEY_HOME" \
  --overwrite >/dev/null 2>&1
expect_fail "N11 empty manifest" 1 -- \
  "$TOOL" verify-release --directory "$N11" --manifest "$N11/SHA256SUMS" \
    --signature "$N11/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N12 missing signature
N12="$TMP/n12"; mkdir -m 700 "$N12"
cp -- "$ART"/* "$N12"/
rm -- "$N12/SHA256SUMS.asc"
expect_fail "N12 missing signature" 1 -- \
  "$TOOL" verify-release --directory "$N12" --manifest "$N12/SHA256SUMS" \
    --signature "$N12/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N13 missing public key
expect_fail "N13 public key absent from the keyring" 1 -- \
  "$TOOL" verify-release --directory "$ART" --manifest "$ART/SHA256SUMS" \
    --signature "$ART/SHA256SUMS.asc" --gpg-home "$EMPTY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N14 unavailable requested signing key
expect_fail "N14 unavailable signing key" 1 -- \
  "$TOOL" sign-manifest --manifest "$ART/SHA256SUMS" \
    --signature "$TMP/never.asc" --gpg-home "$KEY_HOME" \
    --signing-key 0123456789ABCDEF0123456789ABCDEF01234567
[ -e "$TMP/never.asc" ] && fail "N14 wrote a signature anyway" || pass "N14 wrote no signature file"

# N15 incorrect expected fingerprint
expect_fail "N15 incorrect expected fingerprint" 1 -- \
  "$TOOL" verify-release --directory "$ART" --manifest "$ART/SHA256SUMS" \
    --signature "$ART/SHA256SUMS.asc" --keyring "$TMP/pub-both.gpg" \
    --expected-fingerprint "$SECOND_FPR"

# N16 existing outputs must not be overwritten by default
expect_fail "N16 create-manifest refuses to overwrite" 2 -- \
  "$TOOL" create-manifest --directory "$ART"
expect_fail "N16b sign-manifest refuses to overwrite" 2 -- \
  "$TOOL" sign-manifest --manifest "$ART/SHA256SUMS" \
    --signature "$ART/SHA256SUMS.asc" --signing-key "$TEST_FPR" --gpg-home "$KEY_HOME"
expect_ok "N16c explicit --overwrite is accepted" -- \
  "$TOOL" create-manifest --directory "$ART" --overwrite

# N17 malformed checksum line
N17="$TMP/n17"; mkdir -m 700 "$N17"
cp -- "$ART"/* "$N17"/
printf 'not-a-checksum-line\n' >"$N17/SHA256SUMS"
"$TOOL" sign-manifest --manifest "$N17/SHA256SUMS" \
  --signature "$N17/SHA256SUMS.asc" --signing-key "$TEST_FPR" --gpg-home "$KEY_HOME" \
  --overwrite >/dev/null 2>&1
expect_fail "N17 malformed checksum line" 1 -- \
  "$TOOL" verify-release --directory "$N17" --manifest "$N17/SHA256SUMS" \
    --signature "$N17/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N17b escaped (backslash) format is rejected, not guessed
N17B="$TMP/n17b"; mkdir -m 700 "$N17B"
cp -- "$ART"/* "$N17B"/
printf '\\%s  notes.txt\n' "$(sha256sum "$ART/notes.txt" | awk '{print $1}')" >"$N17B/SHA256SUMS"
"$TOOL" sign-manifest --manifest "$N17B/SHA256SUMS" \
  --signature "$N17B/SHA256SUMS.asc" --signing-key "$TEST_FPR" --gpg-home "$KEY_HOME" \
  --overwrite >/dev/null 2>&1
expect_fail "N17b escaped checksum line rejected" 1 -- \
  "$TOOL" verify-release --directory "$N17B" --manifest "$N17B/SHA256SUMS" \
    --signature "$N17B/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N18 usage errors fail closed
expect_fail "N18 no public key source supplied" 2 -- \
  "$TOOL" verify-release --directory "$ART" --manifest "$ART/SHA256SUMS" \
    --signature "$ART/SHA256SUMS.asc" --expected-fingerprint "$TEST_FPR"
expect_fail "N18b short key ID rejected as an expected fingerprint" 2 -- \
  "$TOOL" verify-release --directory "$ART" --manifest "$ART/SHA256SUMS" \
    --signature "$ART/SHA256SUMS.asc" --gpg-home "$KEY_HOME" --expected-fingerprint ABCD
expect_fail "N18c manifest outside the artifact directory is refused" 2 -- \
  "$TOOL" verify-release --directory "$TMP" --manifest "$ART/SHA256SUMS" \
    --signature "$ART/SHA256SUMS.asc" --gpg-home "$KEY_HOME" \
    --expected-fingerprint "$TEST_FPR"

# N19 SIMULATED expired signing key (created with --faked-system-time).
# Kept for regression coverage; the REAL expiry case is E1 below.
EXP="$TMP/gnupg-expired"
mkdir -m 700 "$EXP"
gpg --homedir "$EXP" --batch --no-tty --pinentry-mode loopback --passphrase '' \
  --faked-system-time 20240101T000000 \
  --quick-generate-key "NEXUS Expired Test Key (TEST ONLY) <expired@example.invalid>" \
  ed25519 sign 90d >"$TMP/keygen3.log" 2>&1
EXP_FPR=$(gpg --homedir "$EXP" --batch --with-colons --list-keys |
  awk -F: '$1=="fpr"{print $10; exit}')
if [ -n "$EXP_FPR" ] && \
   gpg --homedir "$EXP" --batch --no-tty --pinentry-mode loopback --passphrase '' \
       --faked-system-time 20240301T000000 --armor --detach-sign \
       --local-user "$EXP_FPR" --output "$TMP/expired.asc" -- "$ART/SHA256SUMS" \
       >"$TMP/expired-sign.log" 2>&1; then
  N19="$TMP/n19"; mkdir -m 700 "$N19"
  cp -- "$ART"/* "$N19"/
  cp "$TMP/expired.asc" "$N19/SHA256SUMS.asc"
  expect_fail "N19 SIMULATED expired signing key" 1 -- \
    "$TOOL" verify-release --directory "$N19" --manifest "$N19/SHA256SUMS" \
      --signature "$N19/SHA256SUMS.asc" --gpg-home "$EXP" \
      --expected-fingerprint "$EXP_FPR"
else
  skip "N19 expired signing key" "gpg could not produce the expired-key signature"
fi

# N19b revoked signing key. Sign first, then import the key's own stored
# revocation certificate, then verify. gpg writes that certificate into
# openpgp-revocs.d/ at key creation, with a ':' guarding the first line.
REV="$TMP/gnupg-revoked"
mkdir -m 700 "$REV"
gpg --homedir "$REV" --batch --no-tty --pinentry-mode loopback --passphrase '' \
  --quick-generate-key "NEXUS Revoked Test Key (TEST ONLY) <revoked@example.invalid>" \
  ed25519 sign 0 >"$TMP/keygen4.log" 2>&1
REV_FPR=$(gpg --homedir "$REV" --batch --with-colons --list-keys |
  awk -F: '$1=="fpr"{print $10; exit}')
N19B="$TMP/n19b"; mkdir -m 700 "$N19B"
cp -- "$ART"/* "$N19B"/
REV_CERT="$REV/openpgp-revocs.d/$REV_FPR.rev"
if [ -n "$REV_FPR" ] && [ -s "$REV_CERT" ] &&
   "$TOOL" sign-manifest --manifest "$N19B/SHA256SUMS" \
     --signature "$N19B/SHA256SUMS.asc" --signing-key "$REV_FPR" --gpg-home "$REV" \
     --overwrite >"$TMP/rev-sign.log" 2>&1; then
  # The signature must be good BEFORE the revocation, so the later failure is
  # attributable to the revocation and not to a bad fixture.
  expect_ok "N19b REAL: signature valid before revocation" -- \
    "$TOOL" verify-release --directory "$N19B" --manifest "$N19B/SHA256SUMS" \
      --signature "$N19B/SHA256SUMS.asc" --gpg-home "$REV" \
      --expected-fingerprint "$REV_FPR"
  if sed 's/^://' "$REV_CERT" >"$TMP/revoke.asc" &&
     gpg --homedir "$REV" --batch --import "$TMP/revoke.asc" >"$TMP/rev-import.log" 2>&1; then
    if status_contains "$REV" "$N19B/SHA256SUMS.asc" "$N19B/SHA256SUMS" REVKEYSIG; then
      pass "N19b REAL: GnuPG emits REVKEYSIG"
    else
      fail "N19b REAL: GnuPG emits REVKEYSIG" "status did not contain REVKEYSIG"
    fi
    expect_fail "N19b REAL revoked signing key" 1 -- \
      "$TOOL" verify-release --directory "$N19B" --manifest "$N19B/SHA256SUMS" \
        --signature "$N19B/SHA256SUMS.asc" --gpg-home "$REV" \
        --expected-fingerprint "$REV_FPR"
  else
    skip "N19b REAL revoked signing key" "gpg could not import the revocation certificate"
  fi
else
  skip "N19b REAL revoked signing key" "gpg could not sign with the test key"
fi

# N20 no implicit default signing key
DEFAULT_HOME="$TMP/gnupg-default"
mkdir -m 700 "$DEFAULT_HOME"
gpg --homedir "$DEFAULT_HOME" --batch --no-tty --pinentry-mode loopback --passphrase '' \
  --quick-generate-key "NEXUS Default Test Key (TEST ONLY) <default@example.invalid>" \
  ed25519 sign 0 >"$TMP/keygen5.log" 2>&1
expect_fail "N20 signing without --signing-key fails closed" 2 -- \
  "$TOOL" sign-manifest --manifest "$ART/SHA256SUMS" \
    --signature "$TMP/no-key.asc" --gpg-home "$DEFAULT_HOME"

# ---------------------------------------------------------------------------
# S. Dedicated signing subkey (automated coverage)
# ---------------------------------------------------------------------------

SUB_HOME="$TMP/gnupg-subkey"
mkdir -m 700 "$SUB_HOME"
gpg --homedir "$SUB_HOME" --batch --no-tty --pinentry-mode loopback --passphrase '' \
  --quick-generate-key "NEXUS Subkey Test (TEST ONLY) <subkey@example.invalid>" \
  ed25519 cert 0 >"$TMP/keygen-sub.log" 2>&1
SUB_PRIMARY=$(gpg --homedir "$SUB_HOME" --batch --with-colons --list-keys |
  awk -F: '$1=="fpr"{print $10; exit}')
if [ -n "$SUB_PRIMARY" ]; then
  gpg --homedir "$SUB_HOME" --batch --no-tty --pinentry-mode loopback --passphrase '' \
    --quick-add-key "$SUB_PRIMARY" ed25519 sign 1y >"$TMP/addkey-sub.log" 2>&1
fi
SUB_FPR=$(gpg --homedir "$SUB_HOME" --batch --with-colons --list-secret-keys |
  awk -F: '$1=="ssb"{s=1} s&&$1=="fpr"{print $10; exit}')

if [ -n "$SUB_FPR" ] && [ "$SUB_FPR" != "$SUB_PRIMARY" ]; then
  pass "S1 primary key owns a dedicated signing subkey"
  # In --with-colons --list-keys output a signing subkey is a 'sub' record
  # whose field 12 holds lowercase 's'.
  SUB_CAPS=$(gpg --homedir "$SUB_HOME" --batch --with-colons --list-keys |
    awk -F: '$1=="sub"{print $12; exit}')
  case "$SUB_CAPS" in
    *[Ss]*) pass "S1b subkey has signing capability ($SUB_CAPS)" ;;
    *)      fail "S1b subkey has signing capability" "capabilities=$SUB_CAPS" ;;
  esac
else
  fail "S1 primary key owns a dedicated signing subkey" \
    "primary=$SUB_PRIMARY subkey=$SUB_FPR"
  exit 1
fi

SUB_ART="$TMP/sub-artifacts"
mkdir -m 700 "$SUB_ART"
cp -- "$FIXTURE" "$SUB_ART/$FIXTURE_NAME"
"$TOOL" create-manifest --directory "$SUB_ART" >/dev/null 2>&1

if "$TOOL" sign-manifest --manifest "$SUB_ART/SHA256SUMS" \
    --signature "$SUB_ART/SHA256SUMS.asc" --signing-key "$SUB_PRIMARY" \
    --gpg-home "$SUB_HOME" >"$TMP/sub-sign.out" 2>&1; then
  pass "S2 signing with the primary fingerprint succeeds"
  if grep -q "SIGNING_FPR: $SUB_FPR" "$TMP/sub-sign.out"; then
    pass "S2b GnuPG reports the intended signing subkey as SIGNING_FPR"
  else
    fail "S2b GnuPG reports the intended signing subkey as SIGNING_FPR" \
      "$(grep -E 'SIGNING_FPR|SIGNER_FPR' "$TMP/sub-sign.out" | tr '\n' ' ')"
  fi
  if grep -q "SIGNER_FPR: $SUB_PRIMARY" "$TMP/sub-sign.out"; then
    pass "S2c GnuPG reports the primary fingerprint as SIGNER_FPR"
  else
    fail "S2c GnuPG reports the primary fingerprint as SIGNER_FPR" \
      "$(grep -E 'SIGNING_FPR|SIGNER_FPR' "$TMP/sub-sign.out" | tr '\n' ' ')"
  fi
else
  fail "S2 signing with the primary fingerprint succeeds" "$(tail -2 "$TMP/sub-sign.out")"
fi

EVIDENCE="$(gpg --homedir "$SUB_HOME" --batch --status-fd 1 \
  --verify "$SUB_ART/SHA256SUMS.asc" "$SUB_ART/SHA256SUMS" 2>/dev/null |
  grep 'GNUPG:] VALIDSIG' | head -1)"
echo "EVIDENCE subkey VALIDSIG: $EVIDENCE"

expect_ok "S3 detached subkey signature is valid" -- \
  "$TOOL" verify-release --directory "$SUB_ART" --manifest "$SUB_ART/SHA256SUMS" \
    --signature "$SUB_ART/SHA256SUMS.asc" --gpg-home "$SUB_HOME" \
    --expected-fingerprint "$SUB_PRIMARY"
expect_ok "S4 primary fingerprint accepted as expected signer" -- \
  "$TOOL" verify-release --directory "$SUB_ART" --manifest "$SUB_ART/SHA256SUMS" \
    --signature "$SUB_ART/SHA256SUMS.asc" --gpg-home "$SUB_HOME" \
    --expected-fingerprint "$SUB_PRIMARY"
expect_ok "S5 signing-subkey fingerprint accepted as expected signer" -- \
  "$TOOL" verify-release --directory "$SUB_ART" --manifest "$SUB_ART/SHA256SUMS" \
    --signature "$SUB_ART/SHA256SUMS.asc" --gpg-home "$SUB_HOME" \
    --expected-fingerprint "$SUB_FPR"

UNREL_HOME="$TMP/gnupg-unrelated"
mkdir -m 700 "$UNREL_HOME"
gpg --homedir "$UNREL_HOME" --batch --no-tty --pinentry-mode loopback --passphrase '' \
  --quick-generate-key "NEXUS Unrelated Test (TEST ONLY) <unrelated@example.invalid>" \
  ed25519 cert 0 >"$TMP/keygen-unrel.log" 2>&1
UNREL_PRIMARY=$(gpg --homedir "$UNREL_HOME" --batch --with-colons --list-keys |
  awk -F: '$1=="fpr"{print $10; exit}')
if [ -n "$UNREL_PRIMARY" ]; then
  gpg --homedir "$UNREL_HOME" --batch --no-tty --pinentry-mode loopback --passphrase '' \
    --quick-add-key "$UNREL_PRIMARY" ed25519 sign 1y >"$TMP/addkey-unrel.log" 2>&1
fi
UNREL_SUB=$(gpg --homedir "$UNREL_HOME" --batch --with-colons --list-secret-keys |
  awk -F: '$1=="ssb"{s=1} s&&$1=="fpr"{print $10; exit}')

if [ -n "$UNREL_SUB" ] && [ "$UNREL_SUB" != "$UNREL_PRIMARY" ]; then
  pass "S6 unrelated key owns a signing subkey (fixture)"
else
  fail "S6 unrelated key owns a signing subkey (fixture)" \
    "primary=$UNREL_PRIMARY subkey=$UNREL_SUB"
fi

expect_fail "S6b unrelated primary fingerprint rejected" 1 -- \
  "$TOOL" verify-release --directory "$SUB_ART" --manifest "$SUB_ART/SHA256SUMS" \
    --signature "$SUB_ART/SHA256SUMS.asc" --gpg-home "$SUB_HOME" \
    --expected-fingerprint "$UNREL_PRIMARY"
expect_fail "S6c unrelated signing-subkey fingerprint rejected" 1 -- \
  "$TOOL" verify-release --directory "$SUB_ART" --manifest "$SUB_ART/SHA256SUMS" \
    --signature "$SUB_ART/SHA256SUMS.asc" --gpg-home "$SUB_HOME" \
    --expected-fingerprint "$UNREL_SUB"

UNREL_ART="$TMP/unrel-artifacts"
mkdir -m 700 "$UNREL_ART"
cp -- "$FIXTURE" "$UNREL_ART/$FIXTURE_NAME"
"$TOOL" create-manifest --directory "$UNREL_ART" >/dev/null 2>&1
if "$TOOL" sign-manifest --manifest "$UNREL_ART/SHA256SUMS" \
    --signature "$UNREL_ART/SHA256SUMS.asc" --signing-key "$UNREL_PRIMARY" \
    --gpg-home "$UNREL_HOME" >"$TMP/unrel-sign.out" 2>&1; then
  pass "S7 valid signature from an unrelated subkey produced"
else
  fail "S7 valid signature from an unrelated subkey produced" "$(tail -2 "$TMP/unrel-sign.out")"
fi

expect_fail "S7b unrelated subkey signature rejected for the expected signer" 1 -- \
  "$TOOL" verify-release --directory "$UNREL_ART" --manifest "$UNREL_ART/SHA256SUMS" \
    --signature "$UNREL_ART/SHA256SUMS.asc" --gpg-home "$UNREL_HOME" \
    --expected-fingerprint "$SUB_PRIMARY"
expect_fail "S8 subkey signature does not bypass the expected fingerprint" 2 -- \
  "$TOOL" verify-release --directory "$SUB_ART" --manifest "$SUB_ART/SHA256SUMS" \
    --signature "$SUB_ART/SHA256SUMS.asc" --gpg-home "$SUB_HOME"

# ---------------------------------------------------------------------------
# E. REAL expiry states (no --faked-system-time, no system clock change)
# ---------------------------------------------------------------------------

# E1: key expiry. The key is created with an ISO expiry timestamp a few seconds
# ahead, signed to while still valid, then verified after the real clock passes
# that timestamp.
E1_HOME="$TMP/gnupg-real-expiry"
mkdir -m 700 "$E1_HOME"
E1_EXPIRES_AT=$(date -u -d '+30 seconds' +%Y%m%dT%H%M%S)
gpg --homedir "$E1_HOME" --batch --no-tty --pinentry-mode loopback --passphrase '' \
  --quick-generate-key "NEXUS Real Expiry Test (TEST ONLY) <realexpiry@example.invalid>" \
  ed25519 sign "$E1_EXPIRES_AT" >"$TMP/keygen-e1.log" 2>&1
E1_FPR=$(gpg --homedir "$E1_HOME" --batch --with-colons --list-keys |
  awk -F: '$1=="fpr"{print $10; exit}')
E1_EPOCH=$(gpg --homedir "$E1_HOME" --batch --with-colons --list-keys |
  awk -F: '$1=="pub"{print $7; exit}')

if [ -n "$E1_FPR" ] && [ -n "$E1_EPOCH" ] && [ "$E1_EPOCH" -gt 0 ] 2>/dev/null; then
  E1_ART="$TMP/e1-artifacts"
  mkdir -m 700 "$E1_ART"
  cp -- "$FIXTURE" "$E1_ART/$FIXTURE_NAME"
  "$TOOL" create-manifest --directory "$E1_ART" >/dev/null 2>&1
  if "$TOOL" sign-manifest --manifest "$E1_ART/SHA256SUMS" \
      --signature "$E1_ART/SHA256SUMS.asc" --signing-key "$E1_FPR" \
      --gpg-home "$E1_HOME" >"$TMP/e1-sign.out" 2>&1; then
    pass "E1 REAL: signature made while the key was valid"
  else
    fail "E1 REAL: signature made while the key was valid" "$(tail -2 "$TMP/e1-sign.out")"
  fi
  expect_ok "E1b REAL: key accepted before its expiry" -- \
    "$TOOL" verify-release --directory "$E1_ART" --manifest "$E1_ART/SHA256SUMS" \
      --signature "$E1_ART/SHA256SUMS.asc" --gpg-home "$E1_HOME" \
      --expected-fingerprint "$E1_FPR"
  if wait_until "$((E1_EPOCH + 2))"; then
    if status_contains "$E1_HOME" "$E1_ART/SHA256SUMS.asc" "$E1_ART/SHA256SUMS" EXPKEYSIG; then
      pass "E1c REAL: GnuPG emits EXPKEYSIG after the real expiry time"
    else
      fail "E1c REAL: GnuPG emits EXPKEYSIG after the real expiry time" \
        "status did not contain EXPKEYSIG"
    fi
    expect_fail "E1d REAL expired key rejected" 1 -- \
      "$TOOL" verify-release --directory "$E1_ART" --manifest "$E1_ART/SHA256SUMS" \
        --signature "$E1_ART/SHA256SUMS.asc" --gpg-home "$E1_HOME" \
        --expected-fingerprint "$E1_FPR"
  else
    fail "E1c REAL: GnuPG emits EXPKEYSIG after the real expiry time" "wall clock did not pass the expiry"
  fi
else
  fail "E1 REAL: key with a real short expiry created" \
    "fingerprint=$E1_FPR expiry_epoch=$E1_EPOCH"
fi

# E2: signature expiry. GnuPG accepts seconds= for --default-sig-expire; the
# signature is therefore genuinely expired after the wait, with no faked time.
E2_HOME="$TMP/gnupg-real-sigexpiry"
mkdir -m 700 "$E2_HOME"
gpg --homedir "$E2_HOME" --batch --no-tty --pinentry-mode loopback --passphrase '' \
  --quick-generate-key "NEXUS Real Sig Expiry Test (TEST ONLY) <realsigexpiry@example.invalid>" \
  ed25519 sign 0 >"$TMP/keygen-e2.log" 2>&1
E2_FPR=$(gpg --homedir "$E2_HOME" --batch --with-colons --list-keys |
  awk -F: '$1=="fpr"{print $10; exit}')
E2_ART="$TMP/e2-artifacts"
mkdir -m 700 "$E2_ART"
cp -- "$FIXTURE" "$E2_ART/$FIXTURE_NAME"
"$TOOL" create-manifest --directory "$E2_ART" >/dev/null 2>&1
if [ -n "$E2_FPR" ] &&
   gpg --homedir "$E2_HOME" --batch --no-tty --pinentry-mode loopback --passphrase '' \
     --default-sig-expire seconds=30 --armor --detach-sign \
     --local-user "$E2_FPR" --output "$E2_ART/SHA256SUMS.asc" \
     -- "$E2_ART/SHA256SUMS" >"$TMP/e2-sign.log" 2>&1; then
  pass "E2 REAL: signature with a 30-second expiry created"
  E2_SIGNED_AT=$(date +%s)
  expect_ok "E2b REAL: signature accepted before its expiry" -- \
    "$TOOL" verify-release --directory "$E2_ART" --manifest "$E2_ART/SHA256SUMS" \
      --signature "$E2_ART/SHA256SUMS.asc" --gpg-home "$E2_HOME" \
      --expected-fingerprint "$E2_FPR"
  if wait_until "$((E2_SIGNED_AT + 33))"; then
    if status_contains "$E2_HOME" "$E2_ART/SHA256SUMS.asc" "$E2_ART/SHA256SUMS" EXPSIG; then
      pass "E2c REAL: GnuPG emits EXPSIG after the real signature expiry"
    else
      fail "E2c REAL: GnuPG emits EXPSIG after the real signature expiry" \
        "status did not contain EXPSIG"
    fi
    expect_fail "E2d REAL expired signature rejected" 1 -- \
      "$TOOL" verify-release --directory "$E2_ART" --manifest "$E2_ART/SHA256SUMS" \
        --signature "$E2_ART/SHA256SUMS.asc" --gpg-home "$E2_HOME" \
        --expected-fingerprint "$E2_FPR"
  else
    fail "E2c REAL: GnuPG emits EXPSIG after the real signature expiry" "wall clock did not pass the expiry"
  fi
else
  fail "E2 REAL: signature with a 30-second expiry created" "$(tail -2 "$TMP/e2-sign.log")"
fi

# ---------------------------------------------------------------------------
# No private key material and no repository change
# ---------------------------------------------------------------------------

PRIVATE_PATTERN="PRIVATE"" KEY"
LEAK=$(grep -rl "$PRIVATE_PATTERN" "$REPO/packaging" 2>/dev/null || true)
if [ -n "$LEAK" ]; then
  fail "no private key material in packaging/" "$LEAK"
else
  pass "no private key material in packaging/"
fi

AFTER_SHA=$(sha256sum "$FIXTURE" | awk '{print $1}')
if [ "$AFTER_SHA" = "$FIXTURE_SHA" ]; then
  pass "candidate checksum after tests"
else
  fail "candidate checksum after tests" "$AFTER_SHA"
fi

echo
echo "== summary: $PASSED passed, $FAILED failed, $SKIPPED skipped =="
echo "test key fingerprint (TEST ONLY): $TEST_FPR"
if [ "$FAILED" -ne 0 ]; then
  echo "RESULT: FAIL"
  exit 1
fi
echo "RESULT: PASS"
exit 0
