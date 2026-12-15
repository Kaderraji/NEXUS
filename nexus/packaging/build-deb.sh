#!/usr/bin/env bash
# Builds the nexus-desktop Debian package from an already built release binary.
#
# Run this inside the release target environment (Ubuntu 24.04 LTS for the
# first target): dpkg-shlibdeps reads the binary's real shared-library
# requirements from that system, so the Depends line matches the binary and not
# the Cargo manifest.
#
#   nexus/packaging/build-deb.sh --binary <path> --version <debian-version>
#                                 [--arch amd64] [--out <dir>]
#                                 [--source-date-epoch <seconds>]
#                                 [--allow-historical] [--overwrite]
#
# The script never installs anything and never touches the source tree. It
# writes a staging tree under a fresh private temporary directory and the .deb
# under the output directory only. Nothing pre-existing is replaced unless
# --overwrite is given, and a failed run removes its own temporary package.
#
# Timestamp policy (M11.2): every timestamp that enters the package comes from
# SOURCE_DATE_EPOCH. The value is `--source-date-epoch`, else the environment,
# else the source commit time. The current wall-clock time is never used and
# there is no silent fallback: if no value can be determined the script stops.
# The locale is pinned to C and the timezone to UTC, so the changelog date does
# not depend on the caller.
#
# Installed-Size policy (M11.2): the value is computed from the payload file
# sizes, rounded up to whole KiB per file. It does not use `du`, so it does not
# depend on block allocation, the filesystem type or $TMPDIR. Control metadata
# under DEBIAN/ is excluded. Symlinks count as their target path length, as
# `du --apparent-size` would; sparse files count their apparent size.
set -euo pipefail

# Pin the locale and the timezone before anything formats a date with a name.
export LC_ALL=C
export TZ=UTC
# Pin the file creation modes: the staging tree must not inherit a caller's
# umask, and dpkg-deb rejects a control directory that is not 0755..0775.
umask 022

BINARY=""
VERSION=""
ARCH="amd64"
OUT=""
SDE_ARG=""
ALLOW_HISTORICAL=0
OVERWRITE=0

usage() {
    sed -n '2,/^set -euo/{/^set -euo/d;p}' "$0" | sed 's/^# \{0,1\}//'
    exit 2
}

die() { echo "error: $*" >&2; exit 1; }

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"

# Read the source version from the [package] table of Cargo.toml. The table is
# tracked explicitly, so a dependency, a target or a metadata table can never
# supply the value. A missing table, a missing key or an unusable value is an
# error: this check fails closed. The identical routine exists in
# release/build-release.sh; change both or neither.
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
        --binary) BINARY="${2:-}"; shift 2 ;;
        --version) VERSION="${2:-}"; shift 2 ;;
        --arch) ARCH="${2:-}"; shift 2 ;;
        --out) OUT="${2:-}"; shift 2 ;;
        --source-date-epoch) SDE_ARG="${2:-}"; shift 2 ;;
        --allow-historical) ALLOW_HISTORICAL=1; shift ;;
        --overwrite) OVERWRITE=1; shift ;;
        -h|--help) usage ;;
        *) echo "unknown argument: $1" >&2; usage ;;
    esac
done

[ -n "$BINARY" ] || { echo "missing --binary" >&2; usage; }
[ -n "$VERSION" ] || { echo "missing --version (there is no default)" >&2; usage; }
[ -f "$BINARY" ] || die "binary not found: $BINARY"

# Debian version: optional epoch, upstream starting with a digit, optional
# revision. No leading zero on the epoch.
if ! printf '%s' "$VERSION" | grep -Eq '^([0-9]+:)?[0-9][A-Za-z0-9.+~]*(-[A-Za-z0-9.+~]+)?$'; then
    die "not a Debian package version: '$VERSION'"
fi
if printf '%s' "$VERSION" | grep -Eq '^0[0-9]*:'; then
    die "the Debian epoch must not have a leading zero: '$VERSION'"
fi
case "$ARCH" in
    amd64|arm64|armhf|i386) ;;
    *) die "unsupported --arch: '$ARCH'" ;;
esac

if [ "$VERSION" = "0.1.0-4" ] && [ "$ALLOW_HISTORICAL" -eq 0 ]; then
    die "0.1.0-4 is the published release candidate and must not be rebuilt (use --allow-historical only to reproduce it deliberately)"
fi

