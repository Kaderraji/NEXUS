#!/usr/bin/env bash
# Tests for packaging/release/build-release.sh (M11.2, Gate C2).
#
# The suite builds a disposable Git repository that contains a tiny Rust crate,
# the release tooling and the packaging assets, then runs the entry point there.
# No project file, no historical artifact and no tag of the real repository is
# touched. Only the last case runs a real `cargo build`, and only on the toy
# crate inside the temporary repository.
#
# Usage: bash packaging/release/test-build-release.sh
# Exit: 0 if every case passed, nonzero otherwise.

set -u
umask 077

HERE=$(cd "$(dirname "$0")" && pwd)
APP=$(cd "$HERE/../.." && pwd)

for tool in cargo rustc git dpkg-deb dpkg-shlibdeps python3; do
  command -v "$tool" >/dev/null 2>&1 || {
    echo "error: $tool is required by this suite and is not installed" >&2
    exit 1
  }
done

RUSTC_CHANNEL=$(rustc --version | sed -n 's/^rustc \([0-9][^ ]*\).*/\1/p')
[ -n "$RUSTC_CHANNEL" ] || { echo "error: cannot read the rustc version" >&2; exit 1; }

TMP=$(mktemp -d "${TMPDIR:-/tmp}/nexus-release-tests.XXXXXX")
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

# --- fixture repository -----------------------------------------------------
REPO="$TMP/repo"
SCRIPT="$REPO/packaging/release/build-release.sh"

make_repo() {
  rm -rf "$REPO"
  mkdir -p "$REPO/packaging/release" "$REPO/src" "$REPO/data/desktop" \
           "$REPO/data/icons/hicolor/scalable/apps" "$REPO/target"

  cp "$HERE/build-release.sh" "$HERE/nexus-provenance" "$HERE/nexus-release" \
     "$REPO/packaging/release/"
  cp "$APP/packaging/build-deb.sh" "$REPO/packaging/build-deb.sh"
  cp "$APP/data/desktop/io.github.kaderraji.Nexus.desktop" "$REPO/data/desktop/"
  cp "$APP/data/desktop/io.github.kaderraji.Nexus.metainfo.xml" "$REPO/data/desktop/"
  cp "$APP/data/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg" \
     "$REPO/data/icons/hicolor/scalable/apps/"
  cp "$APP/LICENSE" "$REPO/LICENSE"

  cat >"$REPO/Cargo.toml" <<'CARGO'
[package]
name = "nexus"
version = "9.9.9"
edition = "2021"
publish = false

[profile.release]
debug = false
strip = true
CARGO
  printf 'fn main() {}\n' >"$REPO/src/main.rs"
  cat >"$REPO/rust-toolchain.toml" <<TOOLCHAIN
[toolchain]
channel = "$RUSTC_CHANNEL"
profile = "minimal"
TOOLCHAIN
  printf 'target/\n' >"$REPO/.gitignore"

  git init -q "$REPO"
  git -C "$REPO" config user.email "test@example.invalid"
  git -C "$REPO" config user.name "Test"
  git -C "$REPO" config commit.gpgsign false
  ( cd "$REPO" && cargo generate-lockfile --offline >/dev/null 2>&1 ) \
    || ( cd "$REPO" && cargo generate-lockfile >/dev/null 2>&1 )
  [ -f "$REPO/Cargo.lock" ] || return 1
  git -C "$REPO" add -A
  git -C "$REPO" commit -qm "release source"
  git -C "$REPO" tag -a v9.9.9 -m "annotated release tag"
}

run() { ( cd "$REPO" && "$SCRIPT" "$@" ); }

if ! make_repo; then
  echo "error: could not create the fixture repository" >&2
  exit 1
fi
OUT="$TMP/out"
# The fixture source version is 9.9.9, so every build version needs that prefix
# (M11.2 Gate D2.1). The tag name stays v9.9.9 for readability.
V_FIX="9.9.9-1"

# --- accepted preflight -----------------------------------------------------
expect_pass "a clean tagged source passes the release preflight" -- \
  run --version "$V_FIX" --tag v9.9.9 --preflight-only --out "$OUT" --build-dir "$TMP/build"
