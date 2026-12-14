#!/usr/bin/env bash
# Tests for packaging/build-deb.sh (M11.2, Gate C2).
#
# Covers the overwrite guard (H1), the deterministic Installed-Size (H2) and the
# locale-independent changelog (M7). Every case runs in a temporary directory
# that is removed on exit. No historical package, no repository file and no
# user file is modified: the "binary" under test is /bin/true, which gives a
# real ELF file with a libc dependency for dpkg-shlibdeps.
#
# Usage: bash packaging/test-build-deb.sh
# Exit: 0 if every case passed, nonzero otherwise.

set -u
umask 077

HERE=$(cd "$(dirname "$0")" && pwd)
APP=$(cd "$HERE/.." && pwd)
SCRIPT="$HERE/build-deb.sh"

for tool in dpkg-deb dpkg-shlibdeps python3 gzip tar; do
  command -v "$tool" >/dev/null 2>&1 || {
    echo "error: $tool is required by this suite and is not installed" >&2
    exit 1
  }
done
[ -x /bin/true ] || { echo "error: /bin/true is missing" >&2; exit 1; }

TMP=$(mktemp -d "${TMPDIR:-/tmp}/nexus-deb-tests.XXXXXX")
chmod 700 "$TMP"
cleanup() { rm -rf -- "$TMP"; }
trap cleanup EXIT INT TERM

PASSED=0
FAILED=0
SKIPPED=0

pass() { PASSED=$((PASSED + 1)); printf 'PASS  %s\n' "$1"; }
fail() { FAILED=$((FAILED + 1)); printf 'FAIL  %s -- %s\n' "$1" "${2:-}"; }
skip() { SKIPPED=$((SKIPPED + 1)); printf 'SKIP  %s -- %s\n' "$1" "${2:-}"; }

expect_pass() {
  local name=$1; shift; [ "$1" = "--" ] && shift
  local out rc
  out=$("$@" 2>&1); rc=$?
  if [ "$rc" -eq 0 ]; then pass "$name"; else
    fail "$name" "expected exit 0, got $rc: $(printf '%s' "$out" | tail -2 | tr '\n' ' ')"
  fi
}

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

SDE=1797199908
EXPECTED_DATE="Sun, 13 Dec 2026 22:11:48 +0000"

# --- H1: version handling and overwrite protection -------------------------
OUT="$TMP/out-required"
expect_fail "a missing --version is a usage error" 2 -- \
  "$SCRIPT" --binary /bin/true --out "$OUT"
[ ! -e "$OUT" ] && pass "a missing version writes nothing" \
  || fail "a missing version writes nothing" "$OUT exists"

expect_fail "a malformed version is rejected" 1 -- \
  "$SCRIPT" --binary /bin/true --version 1.2.3_beta --out "$OUT"
expect_fail "an empty epoch is rejected" 1 -- \
  "$SCRIPT" --binary /bin/true --version 01:1.2.3 --out "$OUT"
expect_fail "an unsupported architecture is rejected" 1 -- \
  "$SCRIPT" --binary /bin/true --version 1.2.3 --arch riscv64 --out "$OUT"
[ ! -e "$OUT" ] && pass "an invalid argument writes nothing" \
  || fail "an invalid argument writes nothing" "$OUT exists"

expect_fail "the historical version 0.1.0-4 is refused" 1 -- \
  "$SCRIPT" --binary /bin/true --version 0.1.0-4 --out "$OUT" \
  --source-date-epoch "$SDE"
[ ! -e "$OUT" ] && pass "the refused historical version writes nothing" \
  || fail "the refused historical version writes nothing" "$OUT exists"

expect_fail "a missing binary is rejected" 1 -- \
  "$SCRIPT" --binary "$TMP/no-such-binary" --version 1.2.3 --out "$OUT" \
  --source-date-epoch "$SDE"

printf 'not a directory\n' >"$TMP/out-file"
expect_fail "an output path that is a file is rejected" 1 -- \
  "$SCRIPT" --binary /bin/true --version 1.2.3 --out "$TMP/out-file" \
  --source-date-epoch "$SDE"
[ -f "$TMP/out-file" ] && pass "a refused output path is left alone" \
  || fail "a refused output path is left alone"

# --- H2: a real package with a deterministic Installed-Size ----------------
OUT="$TMP/out-a"
mkdir -p "$OUT"
PACKAGE="$OUT/nexus-desktop_1.2.3_amd64.deb"

expect_pass "a new package is built in an empty output directory" -- \
  "$SCRIPT" --binary /bin/true --version 1.2.3 --out "$OUT" --source-date-epoch "$SDE"
