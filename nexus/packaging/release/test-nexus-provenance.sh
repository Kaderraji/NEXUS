#!/usr/bin/env bash
# Deterministic tests for packaging/release/nexus-provenance (M11.2, Gate C2).
#
# Every case runs in a temporary directory that is removed on exit. The
# fixtures are synthetic files: a minimal ELF header and a real .deb built by
# dpkg-deb. No real release artifact, no historical package and no repository
# file is modified.
#
# Usage: bash packaging/release/test-nexus-provenance.sh
# Exit: 0 if every case passed, nonzero otherwise.

set -u
umask 077

HERE=$(cd "$(dirname "$0")" && pwd)
TOOL="$HERE/nexus-provenance"
MANIFEST_TOOL="$HERE/nexus-release"

for tool in dpkg-deb python3 git; do
  command -v "$tool" >/dev/null 2>&1 || {
    echo "error: $tool is required by this suite and is not installed" >&2
    exit 1
  }
done

TMP=$(mktemp -d "${TMPDIR:-/tmp}/nexus-m11-2-tests.XXXXXX")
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

BINARY_NAME="nexus_9.9.9_amd64"
PACKAGE_NAME="nexus-desktop_9.9.9_amd64.deb"

# A minimal little-endian ELF header with the given e_machine. Enough for the
# architecture check; it is deliberately not a runnable program.
make_elf() {
  python3 - "$1" "$2" <<'PY'
import struct
import sys

path, machine = sys.argv[1], int(sys.argv[2])
header = bytearray(64)
header[0:4] = b"\x7fELF"
header[4] = 2          # 64-bit
header[5] = 1          # little endian
header[6] = 1          # version
struct.pack_into("<H", header, 16, 2)          # ET_EXEC
struct.pack_into("<H", header, 18, machine)    # e_machine
struct.pack_into("<I", header, 20, 1)          # e_version
with open(path, "wb") as handle:
    handle.write(bytes(header) + b"synthetic payload\n")
PY
}

# make_deb <binary> <destination> [version] [arch] [payload path]
make_deb() {
  local binary=$1 destination=$2 version=${3:-9.9.9} arch=${4:-amd64}
  local payload=${5:-usr/bin/nexus}
  local stage
  stage=$(mktemp -d "$TMP/deb.XXXXXX")
  mkdir -p "$stage/$(dirname "$payload")" "$stage/DEBIAN"
  cp -- "$binary" "$stage/$payload"
  chmod 0755 "$stage/$payload"
  # dpkg-deb refuses a staging tree that is not 0755..0775, and the suite runs
  # with umask 077, so the modes are set explicitly here.
  chmod -R a+rX -- "$stage"
  chmod 0755 "$stage" "$stage/DEBIAN"
  cat >"$stage/DEBIAN/control" <<CONTROL
Package: nexus-desktop
Version: $version
Architecture: $arch
Maintainer: Test <test@example.invalid>
Description: synthetic package
CONTROL
  dpkg-deb --build --root-owner-group "$stage" "$destination" >/dev/null 2>&1
  local rc=$?
  rm -rf -- "$stage"
  return $rc
}