[ ! -e "$OUT" ] \
  && pass "preflight writes no output directory" \
  || fail "preflight writes no output directory" "output directory exists"

expect_pass "an uncommitted-but-tagged source passes the test-mode preflight" -- \
  run --version "$V_FIX" --tag v9.9.9 --test-mode --preflight-only --out "$OUT" --build-dir "$TMP/build"

# --- rejected preflight: source state --------------------------------------
printf 'x\n' >>"$REPO/src/main.rs"
expect_fail "a modified tracked file is rejected" 1 -- \
  run --version "$V_FIX" --tag v9.9.9 --preflight-only --out "$OUT" --build-dir "$TMP/build"
git -C "$REPO" checkout -q -- src/main.rs

printf 'staged\n' >"$REPO/staged.txt"
git -C "$REPO" add staged.txt
expect_fail "a staged addition is rejected" 1 -- \
  run --version "$V_FIX" --tag v9.9.9 --preflight-only --out "$OUT" --build-dir "$TMP/build"
git -C "$REPO" rm -q --cached staged.txt
rm -f "$REPO/staged.txt"

printf 'untracked\n' >"$REPO/untracked.txt"
expect_fail "an untracked file is rejected" 1 -- \
  run --version "$V_FIX" --tag v9.9.9 --preflight-only --out "$OUT" --build-dir "$TMP/build"
rm -f "$REPO/untracked.txt"

printf 'x\n' >>"$REPO/src/main.rs"
expect_fail "a dirty tree cannot produce a release build" 1 -- \
  run --version "$V_FIX" --tag v9.9.9 --out "$OUT" --build-dir "$TMP/build"
[ ! -e "$OUT" ] \
  && pass "a refused release build writes no output directory" \
  || fail "a refused release build writes no output directory" "output directory exists"
git -C "$REPO" checkout -q -- src/main.rs

# --- rejected preflight: tag rules -----------------------------------------
expect_fail "release mode without --tag is rejected" 1 -- \
  run --version "$V_FIX" --preflight-only --out "$OUT" --build-dir "$TMP/build"

expect_fail "a missing tag is rejected" 1 -- \
  run --version "$V_FIX" --tag v9.9.8 --preflight-only --out "$OUT" --build-dir "$TMP/build"

git -C "$REPO" tag light9
expect_fail "a lightweight tag is rejected in release mode" 1 -- \
  run --version "$V_FIX" --tag light9 --preflight-only --out "$OUT" --build-dir "$TMP/build"

FIRST=$(git -C "$REPO" rev-parse HEAD)
printf 'second\n' >"$REPO/second.txt"
git -C "$REPO" add second.txt
git -C "$REPO" commit -qm "second"
git -C "$REPO" tag -a v9.9.8 -m "second release" "$FIRST"   # peels to the old commit
expect_fail "a tag that does not peel to HEAD is rejected" 1 -- \
  run --version "$V_FIX" --tag v9.9.8 --preflight-only --out "$OUT" --build-dir "$TMP/build"
git -C "$REPO" reset -q --hard "$FIRST"
git -C "$REPO" tag -d v9.9.8 >/dev/null

# --- rejected preflight: version, toolchain, output ------------------------
expect_fail "a malformed version is rejected" 1 -- \
  run --version "$V_FIX"_beta --tag v9.9.9 --preflight-only --out "$OUT" --build-dir "$TMP/build"

expect_fail "a missing version is rejected" 2 -- \
  run --tag v9.9.9 --preflight-only --out "$OUT" --build-dir "$TMP/build"

expect_fail "the historical version 0.1.0-4 is refused" 1 -- \
  run --version 0.1.0-4 --tag v9.9.9 --preflight-only --out "$OUT" --build-dir "$TMP/build"