[ -s "$PACKAGE" ] && pass "the package exists" || fail "the package exists"

first_checksum=$(sha256sum "$PACKAGE" | cut -d' ' -f1)
size_before=$(wc -c <"$PACKAGE")

expect_fail "an existing package is not overwritten by default" 1 -- \
  "$SCRIPT" --binary /bin/true --version 1.2.3 --out "$OUT" --source-date-epoch "$SDE"
[ "$(sha256sum "$PACKAGE" | cut -d' ' -f1)" = "$first_checksum" ] \
  && pass "the existing package is byte-identical after a refused build" \
  || fail "the existing package is byte-identical after a refused build"
[ "$(wc -c <"$PACKAGE")" = "$size_before" ] \
  && pass "the existing package keeps its size after a refused build" \
  || fail "the existing package keeps its size after a refused build"
[ -z "$(find "$OUT" -maxdepth 1 -name '.*.tmp.*' -print -quit)" ] \
  && pass "a refused build leaves no temporary package" \
  || fail "a refused build leaves no temporary package"

expect_pass "an explicit --overwrite replaces the package" -- \
  "$SCRIPT" --binary /bin/true --version 1.2.3 --out "$OUT" \
  --source-date-epoch "$SDE" --overwrite
[ -s "$PACKAGE" ] && pass "the package still exists after --overwrite" \
  || fail "the package still exists after --overwrite"

control_size=$(dpkg-deb -f "$PACKAGE" Installed-Size)
expected_size=$(
  python3 - "$PACKAGE" <<'PY'
import subprocess
import sys
import tarfile

path = sys.argv[1]
proc = subprocess.Popen(["dpkg-deb", "--fsys-tarfile", path], stdout=subprocess.PIPE)
total = 0
with tarfile.open(fileobj=proc.stdout, mode="r|") as stream:
    for member in stream:
        if member.isfile():
            total += (member.size + 1023) // 1024
proc.wait()
print(total)
PY
)
if [ "$control_size" = "$expected_size" ]; then
  pass "Installed-Size is the sum of rounded payload file sizes ($control_size KiB)"
else
  fail "Installed-Size is the sum of rounded payload file sizes" \
    "control=$control_size expected=$expected_size"
fi

changelog=$(
  dpkg-deb --fsys-tarfile "$PACKAGE" |
    tar -xO ./usr/share/doc/nexus-desktop/changelog.Debian.gz 2>/dev/null |
    gzip -dc 2>/dev/null | sed -n 's/^ -- .*  //p'
)
if [ "$changelog" = "$EXPECTED_DATE" ]; then
  pass "the changelog date comes from SOURCE_DATE_EPOCH, not the wall clock"
else
  fail "the changelog date comes from SOURCE_DATE_EPOCH" "got '$changelog'"
fi

for field in Package Version Architecture Installed-Size Depends; do
  if dpkg-deb -f "$PACKAGE" "$field" >/dev/null 2>&1; then
    pass "the package control has $field"
  else
    fail "the package control has $field"
  fi
done
[ "$(dpkg-deb -f "$PACKAGE" Version)" = "1.2.3" ] \
  && pass "the package control version matches --version" \
  || fail "the package control version matches --version"
[ "$(dpkg-deb -f "$PACKAGE" Architecture)" = "amd64" ] \
  && pass "the package control architecture matches --arch" \
  || fail "the package control architecture matches --arch"

# --- H2 / M7: same payload, different filesystem and locale ---------------
ALT="$APP/target/test-tmp-deb"
FS_MAIN=$(stat -f -c %T "${TMPDIR:-/tmp}")
mkdir -p "$ALT" 2>/dev/null || true
FS_ALT=$(stat -f -c %T "$ALT" 2>/dev/null || echo "none")
OUT_B="$TMP/out-b"
if [ "$FS_MAIN" != "$FS_ALT" ] && [ "$FS_ALT" != "none" ]; then
  if TMPDIR="$ALT" LC_ALL=C.UTF-8 TZ=Asia/Tokyo \
       "$SCRIPT" --binary /bin/true --version 1.2.3 --out "$OUT_B" \
       --source-date-epoch "$SDE" >/dev/null 2>&1; then
    if cmp -s "$PACKAGE" "$OUT_B/nexus-desktop_1.2.3_amd64.deb"; then
      pass "the package is byte-identical across $FS_MAIN and $FS_ALT staging trees"
    else
      fail "the package is byte-identical across filesystems" \
        "$(sha256sum "$OUT_B/nexus-desktop_1.2.3_amd64.deb" | cut -d' ' -f1) vs $first_checksum"
    fi
  else
    fail "the cross-filesystem build" "build-deb.sh exited nonzero"
  fi
