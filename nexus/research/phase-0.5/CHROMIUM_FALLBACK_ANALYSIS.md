# Phase 0.5 — Chromium-Family Fallback Analysis

Answers Q4: is the Chrome/Brave fallback technically viable, given that native
Chromium does not exist on Ubuntu 26.04?

---

## 1. Verified inventory

| Browser | Path | Version | Installed via |
|---|---|---|---|
| Google Chrome | `/usr/bin/google-chrome` → `/opt/google/chrome/chrome` | **158.0.8127.107** | `.deb` (`google-chrome-stable`) |
| Brave | `/opt/brave.com/brave/brave` | **158.1.100.62** | standalone install (not dpkg) |
| Chromium | — | **not available** | `chromium` has **no candidate**; `chromium-browser` is a snap stub |

Verified with `apt-cache policy chromium` → `Candidate: (none)`.

---

## 2. Executable discovery

A discovery routine should probe, in order:

```
1. $NEXUS_CHROMIUM_BIN            (explicit override)
2. google-chrome-stable, google-chrome   (PATH)
3. brave-browser, brave                  (PATH)
4. /opt/brave.com/brave/brave            (observed on this system; Brave's
                                          standalone installer puts it here)
5. chromium, chromium-browser            (PATH — absent here)
6. Snap wrapper: /snap/bin/chromium      (absent here)
```

Each candidate must be validated by running `--version` and parsing a numeric
version, not merely by `stat()`.

**Observed caveat:** Brave's standalone install is **not** in `PATH` on this
machine (`which brave` fails); only the absolute path works. A discovery routine
that relies solely on `PATH` would miss it.

---

## 3. Application mode — verified working

Both browsers were launched as real application windows:

```bash
google-chrome --app="$URL" --user-data-dir="$PROFILE" --no-first-run --no-default-browser-check
/opt/brave.com/brave/brave --app="$URL" --user-data-dir="$PROFILE" --no-first-run --no-default-browser-check
```

| Property | Chrome | Brave |
|---|---|---|
| `--app=` opens a chrome-less window | ✅ | ✅ |
| Runs without a tab strip / omnibox | ✅ | ✅ |
| Multiple `--app=` windows in one instance | ✅ | ✅ |
| Works on Wayland | ✅ | ✅ |
| Honour `--user-data-dir` | ✅ | ✅ |
| `--no-first-run` suppresses onboarding | ✅ | ✅ |

All 18 Chromium-family benchmark runs used this path successfully.

---

## 4. Profile isolation — verified structurally

Each run used a unique directory:

```
/tmp/nexus-<engine>-<label>-<pid>/
```

Each produced a full Chromium profile (`Default/`, `Local State`, cache, etc.).
Because `--user-data-dir` is the sole location Chromium uses for cookies,
localStorage, IndexedDB and the profile's cache, two processes with different
`--user-data-dir` values cannot share session state.

**Verified:** distinct directories were created and used per run.
**Verified:** the user's real Chrome/Brave profiles were never referenced.
**NOT verified:** that a logged-in session survives in a fallback profile across
restarts — no credentials were supplied, so cookie persistence was not
exercised end-to-end. This is an inference from Chromium's documented profile
model, not a measurement.

---

## 5. Process lifecycle and tracking

Chromium **re-parents** its processes: renderers, GPU and network service are
not children of the launcher in `/proc`'s parent map. A child-walk from the
launched PID therefore **misses most of the tree**.

The reliable method, used here and recommended for NEXUS:

```
for /proc/<pid>/cmdline: if it contains "--user-data-dir=<unique profile path>" → it belongs to this app
```

This captured 12–17 processes per configuration, matching the expected shape
(browser, GPU, network service, one renderer per app, utilities).

**Phase 1 implication:** NEXUS must track Chromium apps by profile path in
`/proc`, not by parent PID. Parent-PID tracking would report garbage memory
numbers.

---

## 6. Startup overhead

| Item | Value | Confidence |
|---|---|---|
| Chrome headless → DevTools ready | 308 ms | measured (Phase 0) |
| Windowed `--app=` cold start | not precisely timed | **NOT MEASURED** |
| First process appears after launch | ~0.5–2 s in observed runs | rough observation |

The benchmark waited for the tree to appear, then settled 20–30 s, so startup
latency was not a measured variable. **No startup claim is made.**

---

## 7. Background behaviour

Observed while measuring: Chromium freezes/throttles background app windows.
This is why its per-app marginal cost is much lower than WebKitGTK's
(34–90 MiB vs 139–217 MiB). It is also a functional difference: a frozen
app window may not process notifications or WebSocket traffic promptly.

This is a **measured cost difference** with an unmeasured functional
consequence, and it is exactly the kind of trade-off NEXUS's lifecycle manager
would have to expose.

---

## 8. Memory cost of the fallback

| Config (Chrome) | Mean PSS |
|---|---|
| 1 app | 718.1 MiB |
| 3 apps | 899.2 MiB |
| 5 apps | 967.6 MiB |

Each *separate browser instance* (distinct `--user-data-dir`) starts a new
browser tree. Using one instance per app would therefore cost roughly the
1-app figure **per app** rather than amortising. The benchmark deliberately used
**one instance with N app windows** to measure the realistic case.

**Recommendation:** the fallback adapter should prefer one shared browser
process hosting multiple `--app=` windows, and only fall back to separate
instances when strict isolation is required.

---

## 9. Security and hygiene notes

- No remote debugging port was enabled in the benchmark runs.
- No browser profile was modified.
- Teardown matched the unique `--user-data-dir` string, never a process name —
  so a user's own Chrome/Brave session could not be killed accidentally.
- Disposable profiles were deleted after each run.

---

## 10. Verdict on Q4

| Criterion | Status |
|---|---|
| Discovery of an installed Chromium-family binary | ✅ viable (with PATH caveat for Brave) |
| Application-mode windows | ✅ verified |
| Isolated profiles | ✅ verified structurally |
| Process-tree tracking | ✅ solved via profile-path matching |
| Startup overhead | ⚠️ not measured |
| Shutdown/crash handling | ⚠️ not implemented or tested |

**Q4 answer: yes, the fallback is technically viable with Chrome and/or Brave.**
It is not "system Chromium" as the original architecture stated — that package
does not exist — but the adapter can discover any Chromium-family binary and
behave correctly. This is a **documented architecture deviation**, not a
blocker.

Two implementation requirements fall out of this phase:

1. Track by `--user-data-dir` in `/proc`, never by parent PID.
2. Discover Brave by absolute path as well as `PATH`.