# Source-version consistency (M11.2 Gate D2.1). The Debian version is the source
# version plus a non-empty Debian revision: <source>-<revision>. This is policy
# rule 1 in M11_0_RELEASE_ENGINEERING_AUDIT.md section 6.3. The comparison is a
# literal prefix test, not an ordering test, so 0.1.0-5 and 0.1.0-10 both match
# source 0.1.0 while 0.10.0-1 and 0.1.0foo-1 do not. The supplied version is
# never rewritten. Identical routine in release/build-release.sh.
SOURCE_VERSION="$(cargo_package_version "$ROOT/Cargo.toml")"
case "$VERSION" in
    "$SOURCE_VERSION"-?*) ;;
    *) die "version '$VERSION' does not use the source version '$SOURCE_VERSION' from Cargo.toml: expected '$SOURCE_VERSION-<revision>'" ;;
esac

command -v dpkg-deb >/dev/null || die "dpkg-deb is required"
command -v dpkg-shlibdeps >/dev/null || die "dpkg-shlibdeps is required"

[ -n "$OUT" ] || OUT="$ROOT/target/deb"
PACKAGE="$OUT/nexus-desktop_${VERSION}_${ARCH}.deb"

# --- output checks: nothing is created or replaced before this point --------
if [ -e "$OUT" ] && [ ! -d "$OUT" ]; then
    die "the output path exists and is not a directory: $OUT"
fi
if [ -e "$PACKAGE" ] && [ "$OVERWRITE" -eq 0 ]; then
    die "refusing to overwrite the existing package $PACKAGE (use --overwrite)"
fi

# Resolve SOURCE_DATE_EPOCH. Priority: explicit argument, environment, source
# commit time. No wall-clock fallback.
if [ -n "$SDE_ARG" ]; then
    SOURCE_DATE_EPOCH="$SDE_ARG"
    SDE_ORIGIN="--source-date-epoch"
elif [ -n "${SOURCE_DATE_EPOCH:-}" ]; then
    SDE_ORIGIN="environment"
elif SDE_GIT=$(
    git -C "$ROOT" show -s --format=%ct HEAD 2>/dev/null
) && [ -n "$SDE_GIT" ]; then
    SOURCE_DATE_EPOCH="$SDE_GIT"
    SDE_ORIGIN="source commit time"
else
    die "cannot determine SOURCE_DATE_EPOCH: give --source-date-epoch or set SOURCE_DATE_EPOCH"
fi
case "$SOURCE_DATE_EPOCH" in
    ''|*[!0-9]*) die "SOURCE_DATE_EPOCH is not a decimal second count: '$SOURCE_DATE_EPOCH'" ;;
    0) die "SOURCE_DATE_EPOCH must not be 0" ;;
    0[0-9]*) die "SOURCE_DATE_EPOCH has a leading zero: '$SOURCE_DATE_EPOCH'" ;;
esac
export SOURCE_DATE_EPOCH
# dpkg-deb honours SOURCE_DATE_EPOCH for ar member and tar entry timestamps.
CHANGELOG_DATE="$(date -u -R -d "@$SOURCE_DATE_EPOCH")"

# A fresh private staging tree: it cannot collide with an existing directory.
WORK="$(mktemp -d "${TMPDIR:-/tmp}/nexus-deb.XXXXXXXX")"
TEMP_PACKAGE=""
cleanup() {
    rm -rf -- "$WORK"
    if [ -n "$TEMP_PACKAGE" ]; then
        rm -f -- "$TEMP_PACKAGE"
    fi
}
trap cleanup EXIT INT TERM

STAGE="$WORK/stage"
PORT="$STAGE/usr/bin/nexus"
DATA="$STAGE/usr/share"
mkdir -p "$STAGE/usr/bin" "$DATA/applications" "$DATA/metainfo" \
         "$DATA/icons/hicolor/scalable/apps" "$DATA/doc/nexus-desktop" \
         "$STAGE/DEBIAN" "$WORK/debian"
chmod 0755 "$STAGE" "$STAGE/DEBIAN"

install -m 0755 "$BINARY" "$PORT"
install -m 0644 "$ROOT/data/desktop/io.github.kaderraji.Nexus.desktop" "$DATA/applications/"
install -m 0644 "$ROOT/data/desktop/io.github.kaderraji.Nexus.metainfo.xml" "$DATA/metainfo/"
install -m 0644 "$ROOT/data/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg" \
    "$DATA/icons/hicolor/scalable/apps/"
install -m 0644 "$ROOT/LICENSE" "$DATA/doc/nexus-desktop/copyright"

# Debian requires a compressed changelog in /usr/share/doc.
cat > "$WORK/changelog" <<CHANGELOG
nexus-desktop ($VERSION) unstable; urgency=medium

  * Package the NEXUS release build with its desktop entry, icon and AppStream
    metadata.

 -- Kader Raji <kaderraji9@gmail.com>  $CHANGELOG_DATE
CHANGELOG
gzip -9 -n -c "$WORK/changelog" > "$DATA/doc/nexus-desktop/changelog.Debian.gz"
chmod 0644 "$DATA/doc/nexus-desktop/changelog.Debian.gz"