write_facts() {
  cat >"$1" <<FACTS
format-version: 1
provenance-format: nexus-build-provenance
project: nexus-desktop
package: nexus-desktop
version: 9.9.9
architecture: amd64
source-commit: 0123456789abcdef0123456789abcdef01234567
source-tree: fedcba9876543210fedcba9876543210fedcba98
source-tag: v9.9.9
source-clean: yes
source-untracked: none
release-candidate: no
cargo-toml-sha256: 1111111111111111111111111111111111111111111111111111111111111111
cargo-lock-sha256: 2222222222222222222222222222222222222222222222222222222222222222
rustc-version: rustc 1.93.1 (01f6ddf75 2026-02-11)
cargo-version: cargo 1.93.1 (083ac5135 2025-12-15)
rustc-commit-hash: 01f6ddf7588f42ae2d7eb0a2f21d44e8e96674cf
toolchain-channel: 1.93.1
target-triple: x86_64-unknown-linux-gnu
build-profile: release
build-features: default (no optional Cargo features)
build-command: cargo build --release --locked
source-date-epoch: 1797156000
source-date-epoch-source: source commit time
remap-path-prefix: --remap-path-prefix=/build/nexus=/cargo
c-compiler-flags: -ffile-prefix-map=/build/nexus=/build/nexus
os-name: Ubuntu
os-version: 26.04
kernel: 7.0.0-44-generic
host-architecture: x86_64
c-compiler: cc (Ubuntu 15.2.0-16ubuntu1) 15.2.0
linker: GNU ld (GNU Binutils for Ubuntu) 2.46
pkg-config-gtk4: 4.22.4
pkg-config-libadwaita-1: 1.9.1
pkg-config-glib-2.0: 2.88.0
pkg-config-webkitgtk-6.0: 2.52.6
pkg-config-sqlite3: 3.46.1
dpkg-deb-version: Debian 'dpkg-deb' package archive backend version 1.23.7 (amd64).
binary-file: $BINARY_NAME
package-file: $PACKAGE_NAME
build-start-utc: 2026-12-13T00:00:00Z
build-end-utc: 2026-12-13T00:01:00Z
status: incomplete
FACTS
}

# make_fixture <dir> <machine> : a complete, verified release directory
make_fixture() {
  local dir=$1 machine=${2:-62}
  mkdir -p "$dir"
  make_elf "$dir/$BINARY_NAME" "$machine" || return 1
  make_deb "$dir/$BINARY_NAME" "$dir/$PACKAGE_NAME" 9.9.9 amd64 || return 1
  write_facts "$dir/facts"
  "$TOOL" write --directory "$dir" --facts "$dir/facts" >/dev/null || return 1
  rm -f "$dir/facts"
  "$MANIFEST_TOOL" create-manifest --directory "$dir" >/dev/null || return 1
  "$TOOL" finalize --directory "$dir" >/dev/null || return 1
}

remanifest() {
  "$MANIFEST_TOOL" create-manifest --directory "$1" --overwrite >/dev/null
}

# Recompute the package size/hash in the record after replacing the package.
refresh_package_fields() {
  local dir=$1 hash size
  hash=$(sha256sum "$dir/$PACKAGE_NAME" | cut -d' ' -f1)
  size=$(wc -c <"$dir/$PACKAGE_NAME")
  sed -i "s/^package-size: .*/package-size: $size/; s/^package-sha256: .*/package-sha256: $hash/" \
    "$dir/provenance.txt"
}

make_fixture "$TMP/base" || { echo "fixture setup failed" >&2; exit 1; }

copy_fixture() { cp -a "$TMP/base" "$TMP/$1"; echo "$TMP/$1"; }

# --- positive cases ---------------------------------------------------------
expect_pass "verify succeeds on a well-formed release directory" -- \
  "$TOOL" verify --directory "$TMP/base"

expect_pass "verify is repeatable" -- "$TOOL" verify --directory "$TMP/base"

D=$(copy_fixture hidden-ok)
printf 'ignored\n' >"$D/.hidden"
expect_pass "a hidden file in the release directory is ignored" -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture write-ok)
rm -f "$D/provenance.txt"
write_facts "$D/facts2"
expect_pass "write creates provenance.txt" -- \
  "$TOOL" write --directory "$D" --facts "$D/facts2"
expect_fail "write refuses to overwrite provenance.txt" 2 -- \
  "$TOOL" write --directory "$D" --facts "$D/facts2"
"$TOOL" write --directory "$D" --facts "$D/facts2" --overwrite >/dev/null 2>&1 \
  && pass "write --overwrite is allowed" || fail "write --overwrite is allowed"

