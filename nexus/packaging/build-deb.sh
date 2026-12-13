#!/usr/bin/env bash
# Builds the nexus-desktop Debian package from an already built release binary.
#
# Run this inside the release target environment (Ubuntu 24.04 LTS for the
# first target): dpkg-shlibdeps reads the binary's real shared-library
# requirements from that system, so the Depends line matches the binary and not
# the Cargo manifest.
#
#   nexus/packaging/build-deb.sh --binary <path> [--version 0.1.0-4]
#                                 [--arch amd64] [--out <dir>]
#
# The script never installs anything and never touches the source tree. It
# writes a staging tree and the .deb under the output directory only.
set -euo pipefail

BINARY=""
VERSION="0.1.0-4"
ARCH="amd64"
OUT=""

usage() {
    sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'
    exit 2
}

while [ $# -gt 0 ]; do
    case "$1" in
        --binary) BINARY="$2"; shift 2 ;;
        --version) VERSION="$2"; shift 2 ;;
        --arch) ARCH="$2"; shift 2 ;;
        --out) OUT="$2"; shift 2 ;;
        -h|--help) usage ;;
        *) echo "unknown argument: $1" >&2; usage ;;
    esac
done

[ -n "$BINARY" ] || { echo "missing --binary" >&2; usage; }
[ -f "$BINARY" ] || { echo "binary not found: $BINARY" >&2; exit 1; }
command -v dpkg-deb >/dev/null || { echo "dpkg-deb is required" >&2; exit 1; }
command -v dpkg-shlibdeps >/dev/null || { echo "dpkg-shlibdeps is required" >&2; exit 1; }

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
[ -n "$OUT" ] || OUT="$ROOT/target/deb"
mkdir -p "$OUT"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
STAGE="$WORK/stage"
PORT="$STAGE/usr/bin/nexus"
DATA="$STAGE/usr/share"
mkdir -p "$STAGE/usr/bin" "$DATA/applications" "$DATA/metainfo" \
         "$DATA/icons/hicolor/scalable/apps" "$DATA/doc/nexus-desktop" \
         "$STAGE/DEBIAN" "$WORK/debian"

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

 -- Kader Raji <kaderraji9@gmail.com>  $(date -u -R)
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
[ -n "$SHLIBS" ] || { echo "dpkg-shlibdeps produced no dependencies" >&2; exit 1; }

cat > "$STAGE/DEBIAN/control" <<CONTROL
Package: nexus-desktop
Version: $VERSION
Architecture: $ARCH
Maintainer: Kader Raji <kaderraji9@gmail.com>
Homepage: https://github.com/Kaderraji/NEXUS
Section: web
Priority: optional
Installed-Size: $(du -k -s "$STAGE" | cut -f1)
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

[ -s "$STAGE/DEBIAN/md5sums" ] || { echo "md5sums is empty" >&2; exit 1; }
if grep -q '  DEBIAN/' "$STAGE/DEBIAN/md5sums"; then
    echo "md5sums lists control metadata" >&2
    exit 1
fi

# Every listed file must exist and match its checksum, checked from the
# package root exactly as dpkg does.
(cd "$STAGE" && md5sum -c --quiet DEBIAN/md5sums) \
    || { echo "md5sums verification failed" >&2; exit 1; }

PACKAGE="$OUT/nexus-desktop_${VERSION}_${ARCH}.deb"
dpkg-deb --build --root-owner-group "$STAGE" "$PACKAGE" >/dev/null

echo "package:  $PACKAGE"
echo "sha256:   $(sha256sum "$PACKAGE" | cut -d' ' -f1)"
echo "size:     $(wc -c < "$PACKAGE") bytes"
echo "depends:  $SHLIBS"
