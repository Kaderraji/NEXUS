# NEXUS Debian packaging

Builds the `nexus-desktop` package from an already built release binary. This is
the simple Debian-compatible route: a controlled staging tree plus
`dpkg-deb --build`. There is no `debian/` source package, no maintainer script
and no APT repository.

## Build

Do this inside the target release environment (Ubuntu 24.04 LTS, the oldest
supported distribution), because `dpkg-shlibdeps` reads the real shared
libraries of that system and writes the `Depends` line from them. The local
`0.1.0-5` candidate was built on Ubuntu 26.04; it should be superseded by a
Noble build before any release decision.

`Maintainer` and `Homepage` are fixed values: `Kader Raji
<kaderraji9@gmail.com>` and `https://github.com/Kaderraji/NEXUS`. The changelog
uses the same identity.

The `md5sums` manifest lists payload files only. It never contains `DEBIAN/`
control metadata or itself, it is sorted in the C locale, and the script checks
every line with `md5sum -c` before it builds the package.

```sh
# 1. release binary (locked dependency resolution)
cargo build --release --locked

# 2. package — --version is required, there is no default
packaging/build-deb.sh --binary target/release/nexus --version 0.1.0-5 \
    --out target/deb
```

The output goes to `target/deb/` unless `--out DIR` says otherwise. The script
prints the path, the SHA-256, the size, the `Installed-Size` and the resolved
`Depends` line.

Safety rules (M11.2 Gate C2):

- `--version` is required and must be a Debian version. There is no default.
- `--version` must be the source version from `nexus/Cargo.toml` followed by a
  Debian revision: `<source>-<revision>`, for example `0.1.0-5`. The value comes
  from the `[package]` table and is never hardcoded. A version from another
  upstream version (`0.2.0-1`, `0.10.0-1`) or without a revision (`0.1.0`) is
  refused before anything is written, and the supplied value is never rewritten.
  This is M11.2 Gate D2.1 and policy rule 1 of
  `nexus/research/phase-2b.4/M11_0_RELEASE_ENGINEERING_AUDIT.md`.
- `0.1.0-4` is refused unless `--allow-historical` is given. Do not pass that
  flag for a new build.
- An existing `.deb` in the output directory is refused unless `--overwrite`
  is given. Nothing pre-existing is replaced by accident, and the historical
  `0.1.0-4` package can not be overwritten by a plain run.
- The package is assembled in a private temporary tree and written to a hidden
  temporary file first. A failed run leaves neither a half-written package nor
  a changed existing one.
- `Installed-Size` is the sum of the payload file sizes rounded up to whole
  KiB. It does not use `du`, so it does not depend on the filesystem or on
  `$TMPDIR`.
- `LC_ALL=C` and `TZ=UTC` are pinned, so the changelog date is the same under
  any caller locale, and it always comes from `SOURCE_DATE_EPOCH`.

## Provenanced release (M11.2)

Use the release entry point instead of the two steps above. It refuses dirty
source, pins the compiler, normalises timestamps and paths, and writes the
checksums and the provenance record:

```sh
packaging/release/build-release.sh --version 0.1.0-5 --tag v0.1.0-5
packaging/release/build-release.sh --version 0.1.0-5 --tag v0.1.0-5 \
    --preflight-only        # check every rule, build nothing
```

The directory `target/provenance/<version>/` then holds the executable, the
`.deb`, `provenance.txt` and `SHA256SUMS`, and the script verifies them before
it exits. Release mode needs a clean index and worktree, an explicit
`--tag` that is annotated and peels to `HEAD`, a compiler that matches
`rust-toolchain.toml`, and a version that starts with the `Cargo.toml` source
version (the same rule as `build-deb.sh`, and it is checked before any
repository query, output path or build). It refuses version `0.1.0-4`, the
historical candidate, and it never creates or moves a tag. `--test-mode` builds a local
experiment from an uncommitted tree and marks the record `source-clean: no`,
`release-candidate: no`; `nexus-provenance verify --require-release` rejects
such a record.

The four files are produced and verified in a hidden staging directory inside
the output directory. `provenance.txt` is written with `status: incomplete`;
`nexus-provenance finalize` writes `status: complete` only after the package,
the packaged executable, the ELF architecture and the version/architecture
agreement all verify, and only then are the files moved into place and verified
again. A failed run removes its own staging directory and publishes nothing.

Timestamp policy: `SOURCE_DATE_EPOCH` comes from the source commit time, and
`build-deb.sh` applies it to the changelog, the payload mtimes and the archive
members. A build with no resolvable timestamp stops; it never uses the wall
clock.

The release directory format and every `provenance.txt` field are documented in
`nexus/research/phase-2b.4/M11_2_BUILD_PROVENANCE_FORMAT.md`. Verify a
record with `packaging/release/nexus-provenance verify --directory DIR`, and
require a release with `--require-release --repo <repository>`; the checksum
manifest tool is `packaging/release/nexus-release` (it also signs a manifest
when a release key exists; no key exists yet).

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

**Nothing is published.** There is no public download, no APT repository and no
published package. No install command below can fetch an artifact from the
internet.

### Historical: `0.1.0-4` candidate

The `0.1.0-4` package was a release candidate built on Ubuntu 24.04 (Noble). It
was never published. The commands are kept only to describe how that historical
package was installed on a test machine when the `.deb` file was at hand:

```sh
# HISTORICAL: requires a local nexus-desktop_0.1.0-4_amd64.deb; not public.
sudo apt install ./nexus-desktop_0.1.0-4_amd64.deb   # resolves the dependencies
sudo apt remove nexus-desktop                        # keeps user data
sudo apt purge nexus-desktop                         # also keeps user data
```

### Local unsigned candidate: `0.1.0-5`

`0.1.0-5` is a local, unsigned test candidate built on Ubuntu 26.04. It is not a
published package and there is no public file to download. It exists only as a
local build output (for example under `/home/derka/Documents/Proj/nexus-d3-artifacts/0.1.0-5/`
on the build host). Do not add a download link or an install command for it
until a signed, authorized release exists.

User data lives in `$XDG_DATA_HOME/nexus` (`~/.local/share/nexus` by default):
the database, profiles, downloads, icons and the log. Package removal never
touches it, and a reinstall reuses it. Settings live in
`$XDG_CONFIG_HOME/nexus`; the cache in `$XDG_CACHE_HOME/nexus`.

## Not done here

- No package signing, no APT repository, no upload, no published release.
- Both `0.1.0-4` and `0.1.0-5` are candidates, not published releases. The
  `0.1.0-5` candidate is local and unsigned and was built on Ubuntu 26.04.
- Reproducibility is measured, not promised. Two test-mode builds from one
  commit in different absolute directories gave a byte-identical executable and
  a byte-identical `.deb` on one host, and the package is byte-identical when
  the staging tree is on tmpfs or on an ext filesystem. A different host, a
  different distribution or a different `rustc` package is untested. See
  `nexus/research/phase-2b.4/M11_2_REPRODUCIBILITY_RESULTS.md`.