D=$(copy_fixture facts-missing)
write_facts "$D/facts3"
sed -i '/^status: /d' "$D/facts3"
expect_fail "write refuses a facts file with a missing field" 2 -- \
  "$TOOL" write --directory "$D" --facts "$D/facts3" --overwrite

D=$(copy_fixture facts-unknown)
write_facts "$D/facts4"
printf 'extra-field: value\n' >>"$D/facts4"
expect_fail "write refuses an unknown facts field" 2 -- \
  "$TOOL" write --directory "$D" --facts "$D/facts4" --overwrite

D=$(copy_fixture facts-bad-version)
write_facts "$D/facts5"
sed -i 's/^version: .*/version: 9.9.9_beta/' "$D/facts5"
expect_fail "write refuses a version that is not a Debian version" 2 -- \
  "$TOOL" write --directory "$D" --facts "$D/facts5" --overwrite

D=$(copy_fixture facts-bad-arch)
write_facts "$D/facts6"
sed -i 's/^architecture: .*/architecture: riscv64/' "$D/facts6"
expect_fail "write refuses an unsupported architecture" 2 -- \
  "$TOOL" write --directory "$D" --facts "$D/facts6" --overwrite

D=$(copy_fixture facts-name-mismatch)
write_facts "$D/facts7"
sed -i 's/^binary-file: .*/binary-file: nexus_9.9.9_arm64/' "$D/facts7"
expect_fail "write refuses a binary name that disagrees with the version" 2 -- \
  "$TOOL" write --directory "$D" --facts "$D/facts7" --overwrite

D=$(copy_fixture write-complete-refused)
write_facts "$D/facts8"
sed -i 's/^status: .*/status: complete/' "$D/facts8"
expect_fail "write refuses to record status complete" 2 -- \
  "$TOOL" write --directory "$D" --facts "$D/facts8" --overwrite

# --- finalize (completion ordering) ----------------------------------------
D=$(copy_fixture finalize-ok)
rm -f "$D/provenance.txt" "$D/SHA256SUMS"
write_facts "$D/facts9"
"$TOOL" write --directory "$D" --facts "$D/facts9" >/dev/null
rm -f "$D/facts9"
"$MANIFEST_TOOL" create-manifest --directory "$D" >/dev/null
grep -q '^status: incomplete$' "$D/provenance.txt" \
  && pass "write leaves the record incomplete" \
  || fail "write leaves the record incomplete"
expect_pass "finalize turns incomplete into complete" -- \
  "$TOOL" finalize --directory "$D"
grep -q '^status: complete$' "$D/provenance.txt" \
  && pass "finalize records status complete" \
  || fail "finalize records status complete"
expect_fail "finalize refuses a record that is already complete" 2 -- \
  "$TOOL" finalize --directory "$D"

D=$(copy_fixture finalize-bad-package)
rm -f "$D/provenance.txt" "$D/SHA256SUMS"
write_facts "$D/facts10"
"$TOOL" write --directory "$D" --facts "$D/facts10" >/dev/null
rm -f "$D/facts10"
"$MANIFEST_TOOL" create-manifest --directory "$D" >/dev/null
printf 'x' >>"$D/$PACKAGE_NAME"
expect_fail "finalize refuses a package that no longer matches" 1 -- \
  "$TOOL" finalize --directory "$D"
grep -q '^status: incomplete$' "$D/provenance.txt" \
  && pass "a failed finalize leaves the record incomplete" \
  || fail "a failed finalize leaves the record incomplete"

# --- negative cases: tampered or malformed input ---------------------------
D=$(copy_fixture modified-binary)
printf 'x' >>"$D/$BINARY_NAME"
expect_fail "modified executable is rejected" 1 -- "$TOOL" verify --directory "$D"

D=$(copy_fixture modified-package)
printf 'x' >>"$D/$PACKAGE_NAME"
expect_fail "modified package is rejected" 1 -- "$TOOL" verify --directory "$D"

D=$(copy_fixture modified-provenance)
printf 'extra: line\n' >>"$D/provenance.txt"
expect_fail "modified provenance is rejected" 1 -- "$TOOL" verify --directory "$D"

