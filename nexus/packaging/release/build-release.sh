#!/usr/bin/env bash
# Build one NEXUS release directory from an identified, tagged source revision.
#
#   packaging/release/build-release.sh --version <debian-version> --tag <tag>
#                                      [--arch amd64] [--out DIR]
#                                      [--build-dir DIR]
#                                      [--source-date-epoch SECONDS]
#                                      [--preflight-only] [--test-mode]
#
# Produces, in one output directory:
#   nexus_<version>_<arch>          release executable
#   nexus-desktop_<version>_<arch>.deb
#   provenance.txt                 recorded build inputs and output hashes
#   SHA256SUMS                     manifest over the three files above
#
# Clean-source rule: release mode (the default) needs an empty index, no
# modified tracked file and no untracked file anywhere; it refuses a dirty
# source. --test-mode is the controlled local experiment: it records the dirty
# paths in provenance.txt, sets source-clean: no and release-candidate: no, so
# the record can never be mistaken for a release. Always record the full commit.
#
# Tag rule: release mode needs --tag, the tag must be annotated, it must exist
# locally and it must peel to HEAD. The script never creates or moves a tag.
#
# Timestamp rule: SOURCE_DATE_EPOCH is the source commit time unless
# --source-date-epoch gives another value. The wall clock never enters an
# artifact.
#
# Path rule: rustc and the C compiler rewrite the source root, the Cargo home
# and the target directory to fixed build prefixes, so the binary does not embed
# the developer's home, the checkout path or the build directory.
#
# Completion rule: all four files are produced and verified in a hidden staging
# directory inside the output directory. The record is written as
# `status: incomplete`, `nexus-provenance finalize` turns it into
# `status: complete` only after the package, its payload and the artifact
# identities verify, and only then are the files moved into place and verified
# again. A failed run removes its own staging directory.
#
# Nothing is installed, signed or published. The script exits nonzero on any
# failure and never overwrites an existing artifact.

set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
PROV_TOOL="$HERE/nexus-provenance"
MANIFEST_TOOL="$HERE/nexus-release"

VERSION=""
TAG=""
ARCH="amd64"
OUT=""
BUILD_DIR=""
SDE_ARG=""
TEST_MODE=0
PREFLIGHT_ONLY=0

usage() {
    sed -n '2,/^set -euo/{/^set -euo/d;p}' "$0" | sed 's/^# \{0,1\}//'
    exit 2
}

die() { echo "error: $*" >&2; exit 1; }

# Read the source version from the [package] table of Cargo.toml. The table is
# tracked explicitly, so a dependency, a target or a metadata table can never
# supply the value. A missing table, a missing key or an unusable value is an
# error: this check fails closed. The identical routine exists in
# packaging/build-deb.sh; change both or neither.
cargo_package_version() {
    local manifest=$1 value
    [ -f "$manifest" ] || die "source manifest not found: $manifest"
    value="$(awk '
        /^[[:space:]]*\[/ {
            section = $0
            gsub(/[][[:space:]]/, "", section)
            next
        }
        section == "package" && /^[[:space:]]*version[[:space:]]*=/ {
            line = $0
            sub(/^[^=]*=[[:space:]]*/, "", line)
            sub(/[[:space:]]*#.*$/, "", line)
            sub(/[[:space:]]+$/, "", line)
            gsub(/"/, "", line)
            print line
            exit
        }
    ' "$manifest")"
    [ -n "$value" ] || die "no version in the [package] table of $manifest"
    case "$value" in
        [0-9]*) ;;
        *) die "the [package] version '$value' in $manifest does not start with a digit" ;;
    esac
    case "$value" in
        *[!0-9A-Za-z.+~]*)
            die "the [package] version '$value' in $manifest contains a character that cannot appear in the upstream part of a Debian version" ;;
    esac
    printf '%s\n' "$value"
}