# dpkg-shlibdeps needs a control file for the package it is resolving.
cat > "$WORK/debian/control" <<CONTROL
Source: nexus-desktop
Section: web
Priority: optional
Maintainer: Kader Raji <kaderraji9@gmail.com>
Homepage: https://github.com/Kaderraji/NEXUS
Standards-Version: 4.6.2

Package: nexus-desktop
Architecture: $ARCH
Description: placeholder
CONTROL

SHLIBS="$(cd "$WORK" && dpkg-shlibdeps -O "$PORT" | sed -n 's/^shlibs:Depends=//p')"
[ -n "$SHLIBS" ] || die "dpkg-shlibdeps produced no dependencies"

# Deterministic Installed-Size. Payload files only: DEBIAN/ is pruned. Each
# file counts its apparent size rounded up to a whole KiB; a symlink counts its
# target path length. No block allocation, no filesystem behaviour.
INSTALLED_SIZE="$(
    find "$STAGE" -path "$STAGE/DEBIAN" -prune -o \
        \( -type f -printf 'F %s\n' \) -o \( -type l -printf 'L %l\n' \) |
    awk '{ if ($1 == "F") { n = $2 } else { n = length($0) - 2 }
           total += int((n + 1023) / 1024) }
         END { print total + 0 }'
)"
case "$INSTALLED_SIZE" in
    ''|*[!0-9]*) die "Installed-Size calculation failed: '$INSTALLED_SIZE'" ;;
esac

cat > "$STAGE/DEBIAN/control" <<CONTROL
Package: nexus-desktop
Version: $VERSION
Architecture: $ARCH
Maintainer: Kader Raji <kaderraji9@gmail.com>
Homepage: https://github.com/Kaderraji/NEXUS
Section: web
Priority: optional
Installed-Size: $INSTALLED_SIZE
Depends: $SHLIBS
Recommends: x11-utils
Description: native application manager for independent web applications
 NEXUS hosts independent web applications. Each application gets its own
 window, its own storage and its own lifecycle, so cookies, local storage and
 cache are never shared.
 .
 Web applications run in the embedded WebKitGTK 6 engine by default. An
 application can instead run in an installed Google Chrome or Brave window
 with a dedicated profile; neither browser is required to start NEXUS.
CONTROL

# The manifest lists payload files only. `DEBIAN/` holds control metadata and
# must never appear in it, and the manifest must not list itself. Paths are
# relative to the package root and sorted in the C locale, so the file is
# deterministic.
(cd "$STAGE" && find . -type f ! -path './DEBIAN/*' -printf '%P\0' \
    | LC_ALL=C sort -z | xargs -0 --no-run-if-empty md5sum) \
    > "$STAGE/DEBIAN/md5sums"

[ -s "$STAGE/DEBIAN/md5sums" ] || die "md5sums is empty"
if grep -q '  DEBIAN/' "$STAGE/DEBIAN/md5sums"; then
    die "md5sums lists control metadata"
fi

# Every listed file must exist and match its checksum, checked from the
# package root exactly as dpkg does.
(cd "$STAGE" && md5sum -c --quiet DEBIAN/md5sums) \
    || die "md5sums verification failed"

# Normalise every staged mtime to SOURCE_DATE_EPOCH so the payload does not
# record when it was wrapped. -h also covers a symlink if one ever appears.
find "$STAGE" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +

mkdir -p "$OUT"
# Build into a hidden temporary name first, so a failure never leaves a file
# that looks like a finished package and never truncates an existing one.
TEMP_PACKAGE="$OUT/.$(basename "$PACKAGE").tmp.$$"
rm -f -- "$TEMP_PACKAGE"
dpkg-deb --build --root-owner-group "$STAGE" "$TEMP_PACKAGE" >/dev/null
[ -s "$TEMP_PACKAGE" ] || die "dpkg-deb produced no package"

if [ -e "$PACKAGE" ] && [ "$OVERWRITE" -eq 0 ]; then
    die "refusing to overwrite the existing package $PACKAGE (use --overwrite)"
fi
mv -f -- "$TEMP_PACKAGE" "$PACKAGE"
TEMP_PACKAGE=""

echo "package:  $PACKAGE"
echo "sha256:   $(sha256sum "$PACKAGE" | cut -d' ' -f1)"
echo "size:     $(wc -c < "$PACKAGE") bytes"
echo "installed-size: $INSTALLED_SIZE KiB"
echo "depends:  $SHLIBS"
echo "sde:      $SOURCE_DATE_EPOCH ($SDE_ORIGIN)"
echo "changelog-date: $CHANGELOG_DATE"