D=$(copy_fixture missing-file)
rm -f "$D/$PACKAGE_NAME"
expect_fail "missing artifact is rejected" 1 -- "$TOOL" verify --directory "$D"

D=$(copy_fixture duplicate-entry)
first=$(head -1 "$D/SHA256SUMS")
printf '%s\n' "$first" >>"$D/SHA256SUMS"
expect_fail "duplicate manifest entry is rejected" 1 -- "$TOOL" verify --directory "$D"

D=$(copy_fixture malformed-line)
printf 'not a checksum line\n' >>"$D/SHA256SUMS"
expect_fail "malformed manifest line is rejected" 1 -- "$TOOL" verify --directory "$D"

D=$(copy_fixture uppercase-hash)
sed -i '1s/^./A/' "$D/SHA256SUMS"
expect_fail "uppercase or truncated hash is rejected" 1 -- "$TOOL" verify --directory "$D"

D=$(copy_fixture traversal)
printf '%s  ../evil\n' "$(sha256sum "$D/$BINARY_NAME" | cut -d' ' -f1)" >>"$D/SHA256SUMS"
expect_fail "path traversal in the manifest is rejected" 1 -- "$TOOL" verify --directory "$D"

D=$(copy_fixture absolute-path)
printf '%s  /etc/passwd\n' "$(sha256sum "$D/$BINARY_NAME" | cut -d' ' -f1)" >>"$D/SHA256SUMS"
expect_fail "absolute path in the manifest is rejected" 1 -- "$TOOL" verify --directory "$D"

D=$(copy_fixture unsupported-version)
sed -i 's/^format-version: .*/format-version: 2/' "$D/provenance.txt"
remanifest "$D"
expect_fail "unsupported provenance format version is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture missing-field)
sed -i '/^status: /d' "$D/provenance.txt"
remanifest "$D"
expect_fail "missing mandatory provenance field is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture bad-commit)
sed -i 's/^source-commit: .*/source-commit: deadbeef/' "$D/provenance.txt"
remanifest "$D"
expect_fail "short source commit is rejected" 1 -- "$TOOL" verify --directory "$D"

D=$(copy_fixture bad-commit-chars)
sed -i 's/^source-commit: .*/source-commit: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz/' \
  "$D/provenance.txt"
remanifest "$D"
expect_fail "non-hex source commit is rejected" 1 -- "$TOOL" verify --directory "$D"

D=$(copy_fixture extra-file)
printf 'unexpected\n' >"$D/extra.txt"
expect_fail "unexpected extra file is rejected" 1 -- "$TOOL" verify --directory "$D"

D=$(copy_fixture wrong-binary-hash)
sed -i 's/^binary-sha256: .*/binary-sha256: 3333333333333333333333333333333333333333333333333333333333333333/' \
  "$D/provenance.txt"
remanifest "$D"
expect_fail "binary hash mismatch against provenance is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture wrong-package-size)
sed -i 's/^package-size: .*/package-size: 1/' "$D/provenance.txt"
remanifest "$D"
expect_fail "package size mismatch against provenance is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture duplicate-provenance-key)
sed -i '2a status: complete' "$D/provenance.txt"
remanifest "$D"
expect_fail "duplicate provenance key is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture wrong-format-name)
sed -i 's/^provenance-format: .*/provenance-format: something-else/' "$D/provenance.txt"
remanifest "$D"
expect_fail "wrong provenance format name is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture status-incomplete)
sed -i 's/^status: .*/status: incomplete/' "$D/provenance.txt"
remanifest "$D"
expect_fail "incomplete build status is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture no-manifest)
rm -f "$D/SHA256SUMS"
expect_fail "missing manifest is rejected" 1 -- "$TOOL" verify --directory "$D"