# --- rejected preflight: the version must use the source version -----------
# The fixture manifest says 9.9.9, so the Debian version must be 9.9.9-<n>.
for bad_version in 9.9.9 0.1.0-1 10.0.0-1 9.9.10-1 0.1.0-5; do
  expect_fail "a version that is not '9.9.9-<revision>' is rejected ($bad_version)" 1 -- \
    run --version "$bad_version" --tag v9.9.9 --preflight-only \
    --out "$TMP/out-version" --build-dir "$TMP/build-version"
done
[ ! -e "$TMP/out-version" ] && [ ! -e "$TMP/build-version" ] \
  && pass "a rejected version creates no output or build directory" \
  || fail "a rejected version creates no output or build directory"
expect_pass "a different revision of the source version is accepted" -- \
  run --version 9.9.9-2 --tag v9.9.9 --preflight-only \
  --out "$TMP/out-version-ok" --build-dir "$TMP/build-version-ok"

# A rejected version must fail before cargo is invoked at all.
MARK_STUB="$TMP/mark-stub"
MARK_FILE="$TMP/cargo-was-called"
mkdir -p "$MARK_STUB"
cat >"$MARK_STUB/cargo" <<STUB
#!/bin/sh
: >"$MARK_FILE"
exit 1
STUB
chmod 0755 "$MARK_STUB/cargo"
PATH="$MARK_STUB:$PATH" run --version 0.2.0-1 --tag v9.9.9 --preflight-only \
  --out "$TMP/out-version" --build-dir "$TMP/build-version" >/dev/null 2>&1
[ ! -e "$MARK_FILE" ] \
  && pass "a rejected version never invokes cargo" \
  || fail "a rejected version never invokes cargo" "cargo ran"

expect_fail "an unsupported architecture is rejected" 1 -- \
  run --version "$V_FIX" --tag v9.9.9 --arch riscv64 --preflight-only --out "$OUT" --build-dir "$TMP/build"

expect_fail "the historical artifact directory is refused" 1 -- \
  run --version "$V_FIX" --tag v9.9.9 --preflight-only --out "$REPO/target/deb" --build-dir "$TMP/build"

mkdir -p "$OUT"
printf 'existing\n' >"$OUT/nexus_${V_FIX}_amd64"
expect_fail "an existing output artifact is refused" 1 -- \
  run --version "$V_FIX" --tag v9.9.9 --preflight-only --out "$OUT" --build-dir "$TMP/build"
[ "$(cat "$OUT/nexus_${V_FIX}_amd64")" = "existing" ] \
  && pass "a refused run leaves the existing artifact untouched" \
  || fail "a refused run leaves the existing artifact untouched"
rm -rf "$OUT"

mv "$REPO/rust-toolchain.toml" "$TMP/rust-toolchain.toml.bak"
expect_fail "a missing rust-toolchain.toml is rejected" 1 -- \
  run --version "$V_FIX" --tag v9.9.9 --preflight-only --out "$OUT" --build-dir "$TMP/build"
mv "$TMP/rust-toolchain.toml.bak" "$REPO/rust-toolchain.toml"

sed -i 's/^channel = .*/channel = "0.0.1"/' "$REPO/rust-toolchain.toml"
git -C "$REPO" add -A
git -C "$REPO" commit -qm "wrong pin"
git -C "$REPO" tag -f -a v9.9.9 -m "moved" >/dev/null 2>&1
expect_fail "a toolchain that does not match the pin is rejected" 1 -- \
  run --version "$V_FIX" --tag v9.9.9 --preflight-only --out "$OUT" --build-dir "$TMP/build"
sed -i "s/^channel = .*/channel = \"$RUSTC_CHANNEL\"/" "$REPO/rust-toolchain.toml"
git -C "$REPO" add -A
git -C "$REPO" commit -qm "correct pin"
git -C "$REPO" tag -f -a v9.9.9 -m "annotated release tag" >/dev/null 2>&1

# --- build failure ----------------------------------------------------------
STUB="$TMP/stub-bin"
mkdir -p "$STUB"
cat >"$STUB/cargo" <<'STUB'
#!/bin/sh
if [ "${1:-}" = "--version" ]; then
  echo "cargo 1.93.1 (083ac5135 2025-12-15)"
  exit 0
