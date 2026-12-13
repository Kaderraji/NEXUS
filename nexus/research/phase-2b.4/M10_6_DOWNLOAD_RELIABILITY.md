# NEXUS — WebKit Download Reliability

Date: 2026-12-13
Scope: M9 download contract, corrected in M10.6

This document describes how NEXUS owns a WebKit download, how cancellation
ends, and what the filesystem contains afterwards. It is the reference for the
current behaviour.

## Download ownership model

- A download exists only inside one `WebRuntime`, which is one application
  window. `DownloadTracker` owns it.
- `DownloadTracker` keeps a list of `ActiveDownload` values. Each one holds the
  WebKit `Download` object, a numeric id and, once the destination is chosen, a
  `DownloadTarget` with the base name, the collision index and the `.part` path.
- The tracker is shared with the WebKit signal handlers through `Rc`. The
  handlers hold the tracker, not the runtime, so they can finish their work
  after the window is gone.
- `closed` records that the window closed or NEXUS shut down. Handlers still
  clean up after that point, but send no event to a window that no longer
  exists.
- There is no global download state. Two applications, or two windows, never
  share a tracker or a directory.

## Cancellation lifecycle

1. Window close or NEXUS shutdown drops the runtime.
2. `Drop` calls `DownloadTracker::cancel_all`. It sets `closed`, and asks each
   download to cancel. A download object receives `cancel()` at most once,
   because `ActiveDownload::cancel_requested` guards it. A second
   `cancel()` on the same object crashes WebKitGTK 2.52.
3. The entries stay in `active`. They are not removed at request time.
4. `WebRuntime` asks the web process to end, at most once
   (`terminated` cell).
5. WebKit ends the download and emits `failed` (or `finished`). This is the
   completion point.
6. The handler takes the entry, removes the partial files and, if the tracker
   is not closed, reports the failure.

Cancellation never blocks the GTK main thread. There is no sleep, no delay and
no polling loop in the product code. The only work in a handler is two
`remove_file` calls and, on success, one `hard_link`.

## Cleanup guarantees

- The tracker removes `<directory>/<name>.part` and its companion
  `<directory>/<name>.part.wkdownload`.
- Cleanup runs only after the engine reports the end of the download, so no
  rename from the engine can put the file back.
- A missing file counts as success. Any other error is logged with
  `tracing::error!` together with the path, and the failure is not hidden.
- Repeated cleanup is safe: `take` removes the entry once, `remove_file` on a
  missing path is success, and a repeated cancel never reaches WebKit.
- After an orderly cancellation the download directory is empty: no `.part`
  file and no final file.

The reason for the ordering is measured, not assumed. In M10.6 a trace showed
WebKit write to `<destination>.wkdownload`, then our unlink of the `.part`
file, then WebKit rename `.wkdownload` onto the destination. The file came
back. Cleanup now waits for the engine's end report.

## Successful publication behaviour

- The destination is reserved with `open(O_CREAT|O_EXCL)`, so a name is used by
  one download only.
- WebKit writes into its own file and moves it onto the reserved `.part` path.
- On `finished` the tracker compares the received length with the declared
  length.
- A complete file is published with `fs::hard_link` to the first free final
  name. `hard_link` fails with `AlreadyExists`, so an existing file is never
  replaced. On success the `.part` file is removed and `DownloadSaved` is sent.
- A short file is not published: the `.part` file is removed and
  `DownloadFailed` is sent with the two lengths.

## Failure and cancellation behaviour

| Event | File state | Event to the window |
|---|---|---|
| Complete | Final file with the exact bytes, no `.part` | `DownloadSaved` |
| Short body | Nothing left after cleanup | `DownloadFailed` ("incomplete") |
| Name or directory refused | Nothing created or `.part` removed | `DownloadFailed` |
| Publication error | `.part` removed | `DownloadFailed` |
| Window close during transfer | Nothing left after cleanup | none (the window is gone) |
| NEXUS shutdown during transfer | Nothing left after cleanup | none |
| Cancel racing a completion | Either the exact final file or nothing; never a partial file | `DownloadSaved` only if it completed first |

A cancelled download is never published, even if its bytes were complete: the
`finished` handler checks `closed` before it publishes.

## Crash recovery behaviour

- A `.part` file or a `.wkdownload` file left by a hard crash is never treated
  as a download. Nothing publishes it, nothing opens it, nothing executes it.
- A stale `.part` file is not deleted by NEXUS, because NEXUS cannot know
  whether it is still in use by another process. The next download skips the
  taken name and publishes under the next free one (`report (1).txt`).
- A cancelled navigation gives a `Frame load interrupted` load failure. NEXUS
  records it for the lifecycle but does not show it as a page error, so it
  cannot hide the download message.

## Known limitations

- The `.wkdownload` companion name is a WebKit implementation detail. If a
  future WebKit renames it, cleanup stops removing that file, and only the
  graphical tests would report it.
- The interrupted-load check uses the message text `Frame load interrupted`.
- There is no startup sweep for leftovers of a crash.
- `WebRuntime::terminate()` is safe to call more than once, but only the
  indirect path (runtime drop) is covered by a passing test; explicit
  termination during a transfer is not.
- Cancellation depends on WebKit delivering `failed` or `finished` for a
  cancelled download. WebKitGTK 2.52.6 does this for close, shutdown and web
  process termination. If a future version stops sending it, the partial file
  would stay, and the graphical cancellation tests would fail.