D=$(copy_fixture symlink-artifact)
rm -f "$D/$BINARY_NAME"
ln -s /etc/hostname "$D/$BINARY_NAME"
expect_fail "a symlinked artifact is rejected" 1 -- "$TOOL" verify --directory "$D"

expect_fail "missing release directory is a usage error" 2 -- \
  "$TOOL" verify --directory "$TMP/does-not-exist"

# --- M1: the packaged executable must be the recorded one ------------------
D=$(copy_fixture package-other-binary)
make_elf "$TMP/other-binary" 62
printf 'different\n' >>"$TMP/other-binary"
make_deb "$TMP/other-binary" "$D/$PACKAGE_NAME" 9.9.9 amd64
refresh_package_fields "$D"
remanifest "$D"
expect_fail "a package with a different executable is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture package-missing-executable)
make_deb "$TMP/other-binary" "$D/$PACKAGE_NAME" 9.9.9 amd64 usr/share/nexus.txt
refresh_package_fields "$D"
remanifest "$D"
expect_fail "a package without the expected executable is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture package-unexpected-path)
make_deb "$D/$BINARY_NAME" "$D/$PACKAGE_NAME" 9.9.9 amd64 usr/local/bin/nexus
refresh_package_fields "$D"
remanifest "$D"
expect_fail "an executable at an unexpected path is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture package-truncated)
head -c 200 "$D/$PACKAGE_NAME" >"$TMP/truncated.deb"
cp -- "$TMP/truncated.deb" "$D/$PACKAGE_NAME"
refresh_package_fields "$D"
remanifest "$D"
expect_fail "an unreadable package is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture package-bad-control-version)
make_deb "$D/$BINARY_NAME" "$TMP/9.9.8.deb" 9.9.8 amd64
cp -- "$TMP/9.9.8.deb" "$D/$PACKAGE_NAME"
refresh_package_fields "$D"
remanifest "$D"
expect_fail "package control version that disagrees with the record is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture package-bad-control-arch)
make_deb "$D/$BINARY_NAME" "$TMP/arm.deb" 9.9.9 arm64
cp -- "$TMP/arm.deb" "$D/$PACKAGE_NAME"
refresh_package_fields "$D"
remanifest "$D"
expect_fail "package control architecture that disagrees is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

if command -v ar >/dev/null 2>&1 && command -v tar >/dev/null 2>&1; then
  D=$(copy_fixture package-duplicate-executable)
  w="$TMP/rewrap"
  rm -rf "$w"; mkdir -p "$w"
  ( cd "$w" && ar x "$D/$PACKAGE_NAME" ) >/dev/null 2>&1
  control=$(cd "$w" && ls control.tar* 2>/dev/null | head -1)
  if [ -n "$control" ]; then
    ( cd "$w" && mkdir -p payload/usr/bin && cp "$D/$BINARY_NAME" payload/usr/bin/nexus
      cd payload && tar --format=gnu -cf ../data.tar ./usr/bin/nexus ./usr/bin/nexus 2>/dev/null )
    ( cd "$w" && ar rc "$TMP/dup.deb" debian-binary "$control" data.tar ) >/dev/null 2>&1
    cp -- "$TMP/dup.deb" "$D/$PACKAGE_NAME"
    refresh_package_fields "$D"
    remanifest "$D"
    expect_fail "a package with two entries for the executable is rejected" 1 -- \
      "$TOOL" verify --directory "$D"
  else
    skip "duplicate executable entry" "could not repack the fixture"
  fi
else
  skip "duplicate executable entry" "ar or tar is not installed"
fi