while [ $# -gt 0 ]; do
    case "$1" in
        --version) VERSION="${2:-}"; shift 2 ;;
        --tag) TAG="${2:-}"; shift 2 ;;
        --arch) ARCH="${2:-}"; shift 2 ;;
        --out) OUT="${2:-}"; shift 2 ;;
        --build-dir) BUILD_DIR="${2:-}"; shift 2 ;;
        --source-date-epoch) SDE_ARG="${2:-}"; shift 2 ;;
        --preflight-only) PREFLIGHT_ONLY=1; shift ;;
        --test-mode) TEST_MODE=1; shift ;;
        -h|--help) usage ;;
        *) echo "unknown argument: $1" >&2; usage ;;
    esac
done

[ -n "$VERSION" ] || { echo "missing --version" >&2; usage; }
# Debian version: optional epoch, upstream starting with a digit, optional
# revision. Mirrors the check in nexus-provenance and build-deb.sh.
case "$VERSION" in
    *[!0-9A-Za-z.+~:-]*) die "version has characters outside [0-9A-Za-z.+~:-]: '$VERSION'" ;;
esac
printf '%s' "$VERSION" | grep -Eq '^([0-9]+:)?[0-9][A-Za-z0-9.+~]*(-[A-Za-z0-9.+~]+)?$' \
    || die "not a Debian package version: '$VERSION'"
if printf '%s' "$VERSION" | grep -Eq '^0[0-9]*:'; then
    die "the Debian epoch must not have a leading zero: '$VERSION'"
fi
case "$ARCH" in
    amd64|arm64|armhf|i386) ;;
    *) die "unsupported --arch: '$ARCH'" ;;
esac
if [ "$VERSION" = "0.1.0-4" ]; then
    die "0.1.0-4 is the published release candidate and must not be rebuilt"
fi

# Source-version consistency (M11.2 Gate D2.1). The Debian version is the source
# version plus a non-empty Debian revision: <source>-<revision>. This is policy
# rule 1 in M11_0_RELEASE_ENGINEERING_AUDIT.md section 6.3. The comparison is a
# literal prefix test, not an ordering test, so 0.1.0-5 and 0.1.0-10 both match
# source 0.1.0 while 0.10.0-1 and 0.1.0foo-1 do not. The supplied version is
# never rewritten. Identical routine in packaging/build-deb.sh. This runs before
# any repository query, any output path is resolved and any build starts.
SOURCE_VERSION="$(cargo_package_version "$ROOT/Cargo.toml")"
case "$VERSION" in
    "$SOURCE_VERSION"-?*) ;;
    *) die "version '$VERSION' does not use the source version '$SOURCE_VERSION' from Cargo.toml: expected '$SOURCE_VERSION-<revision>'" ;;
esac

if [ "$TEST_MODE" -eq 0 ] && [ -z "$TAG" ]; then
    die "release mode needs --tag: a release is built from an annotated tag"
fi

# --- preflight: repository identity and clean source ------------------------
GIT_ROOT="$(git -C "$ROOT" rev-parse --show-toplevel 2>/dev/null)" \
    || die "$ROOT is not inside a Git repository"
COMMIT="$(git -C "$ROOT" rev-parse --verify HEAD)" || die "cannot resolve HEAD"
TREE="$(git -C "$ROOT" rev-parse --verify 'HEAD^{tree}')" || die "cannot resolve HEAD tree"

DIRTY_ALL="$(git -C "$ROOT" status --porcelain --untracked-files=all)"

if [ "$TEST_MODE" -eq 0 ]; then
    if [ -n "$DIRTY_ALL" ]; then
        printf '%s\n' "$DIRTY_ALL" >&2
        die "release mode needs a clean index and a clean worktree (no modified, staged or untracked files)"
    fi
    SOURCE_CLEAN="yes"
    RELEASE_CANDIDATE="yes"
    UNTRACKED_NOTE="none"
else
    if [ -n "$DIRTY_ALL" ]; then
        SOURCE_CLEAN="no"
        UNTRACKED_NOTE="$(printf '%s' "$DIRTY_ALL" | tr '\n' ',' | sed 's/,$//')"
    else
        SOURCE_CLEAN="yes"
        UNTRACKED_NOTE="none"
    fi
    RELEASE_CANDIDATE="no"
