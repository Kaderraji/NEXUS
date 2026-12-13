# NEXUS Debian packaging

Builds the `nexus-desktop` package from an already built release binary. This is
the simple Debian-compatible route: a controlled staging tree plus
`dpkg-deb --build`. There is no `debian/` source package, no maintainer script
and no APT repository.

## Build

Do this inside the target release environment (Ubuntu 24.04 LTS for the current
artifact), because `dpkg-shlibdeps` reads the real shared libraries of that
system and writes the `Depends` line from them.

`Maintainer` and `Homepage` are fixed values: `Kader Raji
<kaderraji9@gmail.com>` and `https://github.com/Kaderraji/NEXUS`. The changelog
uses the same identity.

The `md5sums` manifest lists payload files only. It never contains `DEBIAN/`
control metadata or itself, it is sorted in the C locale, and the script checks
every line with `md5sum -c` before it builds the package.

```sh
# 1. release binary (locked dependency resolution)
cargo build --release --locked

# 2. package
packaging/build-deb.sh --binary target/release/nexus --version 0.1.0-4
```

The output goes to `target/deb/` unless `--out DIR` says otherwise. The script
prints the path, the SHA-256, the size and the resolved `Depends` line.

Development packages needed on the build system:

```sh
apt-get install build-essential pkg-config dpkg-dev libgtk-4-dev \
    libadwaita-1-dev libwebkitgtk-6.0-dev libsqlite3-dev
```

## Contents

| Path | Mode | Content |
|---|---|---|
| `/usr/bin/nexus` | 0755 | release executable |
| `/usr/share/applications/io.github.kaderraji.Nexus.desktop` | 0644 | desktop entry |
| `/usr/share/icons/hicolor/scalable/apps/io.github.kaderraji.Nexus.svg` | 0644 | icon |
| `/usr/share/metainfo/io.github.kaderraji.Nexus.metainfo.xml` | 0644 | AppStream metadata |
| `/usr/share/doc/nexus-desktop/copyright` | 0644 | licence |
| `/usr/share/doc/nexus-desktop/changelog.Debian.gz` | 0644 | changelog |

Nothing else. The package has no `preinst`, `postinst`, `prerm` or `postrm`,
no `conffiles`, and no file under `$HOME`.

## Runtime dependencies

`Depends` is generated, not hand-written. On Noble it resolves to:

```text
libadwaita-1-0 (>= 1.5~beta), libc6 (>= 2.39), libgcc-s1 (>= 4.2),
libglib2.0-0t64 (>= 2.54.0), libgtk-4-1 (>= 4.0.0), libsoup-3.0-0 (>= 3.0.3),
libsqlite3-0 (>= 3.44.0), libwebkitgtk-6.0-4 (>= 2.41.4)
```

`Recommends: x11-utils` supplies `xwininfo` and `xprop`, which are needed only
for Chromium window attribution. Google Chrome and Brave are **not**
dependencies: they are optional external applications, discovered at launch, and
NEXUS starts and runs WebKit applications without either of them.

## Install and remove

```sh
sudo apt install ./nexus-desktop_0.1.0-4_amd64.deb   # resolves the dependencies
sudo apt remove nexus-desktop                        # keeps user data
sudo apt purge nexus-desktop                         # also keeps user data
```

User data lives in `$XDG_DATA_HOME/nexus` (`~/.local/share/nexus` by default):
the database, profiles, downloads, icons and the log. Package removal never
touches it, and a reinstall reuses it. Settings live in
`$XDG_CONFIG_HOME/nexus`; the cache in `$XDG_CACHE_HOME/nexus`.

## Not done here

- No package signing, no APT repository, no upload.
- `0.1.0-4` is a release candidate, not a published release.
