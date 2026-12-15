# NEXUS M11.2 — Gate C2: Security Review of the Release Tooling

**Date:** 2026-12-14
**Scope:** `nexus/packaging/build-deb.sh`,
`nexus/packaging/release/build-release.sh`,
`nexus/packaging/release/nexus-provenance`, and the two new test suites.
**Mode:** local tools only. Nothing signed, published or pushed.

---

## 1. What the tooling protects

The release tooling answers three questions for a person who receives a release
directory:

1. Which source made these bytes?
2. Are these bytes the ones the build produced?
3. Is the package consistent with the executable next to it?

It answers them with recorded facts and recomputed hashes. It does not answer
"who made this": that is M11.4, and no file claims otherwise.

Assets under protection, in order of value:

| Asset | Consequence of loss |
|---|---|
| The published `0.1.0-4` package and its tag | the historical release identity |
| The integrity of a new release directory | trust in the artifact |
| The repository | a wrong tag or commit pointing at the release |
| The user's filesystem | data loss outside the project |

---

## 2. Findings from Gate C1 and their security effect

| Finding | Security effect before | After |
|---|---|---|
| H1 silent overwrite | a mistaken command destroyed the only local copy of the published package | the package is refused unless `--overwrite`; `0.1.0-4` needs `--allow-historical`; nothing is replaced before the build succeeds |
| H2 filesystem-dependent `Installed-Size` | the package bytes depended on an unrecorded input | the value comes from payload sizes only |
| M1 package not inspected | a `.deb` from another binary verified | the payload is read from the archive and hashed |
| M2 version/architecture free text | a record could name a version it did not build | names, control metadata and ELF machine must agree |
| M3 no release requirement | a test-mode record passed as a release | `--require-release` demands clean, tagged source |
| M5 completion written early | a failed run left a `complete` record | `complete` is written only by `finalize`, after verification |
| M6 no tag requirement | an untagged build could be called a release candidate | release mode needs an annotated tag that peels to `HEAD` |

---

## 3. Threat model and results

### T1 — Accidental overwrite of a historical artifact

*Vector:* an operator runs the packaging script with the defaults it used to
have.
*Before:* `dpkg-deb --build` replaced `nexus-desktop_0.1.0-4_amd64.deb`.
*Now:* the version has no default, `0.1.0-4` exits 1, an existing `.deb` exits 1
unless `--overwrite`, and the existence check happens before anything is
created. `build-release.sh` additionally refuses `target/deb` as an output
directory and refuses any existing artifact name.
*Residual:* a human can still pass `--overwrite`. That is a deliberate,
documented action.

### T2 — Partial or misleading package after a failure

*Vector:* disk full, `dpkg-deb` killed, interruption.
*Before:* `dpkg-deb` wrote straight to the final path, so a truncated file with
the final name could exist.
*Now:* the package is written to a hidden `.<name>.tmp.<pid>` and moved into
place only on success; the trap removes the temporary file; the tests inject a
failing `dpkg-deb` and confirm both an empty directory and an untouched
pre-existing package.
*Residual:* a `SIGKILL` between the `mv` and the process exit leaves the
finished package in place, which is the intended end state.

### T3 — Path traversal or symlink escape through a package

*Vector:* a hostile or corrupted `.deb` whose `data.tar` names `../../etc/...`
or a symlink.
*Now:* the verifier never extracts a tree. It reads members through
`dpkg-deb --fsys-tarfile` and `tarfile`, rejects absolute paths and `..`, rejects
control characters in names, rejects a non-regular or linked payload, and copies
the single payload member into a private temporary directory for hashing. There
is no path where a member name is joined to a real directory.
*Residual:* `dpkg-deb` itself parses the archive; a bug in `dpkg-deb` is out of
scope. The member format is read by Python's `tarfile`, which is the same class
of code as `tar`.

### T4 — Symlink in the release directory

*Vector:* `provenance.txt` or an artifact replaced by a symlink to another file.
*Now:* `lstat` on every directory entry and on the record and manifest rejects
symlinks; the test replaces the executable with a symlink and expects exit 1.
*Residual:* a time-of-check/time-of-use window exists between the listing and
the hashing. It is a local, single-user threat and would require a second
process writing to the release directory during verification.

### T5 — A consistent lie: re-hashed but wrong directory

*Vector:* an attacker replaces an artifact and recomputes `SHA256SUMS` and the
record.
*Now:* the record cannot be made consistent with itself and the truth, because
the package payload must equal the executable, the control metadata must equal
the record, and the ELF machine must match. The remaining lie is "these are the
bytes", which only a signature can answer.
*Residual:* an unsigned checksum list proves integrity against a trusted copy,
not origin. This is stated in the format document, the README and the tool's
docstring.

### T6 — Test-mode record passed as a release

*Vector:* publishing a `--test-mode` directory.
*Now:* `release-candidate: no` and `source-clean: no` are recorded, `verify`
prints a note, and `verify --require-release` fails. The release checklist uses
the flag.
*Residual:* a consumer who runs plain `verify` and ignores the note can still
accept it. The note is explicit.

### T7 — A tag that does not point at the built source

*Vector:* build from a commit, tag a different commit, publish.
*Now:* release mode requires `--tag`, the tag must be annotated, it must resolve
through `refs/tags/` to the recorded commit, and `HEAD` must equal that commit
both at build time and at verification time, with a clean worktree.
*Residual:* the tag itself is unsigned; a local tag can be created by anyone
with repository write access. M11.4 addresses that.