fi
echo "stub cargo: build refused" >&2
exit 101
STUB
chmod 0755 "$STUB/cargo"

PATH="$STUB:$PATH" run --version "$V_FIX" --tag v9.9.9 --out "$OUT" --build-dir "$TMP/build" \
  >/dev/null 2>&1
rc=$?
[ "$rc" -ne 0 ] \
  && pass "a failed build exits nonzero (exit $rc)" \
  || fail "a failed build exits nonzero" "exit 0"
if [ -e "$OUT" ]; then
  leftovers=$(find "$OUT" -mindepth 1 -maxdepth 1 -printf '%f ' 2>/dev/null)
else
  leftovers=""
fi
[ -z "$leftovers" ] \
  && pass "a failed build leaves no artifact and no provenance" \
  || fail "a failed build leaves no artifact and no provenance" "left in $OUT: $leftovers"
rm -rf "$OUT"

# --- successful test-mode build --------------------------------------------
if expect_pass "a test-mode build produces a verified directory" -- \
     run --version "$V_FIX" --tag v9.9.9 --test-mode --out "$OUT" --build-dir "$TMP/build"; then
  for name in nexus_${V_FIX}_amd64 nexus-desktop_${V_FIX}_amd64.deb provenance.txt SHA256SUMS; do
    [ -s "$OUT/$name" ] \
      && pass "the test-mode directory contains $name" \
      || fail "the test-mode directory contains $name"
  done
  grep -qx 'source-clean: yes' "$OUT/provenance.txt" \
    && pass "the test-mode record states the source state" \
    || fail "the test-mode record states the source state"
  grep -qx 'release-candidate: no' "$OUT/provenance.txt" \
    && pass "the test-mode record is not a release candidate" \
    || fail "the test-mode record is not a release candidate"
  grep -qx 'status: complete' "$OUT/provenance.txt" \
    && pass "the published record is complete" \
    || fail "the published record is complete"
  expect_fail "the test-mode record fails release verification" 1 -- \
    "$REPO/packaging/release/nexus-provenance" verify --directory "$OUT" --require-release --repo "$REPO"
  expect_pass "package and executable inside the package agree" -- \
    "$REPO/packaging/release/nexus-provenance" verify --directory "$OUT"
else
  skip "test-mode record checks" "the test-mode build did not succeed"
fi

# --- the version check follows the manifest, not a constant --------------
sed -i 's/^version = "9.9.9"/version = "2.0.0"/' "$REPO/Cargo.toml"
git -C "$REPO" add -A
git -C "$REPO" commit -qm "bump the source version"
git -C "$REPO" tag -f -a v9.9.9 -m "annotated release tag" >/dev/null 2>&1
expect_fail "the old version is rejected after the manifest version changes" 1 -- \
  run --version "$V_FIX" --tag v9.9.9 --preflight-only \
  --out "$TMP/out-mut" --build-dir "$TMP/build-mut"
expect_pass "the new manifest version is accepted" -- \
  run --version 2.0.0-1 --tag v9.9.9 --preflight-only \
  --out "$TMP/out-mut-ok" --build-dir "$TMP/build-mut-ok"

# A manifest with no [package] version must fail closed, not fall back.
grep -v '^version = "2.0.0"$' "$REPO/Cargo.toml" >"$TMP/Cargo.toml.nover"
cp "$TMP/Cargo.toml.nover" "$REPO/Cargo.toml"
git -C "$REPO" add -A
git -C "$REPO" commit -qm "drop the package version"
git -C "$REPO" tag -f -a v9.9.9 -m "annotated release tag" >/dev/null 2>&1
expect_fail "a manifest without a [package] version is rejected" 1 -- \
  run --version 2.0.0-1 --tag v9.9.9 --preflight-only \
  --out "$TMP/out-mut" --build-dir "$TMP/build-mut"

printf '\n%d passed, %d failed, %d skipped\n' "$PASSED" "$FAILED" "$SKIPPED"
[ "$FAILED" -eq 0 ] || exit 1
exit 0