# --- M2: version, architecture and file-name agreement ---------------------
D=$(copy_fixture name-version-mismatch)
sed -i 's/^version: .*/version: 0.1.0-4/' "$D/provenance.txt"
remanifest "$D"
expect_fail "a record version that disagrees with the file names is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture name-arch-mismatch)
sed -i 's/^architecture: .*/architecture: arm64/' "$D/provenance.txt"
remanifest "$D"
expect_fail "a record architecture that disagrees with the file names is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture bad-version-string)
sed -i 's/^version: .*/version: 9.9.9_beta/' "$D/provenance.txt"
remanifest "$D"
expect_fail "a malformed version string is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture elf-arch-mismatch)
printf '' >"$TMP/empty"
rm -f "$D/$BINARY_NAME"
make_elf "$D/$BINARY_NAME" 183
sed -i "s/^binary-size: .*/binary-size: $(wc -c <"$D/$BINARY_NAME")/" "$D/provenance.txt"
sed -i "s/^binary-sha256: .*/binary-sha256: $(sha256sum "$D/$BINARY_NAME" | cut -d' ' -f1)/" \
  "$D/provenance.txt"
make_deb "$D/$BINARY_NAME" "$D/$PACKAGE_NAME" 9.9.9 amd64
refresh_package_fields "$D"
remanifest "$D"
expect_fail "an executable whose ELF machine disagrees is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

D=$(copy_fixture not-elf)
printf 'not an elf file at all\n' >"$D/$BINARY_NAME"
sed -i "s/^binary-size: .*/binary-size: $(wc -c <"$D/$BINARY_NAME")/" "$D/provenance.txt"
sed -i "s/^binary-sha256: .*/binary-sha256: $(sha256sum "$D/$BINARY_NAME" | cut -d' ' -f1)/" \
  "$D/provenance.txt"
make_deb "$D/$BINARY_NAME" "$D/$PACKAGE_NAME" 9.9.9 amd64
refresh_package_fields "$D"
remanifest "$D"
expect_fail "an executable that is not ELF is rejected" 1 -- \
  "$TOOL" verify --directory "$D"

# --- M3: release qualification --------------------------------------------
D=$(copy_fixture test-mode-rejected)
sed -i 's/^release-candidate: .*/release-candidate: no/; s/^source-clean: .*/source-clean: no/' \
  "$D/provenance.txt"
remanifest "$D"
expect_fail "a test-mode record is rejected by --require-release" 1 -- \
  "$TOOL" verify --directory "$D" --require-release

D=$(copy_fixture release-no-tag)
sed -i 's/^source-tag: .*/source-tag: none/' "$D/provenance.txt"
sed -i 's/^release-candidate: .*/release-candidate: yes/' "$D/provenance.txt"
remanifest "$D"
expect_fail "a release record without a tag is rejected" 1 -- \
  "$TOOL" verify --directory "$D" --require-release --repo "$TMP"

# A small Git repository for the release-source checks.
REPO="$TMP/repo"
make_repo() {
  rm -rf "$REPO"; mkdir -p "$REPO"
  git init -q "$REPO"
  git -C "$REPO" config user.email "test@example.invalid"
  git -C "$REPO" config user.name "Test"
  git -C "$REPO" config commit.gpgsign false
  printf 'out/\n' >"$REPO/.gitignore"
  printf 'source\n' >"$REPO/source.txt"
  git -C "$REPO" add -A
  git -C "$REPO" commit -qm "release source"
}

# make_release_dir <dir> <tag> <commit> <tree>
make_release_dir() {
  local dir=$1 tag=$2 commit=$3 tree=$4
  mkdir -p "$dir"
  make_elf "$dir/$BINARY_NAME" 62 || return 1
  make_deb "$dir/$BINARY_NAME" "$dir/$PACKAGE_NAME" 9.9.9 amd64 || return 1
  write_facts "$dir/facts"
  sed -i "s/^source-commit: .*/source-commit: $commit/; s/^source-tree: .*/source-tree: $tree/; s/^source-tag: .*/source-tag: $tag/; s/^release-candidate: .*/release-candidate: yes/" \
    "$dir/facts"
  "$TOOL" write --directory "$dir" --facts "$dir/facts" >/dev/null || return 1
  rm -f "$dir/facts"
  "$MANIFEST_TOOL" create-manifest --directory "$dir" >/dev/null || return 1
  "$TOOL" finalize --directory "$dir" >/dev/null || return 1
}