### T8 — Tag or ref name used to inject arguments

*Vector:* `--tag '--help'` or a tag name with shell metacharacters.
*Now:* the name is validated against a strict character set, must not start with
`-`, and is always resolved as `refs/tags/<name>`, never as a bare argument to
`git`.
*Residual:* none known.

### T9 — Provenance fields carrying secrets

*Vector:* recording the environment.
*Now:* the record has a fixed field list. It records the compiler, the library
versions, the OS, the kernel, the architectures and the build command. It
records the home and build paths only inside the remap flags and, in test mode,
the dirty file names. No hostname, user name, token or environment dump is
recorded. The facts file is deleted after the record is written.
*Residual:* paths reveal the build directory layout. They are needed to explain
the remap, and the remap itself removes them from the binary.

### T10 — Source of the truth for `Installed-Size` and timestamps

*Vector:* an undeclared environment input changing the package.
*Now:* `Installed-Size` is a function of payload sizes only; the date is a
function of `SOURCE_DATE_EPOCH` only; `LC_ALL=C` and `TZ=UTC` are pinned; the
staging modes are pinned with `umask 022` and explicit `chmod`. The packaging
suite compares packages built on tmpfs and on ext, and under two locales and
timezones, byte for byte.

### T11 — Build script run from a wrong or hostile tree

*Vector:* the script is placed inside a repository and told to build it.
*Now:* the script requires the repository top level to contain `HEAD`, refuses
dirty source, refuses a tag that does not peel to `HEAD`, refuses a compiler
that does not match `rust-toolchain.toml`, and refuses version `0.1.0-4`. The
tree it builds is `$ROOT`, the parent of its own directory, not a
caller-supplied path.
*Residual:* the same `--test-mode` flag still allows a dirty tree, by design.
It records the state and cannot produce a release candidate.

### T12 — Output paths chosen by the caller

*Vector:* `--out /` or `--out target/deb`.
*Now:* `target/deb` is refused; an output path that is a file is refused;
existing artifact names are refused before the build; publication re-checks
before each move; a failed post-publication verification removes only the four
names this run published.
*Residual:* any other writable directory is accepted, which is the point of the
flag. The four filenames are fixed and versioned.

### T13 — Git-ignored files influencing the build

*Vector:* an ignored `nexus/.cargo/config.toml`.
*Now:* unchanged from Gate B. The clean check does not see ignored files, but
`.cargo/config.toml` is not ignored, so it is caught as untracked; the target
directory is redirected to a fresh path. The risk is a future `.gitignore` that
hides a build input. Informational.

### T14 — Temporary material left behind

*Vector:* fixtures, staging trees, extracted payloads.
*Now:* every temporary directory is created with `mktemp -d` and removed by a
`trap`; the payload extraction uses `tempfile.TemporaryDirectory`. The suites
assert that a failed packaging run leaves no hidden temporary file.

---

## 4. New attack surface introduced by this gate

| Surface | Assessment |
|---|---|
| `finalize` subcommand | It cannot be used to bypass verification: it verifies everything except the status first, then writes `complete`, rebuilds the manifest, and verifies again. It refuses an already-complete record. |
| `--require-release` | Read-only checks. It runs `git` with a validated tag name and a caller-supplied repository path. |
| `--repo` | A path is passed to `git -C`. Worst case it reads another repository; it cannot write to it. |
| `--preflight-only` | Runs the same checks and exits before creating any path. It cannot build or write. |
| `dpkg-deb` invocation | Two fixed subcommands on a path the tool is verifying. No shell is involved; `subprocess` is used with an argument list. |
| `run_tool` output parsing | Control metadata is parsed line by line; a malformed line is a failure, not a default. |

---

## 5. Defects introduced and fixed during this gate

Two problems were found by the new tests while hardening:

1. **`umask` leaked into the package.** With `umask 077`, `mktemp -d` and the
   staging `mkdir` produced a 0700 control directory, and `dpkg-deb` refused
   the build; the packaged directory modes would also have been 0700. Fixed
   with `umask 022` and explicit `chmod 0755` on the staging root and the
   `DEBIAN` directory. The suites run with `umask 077` on purpose, which is why
   they found it.
2. **`set -e` interaction with `grep && die`.** The version-epoch check in
   `build-release.sh` used `grep -Eq ... && die`, which would have exited on a
   *successful* non-match under `set -e`. Rewritten as an explicit `if`.

Neither reached a release artifact.

---

## 6. What still needs a human or a signature

| Question | Tool | Answer today |
|---|---|---|
| Which commit built this? | `provenance.txt` | recorded, and `--require-release` proves `HEAD` and the tag agree |
| Are the bytes intact? | `SHA256SUMS` | yes, if the reader has a trusted copy |
| Did the declared builder build it? | signature | no, M11.4 |
| Was the tag published by the project? | signed tag | no, M11.4 |
| Is the build reproducible elsewhere? | second host | not measured |

---

## 7. Verdict

No Critical or High defect remains in the code reviewed here. The tooling now
fails closed on every invalid input the tests can construct, it cannot replace a
historical artifact without an explicit flag, and it cannot record
`status: complete` for a package whose payload it has not hashed.

The remaining trust gap is authenticity, which no unsigned checksum can close.
It is documented in the format, the README and the tool itself, and it is the
subject of M11.4.