else
  skip "cross-filesystem package identity" \
    "only one filesystem type is available ($FS_MAIN)"
fi
rm -rf "$ALT"

OUT_C="$TMP/out-c"
if LC_ALL=C TZ=UTC "$SCRIPT" --binary /bin/true --version 1.2.3 --out "$OUT_C" \
     --source-date-epoch "$SDE" >/dev/null 2>&1; then
  if cmp -s "$PACKAGE" "$OUT_C/nexus-desktop_1.2.3_amd64.deb"; then
    pass "the package is byte-identical under a different caller locale and timezone"
  else
    fail "the package is byte-identical under a different locale and timezone"
  fi
else
  fail "the locale comparison build" "build-deb.sh exited nonzero"
fi

if locale -a 2>/dev/null | grep -qivE '^(C|POSIX|en_)'; then
  out=$(LC_ALL=$(locale -a | grep -ivE '^(C|POSIX|en_)' | head -1) \
        TZ=Pacific/Kiritimati "$SCRIPT" --binary /bin/true --version 1.2.3 \
        --out "$TMP/out-d" --source-date-epoch "$SDE" 2>&1)
  if printf '%s' "$out" | grep -q "changelog-date: $EXPECTED_DATE"; then
    pass "a non-English locale still gives the C-locale changelog date"
  else
    fail "a non-English locale still gives the C-locale changelog date"
  fi
else
  skip "non-English locale changelog" "no non-English locale is installed"
fi

# --- H1: failure during assembly ------------------------------------------
STUB="$TMP/stub-bin"
mkdir -p "$STUB"
cat >"$STUB/dpkg-deb" <<'STUB'
#!/bin/sh
echo "stub dpkg-deb: refusing" >&2
exit 1
STUB
chmod 0755 "$STUB/dpkg-deb"

OUT_E="$TMP/out-e"
PATH="$STUB:$PATH" "$SCRIPT" --binary /bin/true --version 1.2.3 --out "$OUT_E" \
  --source-date-epoch "$SDE" >/dev/null 2>&1
rc=$?
[ "$rc" -ne 0 ] && pass "a failing package assembly exits nonzero (exit $rc)" \
  || fail "a failing package assembly exits nonzero"
[ -z "$(find "$OUT_E" -mindepth 1 -print -quit 2>/dev/null)" ] \
  && pass "a failing assembly leaves no file in the output directory" \
  || fail "a failing assembly leaves no file in the output directory" \
     "$(find "$OUT_E" -mindepth 1 -printf '%f ' 2>/dev/null)"

OUT_F="$TMP/out-f"
mkdir -p "$OUT_F"
printf 'placeholder package\n' >"$OUT_F/nexus-desktop_1.2.3_amd64.deb"
before=$(sha256sum "$OUT_F/nexus-desktop_1.2.3_amd64.deb" | cut -d' ' -f1)
PATH="$STUB:$PATH" "$SCRIPT" --binary /bin/true --version 1.2.3 --out "$OUT_F" \
  --source-date-epoch "$SDE" --overwrite >/dev/null 2>&1
after=$(sha256sum "$OUT_F/nexus-desktop_1.2.3_amd64.deb" | cut -d' ' -f1)
[ "$before" = "$after" ] \
  && pass "a failing assembly with --overwrite leaves the old package intact" \
  || fail "a failing assembly with --overwrite leaves the old package intact"

# --- timestamps fail closed ------------------------------------------------
expect_fail "a non-numeric SOURCE_DATE_EPOCH is rejected" 1 -- \
  env SOURCE_DATE_EPOCH=not-a-number "$SCRIPT" --binary /bin/true --version 1.2.3 \
  --out "$TMP/out-g"
expect_fail "SOURCE_DATE_EPOCH=0 is rejected" 1 -- \
  env SOURCE_DATE_EPOCH=0 "$SCRIPT" --binary /bin/true --version 1.2.3 --out "$TMP/out-h"
[ ! -e "$TMP/out-g" ] && [ ! -e "$TMP/out-h" ] \
  && pass "a rejected timestamp writes nothing" \
  || fail "a rejected timestamp writes nothing"

printf '\n%d passed, %d failed, %d skipped\n' "$PASSED" "$FAILED" "$SKIPPED"
[ "$FAILED" -eq 0 ] || exit 1
exit 0