if make_repo; then
  COMMIT=$(git -C "$REPO" rev-parse HEAD)
  TREE=$(git -C "$REPO" rev-parse 'HEAD^{tree}')
  OUT="$REPO/out"
  git -C "$REPO" tag -a v9.9.9 -m "annotated release tag"

  make_release_dir "$OUT" v9.9.9 "$COMMIT" "$TREE" \
    || fail "release fixture setup"
  expect_pass "a clean annotated-tagged record passes --require-release" -- \
    "$TOOL" verify --directory "$OUT" --require-release --repo "$REPO"

  git -C "$REPO" tag light9 "$COMMIT"
  D=$(copy_fixture release-lightweight)
  sed -i "s/^source-commit: .*/source-commit: $COMMIT/; s/^source-tree: .*/source-tree: $TREE/; s/^source-tag: .*/source-tag: light9/; s/^release-candidate: .*/release-candidate: yes/" \
    "$D/provenance.txt"
  remanifest "$D"
  expect_fail "a lightweight tag is rejected in release verification" 1 -- \
    "$TOOL" verify --directory "$D" --require-release --repo "$REPO"

  printf 'dirty\n' >"$REPO/untracked.txt"
  expect_fail "a dirty worktree is rejected in release verification" 1 -- \
    "$TOOL" verify --directory "$OUT" --require-release --repo "$REPO"
  rm -f "$REPO/untracked.txt"

  git -C "$REPO" tag -a v0.0.1 -m "older" "$COMMIT"
  printf 'more\n' >>"$REPO/source.txt"
  git -C "$REPO" add -A
  git -C "$REPO" commit -qm "second"
  D=$(copy_fixture release-head-mismatch)
  sed -i "s/^source-commit: .*/source-commit: $COMMIT/; s/^source-tree: .*/source-tree: $TREE/; s/^source-tag: .*/source-tag: v9.9.9/; s/^release-candidate: .*/release-candidate: yes/" \
    "$D/provenance.txt"
  remanifest "$D"
  expect_fail "a record whose commit is not HEAD is rejected" 1 -- \
    "$TOOL" verify --directory "$D" --require-release --repo "$REPO"

  D=$(copy_fixture release-tag-moved)
  NEWHEAD=$(git -C "$REPO" rev-parse HEAD)
  NEWTREE=$(git -C "$REPO" rev-parse 'HEAD^{tree}')
  sed -i "s/^source-commit: .*/source-commit: $NEWHEAD/; s/^source-tree: .*/source-tree: $NEWTREE/; s/^source-tag: .*/source-tag: v0.0.1/; s/^release-candidate: .*/release-candidate: yes/" \
    "$D/provenance.txt"
  remanifest "$D"
  expect_fail "a tag that does not peel to the recorded commit is rejected" 1 -- \
    "$TOOL" verify --directory "$D" --require-release --repo "$REPO"

  D=$(copy_fixture release-missing-tag)
  sed -i "s/^source-commit: .*/source-commit: $NEWHEAD/; s/^source-tree: .*/source-tree: $NEWTREE/; s/^source-tag: .*/source-tag: v0.0.0/; s/^release-candidate: .*/release-candidate: yes/" \
    "$D/provenance.txt"
  remanifest "$D"
  expect_fail "a tag that does not exist is rejected" 1 -- \
    "$TOOL" verify --directory "$D" --require-release --repo "$REPO"

  expect_fail "release verification without a repository is rejected" 1 -- \
    "$TOOL" verify --directory "$D" --require-release --repo "$TMP/no-repo-here"
else
  fail "git repository fixture" "could not create a test repository"
fi

# ---------------------------------------------------------------------------
printf '\n%d passed, %d failed, %d skipped\n' "$PASSED" "$FAILED" "$SKIPPED"
[ "$FAILED" -eq 0 ] || exit 1
exit 0