fi

# --- preflight: source tag --------------------------------------------------
if [ -n "$TAG" ]; then
    case "$TAG" in
        -*|*[!0-9A-Za-z._/+~-]*) die "not a usable tag name: '$TAG'" ;;
    esac
    TAG_REF="refs/tags/$TAG"
    TAG_KIND="$(git -C "$ROOT" cat-file -t "$TAG_REF" 2>/dev/null)" \
        || die "tag '$TAG' does not exist locally"
    if [ "$TEST_MODE" -eq 0 ] && [ "$TAG_KIND" != "tag" ]; then
        die "release mode needs an annotated tag; '$TAG' is $TAG_KIND"
    fi
    TAG_COMMIT="$(git -C "$ROOT" rev-parse --verify "$TAG_REF^{commit}" 2>/dev/null)" \
        || die "tag '$TAG' does not peel to a commit"
    [ "$TAG_COMMIT" = "$COMMIT" ] \
        || die "tag '$TAG' peels to $TAG_COMMIT, not HEAD $COMMIT"
fi

# --- preflight: tools -------------------------------------------------------
command -v git >/dev/null || die "git is required"
command -v cargo >/dev/null || die "cargo is required"
command -v rustc >/dev/null || die "rustc is required"
command -v sha256sum >/dev/null || die "sha256sum is required"
command -v pkg-config >/dev/null || die "pkg-config is required"
command -v dpkg-deb >/dev/null || die "dpkg-deb is required"
command -v realpath >/dev/null || die "realpath is required"
[ -f "$ROOT/rust-toolchain.toml" ] || die "rust-toolchain.toml is missing"

# --- toolchain pin ----------------------------------------------------------
PINNED="$(sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' "$ROOT/rust-toolchain.toml")"
RUSTC_VERSION="$(rustc --version)"
CARGO_VERSION="$(cargo --version)"
if [ -n "$PINNED" ]; then
    case "$RUSTC_VERSION" in
        "rustc $PINNED "*) ;;
        *) die "rustc is '$RUSTC_VERSION' but rust-toolchain.toml pins '$PINNED'" ;;
    esac
fi

# --- SOURCE_DATE_EPOCH ------------------------------------------------------
if [ -n "$SDE_ARG" ]; then
    SOURCE_DATE_EPOCH="$SDE_ARG"
    SDE_SOURCE="--source-date-epoch"
else
    SOURCE_DATE_EPOCH="$(git -C "$ROOT" show -s --format=%ct HEAD)"
    SDE_SOURCE="source commit time"
fi
case "$SOURCE_DATE_EPOCH" in
    ''|*[!0-9]*|0*) die "SOURCE_DATE_EPOCH is not a positive decimal second count" ;;
esac
export SOURCE_DATE_EPOCH

# --- preflight: output paths ------------------------------------------------
[ -n "$OUT" ] || OUT="$ROOT/target/provenance/$VERSION"
[ -n "$BUILD_DIR" ] || BUILD_DIR="$ROOT/target/provenance/$VERSION/build"
case "$OUT" in /*) ;; *) OUT="$PWD/$OUT" ;; esac
case "$BUILD_DIR" in /*) ;; *) BUILD_DIR="$PWD/$BUILD_DIR" ;; esac
OUT="$(realpath -m -- "$OUT")"
BUILD_DIR="$(realpath -m -- "$BUILD_DIR")"

ABS_HISTORIC="$(realpath -m -- "$ROOT/target/deb")"
[ "$OUT" != "$ABS_HISTORIC" ] \
    || die "the output directory may not be the historical artifact directory target/deb"
if [ -e "$OUT" ] && [ ! -d "$OUT" ]; then
    die "the output path exists and is not a directory: $OUT"
fi
if [ -e "$BUILD_DIR" ] && [ ! -d "$BUILD_DIR" ]; then
    die "the build path exists and is not a directory: $BUILD_DIR"
fi

BINARY_NAME="nexus_${VERSION}_${ARCH}"
PACKAGE_NAME="nexus-desktop_${VERSION}_${ARCH}.deb"
for name in "$BINARY_NAME" "$PACKAGE_NAME" provenance.txt SHA256SUMS; do
    if [ -e "$OUT/$name" ]; then
        die "refusing to overwrite existing $OUT/$name"
    fi
done

# RUSTFLAGS/C{XX}FLAGS are space separated, so a path with whitespace is unsafe.
for path in "$ROOT" "$OUT" "$BUILD_DIR" "${CARGO_HOME:-$HOME/.cargo}" "$HOME"; do
    case "$path" in
        *[[:space:]]*) die "build path contains whitespace: '$path'" ;;
    esac
done

if [ "$PREFLIGHT_ONLY" -eq 1 ]; then
    echo "commit:        $COMMIT"
    echo "tree:          $TREE"
    echo "tag:           ${TAG:-none} (${TAG_KIND:-absent})"
    echo "source-clean:  $SOURCE_CLEAN (test mode: $TEST_MODE)"
    echo "version:       $VERSION ($ARCH)"
    echo "output:        $OUT"
    echo "build-dir:     $BUILD_DIR"
    echo "sde:           $SOURCE_DATE_EPOCH ($SDE_SOURCE)"
    echo "PREFLIGHT: PASS (nothing built, nothing written)"
    exit 0
fi

# --- path normalisation -----------------------------------------------------
CARGO_HOME_DIR="${CARGO_HOME:-$HOME/.cargo}"
CARGO_HOME_REAL="$(cd "$CARGO_HOME_DIR" 2>/dev/null && pwd -P || true)"
SYSROOT="$(rustc --print sysroot)"
# Rust applies the LAST matching prefix, so the broad home rule comes first and
# the specific rules follow it.
REMAP_RUST="--remap-path-prefix=$HOME=/home/user"
REMAP_RUST+=" --remap-path-prefix=$CARGO_HOME_DIR=/cargo"
if [ -n "$CARGO_HOME_REAL" ] && [ "$CARGO_HOME_REAL" != "$CARGO_HOME_DIR" ]; then
    REMAP_RUST+=" --remap-path-prefix=$CARGO_HOME_REAL=/cargo"
fi
REMAP_RUST+=" --remap-path-prefix=$SYSROOT=/rustc"
REMAP_RUST+=" --remap-path-prefix=$ROOT=/build/nexus"
REMAP_RUST+=" --remap-path-prefix=$BUILD_DIR=/build/target"

CFLAGS_VALUE="-ffile-prefix-map=$HOME=/home/user"
CFLAGS_VALUE+=" -ffile-prefix-map=$CARGO_HOME_DIR=/cargo"
if [ -n "$CARGO_HOME_REAL" ] && [ "$CARGO_HOME_REAL" != "$CARGO_HOME_DIR" ]; then
    CFLAGS_VALUE+=" -ffile-prefix-map=$CARGO_HOME_REAL=/cargo"
fi
CFLAGS_VALUE+=" -ffile-prefix-map=$ROOT=/build/nexus"
CFLAGS_VALUE+=" -ffile-prefix-map=$BUILD_DIR=/build/target"
CFLAGS_VALUE+=" -fdebug-prefix-map=$HOME=/home/user"
CFLAGS_VALUE+=" -fdebug-prefix-map=$CARGO_HOME_DIR=/cargo"
CFLAGS_VALUE+=" -fdebug-prefix-map=$ROOT=/build/nexus"
CFLAGS_VALUE+=" -fdebug-prefix-map=$BUILD_DIR=/build/target"

export CARGO_TARGET_DIR="$BUILD_DIR"
export RUSTFLAGS="$REMAP_RUST"
export CFLAGS="$CFLAGS_VALUE"
export CXXFLAGS="$CFLAGS_VALUE"
export CARGO_HOME="$CARGO_HOME_DIR"

BUILD_COMMAND="cargo build --release --locked"
BUILD_START="$(date -u +%Y-%m-%dT%H:%M:%SZ)"

mkdir -p "$OUT" "$BUILD_DIR"
STAGE="$OUT/.staging.$$"
cleanup() { rm -rf -- "$STAGE"; }
trap cleanup EXIT INT TERM
rm -rf -- "$STAGE"
mkdir -p "$STAGE"

echo "commit:        $COMMIT"
echo "tree:          $TREE"
echo "tag:           ${TAG:-none} (${TAG_KIND:-absent})"
echo "source-clean:  $SOURCE_CLEAN (test mode: $TEST_MODE)"
echo "version:       $VERSION ($ARCH)"
echo "output:        $OUT"
echo "build-dir:     $BUILD_DIR"
echo "sde:           $SOURCE_DATE_EPOCH ($SDE_SOURCE)"
echo "staging:       $STAGE"
echo "building:      $BUILD_COMMAND"

# --- build ------------------------------------------------------------------
( cd "$ROOT" && cargo build --release --locked )

BINARY_PATH="$BUILD_DIR/release/nexus"
[ -f "$BINARY_PATH" ] || die "cargo did not produce $BINARY_PATH"
install -m 0755 "$BINARY_PATH" "$STAGE/$BINARY_NAME"

# --- package ----------------------------------------------------------------
"$ROOT/packaging/build-deb.sh" \
    --binary "$STAGE/$BINARY_NAME" \
    --version "$VERSION" \
    --arch "$ARCH" \
    --out "$STAGE" \
    --source-date-epoch "$SOURCE_DATE_EPOCH"

[ -f "$STAGE/$PACKAGE_NAME" ] || die "package was not produced: $STAGE/$PACKAGE_NAME"
BUILD_END="$(date -u +%Y-%m-%dT%H:%M:%SZ)"

# --- record the environment -------------------------------------------------
os_field() { sed -n "s/^$1=//p" /etc/os-release | head -1 | sed 's/^"//; s/"$//'; }
pkg_field() {
    local value
    value="$(pkg-config --modversion "$1" 2>/dev/null)" || value="not-detected"
    [ -n "$value" ] || value="not-detected"
    printf '%s' "$value"
}
cc_version="$(cc --version 2>/dev/null | head -1)"
[ -n "$cc_version" ] || cc_version="not-detected"
ld_version="$(ld --version 2>/dev/null | head -1)"
[ -n "$ld_version" ] || ld_version="not-detected"
dpkg_version="$(dpkg-deb --version 2>/dev/null | head -1)"
[ -n "$dpkg_version" ] || dpkg_version="not-detected"
RUSTC_COMMIT="$(rustc -vV | sed -n 's/^commit-hash: //p')"
HOST_TRIPLE="$(rustc -vV | sed -n 's/^host: //p')"

if [ "$RELEASE_CANDIDATE" = "yes" ]; then
    for lib in gtk4 libadwaita-1 glib-2.0 webkitgtk-6.0 sqlite3; do
        case "$(pkg_field "$lib")" in
            not-detected) die "pkg-config cannot find $lib; a release needs it" ;;
        esac
    done
fi

FACTS="$STAGE/.provenance-facts"
: >"$FACTS"
fact() { printf '%s: %s\n' "$1" "$2" >>"$FACTS"; }

fact format-version "1"
fact provenance-format "nexus-build-provenance"
fact project "nexus-desktop"
fact package "nexus-desktop"
fact version "$VERSION"
fact architecture "$ARCH"
fact source-commit "$COMMIT"
fact source-tree "$TREE"
fact source-tag "${TAG:-none}"
fact source-clean "$SOURCE_CLEAN"
fact source-untracked "$UNTRACKED_NOTE"
fact release-candidate "$RELEASE_CANDIDATE"
fact cargo-toml-sha256 "$(cd "$ROOT" && sha256sum Cargo.toml | cut -d' ' -f1)"
fact cargo-lock-sha256 "$(cd "$ROOT" && sha256sum Cargo.lock | cut -d' ' -f1)"
fact rustc-version "$RUSTC_VERSION"
fact cargo-version "$CARGO_VERSION"
fact rustc-commit-hash "$RUSTC_COMMIT"
fact toolchain-channel "${PINNED:-unpinned}"
fact target-triple "$HOST_TRIPLE"
fact build-profile "release"
fact build-features "default (no optional Cargo features)"
fact build-command "$BUILD_COMMAND"
fact source-date-epoch "$SOURCE_DATE_EPOCH"
fact source-date-epoch-source "$SDE_SOURCE"
fact remap-path-prefix "$REMAP_RUST"
fact c-compiler-flags "$CFLAGS_VALUE"
fact os-name "$(os_field NAME)"
fact os-version "$(os_field VERSION_ID)"
fact kernel "$(uname -r)"
fact host-architecture "$(uname -m)"
fact c-compiler "$cc_version"
fact linker "$ld_version"
fact pkg-config-gtk4 "$(pkg_field gtk4)"
fact pkg-config-libadwaita-1 "$(pkg_field libadwaita-1)"
fact pkg-config-glib-2.0 "$(pkg_field glib-2.0)"
fact pkg-config-webkitgtk-6.0 "$(pkg_field webkitgtk-6.0)"
fact pkg-config-sqlite3 "$(pkg_field sqlite3)"
fact dpkg-deb-version "$dpkg_version"
fact binary-file "$BINARY_NAME"
fact package-file "$PACKAGE_NAME"
fact build-start-utc "$BUILD_START"
fact build-end-utc "$BUILD_END"
fact status "incomplete"

"$PROV_TOOL" write --directory "$STAGE" --facts "$FACTS"
rm -f -- "$FACTS"

# --- checksum manifest, then completion: verify, then record ----------------
"$MANIFEST_TOOL" create-manifest \
    --directory "$STAGE" \
    --artifact "$BINARY_NAME" \
    --artifact "$PACKAGE_NAME" \
    --artifact provenance.txt >/dev/null

if [ "$RELEASE_CANDIDATE" = "yes" ]; then
    "$PROV_TOOL" finalize --directory "$STAGE" --repo "$ROOT" --require-release
else
    "$PROV_TOOL" finalize --directory "$STAGE"
fi

# --- publish, then verify in place ------------------------------------------
for name in "$BINARY_NAME" "$PACKAGE_NAME" provenance.txt SHA256SUMS; do
    if [ -e "$OUT/$name" ]; then
        die "refusing to overwrite existing $OUT/$name"
    fi
done
for name in "$BINARY_NAME" "$PACKAGE_NAME" provenance.txt SHA256SUMS; do
    mv -f -- "$STAGE/$name" "$OUT/$name"
done
rm -rf -- "$STAGE"

if [ "$RELEASE_CANDIDATE" = "yes" ]; then
    VERIFY_ARGS=(--require-release --repo "$ROOT")
else
    VERIFY_ARGS=()
fi
if ! "$PROV_TOOL" verify --directory "$OUT" "${VERIFY_ARGS[@]+"${VERIFY_ARGS[@]}"}"; then
    # The published files are this run's own output; remove them so a failed
    # run cannot leave a directory that looks finished.
    for name in "$BINARY_NAME" "$PACKAGE_NAME" provenance.txt SHA256SUMS; do
        rm -f -- "$OUT/$name"
    done
    die "published artifacts failed verification and were removed"
fi

# --- path measurement -------------------------------------------------------
count_path() {
    if command -v strings >/dev/null 2>&1; then
        strings -a "$OUT/$BINARY_NAME" | grep -c -- "$1" || true
    else
        printf '0'
    fi
}
echo "embedded-paths: checkout=$(count_path "$ROOT") home=$(count_path "$HOME") cargo-home=$(count_path "$CARGO_HOME_DIR")"
echo "RESULT: PASS (release-candidate: $RELEASE_CANDIDATE, source-clean: $SOURCE_CLEAN)"
echo "directory: $OUT"
