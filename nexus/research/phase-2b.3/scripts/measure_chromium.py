#!/usr/bin/env python3
"""Measure the memory and launch cost of NEXUS-managed Chromium runtimes.

Every application gets its own disposable profile directory and is launched with
exactly the argument set `nexus::chromium::launch_args` builds:

    --user-data-dir=<profile> --app=<url> --ozone-platform=x11
    --no-first-run --no-default-browser-check

The browser main process is found the way NEXUS finds it: the profile marker in
/proc/<pid>/cmdline (Chromium rewrites its command line with spaces, so the
marker is matched on raw bytes) plus the executable basename. Memory is PSS
summed over that process's whole tree, which is what the Phase 0.5 harness
measured, so the two phases can be compared.

Usage:
    python3 measure_chromium.py --apps 1 --label chrome-1 --json raw/chrome-1.json
    python3 measure_chromium.py --apps 3 --browser brave --label brave-3

Nothing here touches a personal browser profile: the temp root is deleted at the
end and every browser is launched with its own --user-data-dir.
"""

import argparse
import json
import os
import shutil
import signal
import socket
import statistics
import subprocess
import sys
import tempfile
import time

# A local page, so no live site, account or credential is involved and the URL
# is an ordinary http:// URL like the ones NEXUS launches.
PAGE = (
    "<!doctype html><html><head><meta charset='utf-8'>"
    "<title>nexus measure</title></head><body>"
    "<h1>nexus measure</h1>"
    "<p>a single static paragraph, no third-party requests</p>"
    "</body></html>"
)

BROWSERS = {
    "chrome": ["/usr/bin/google-chrome"],
    "brave": ["/usr/bin/brave-browser"],
}


def browser_main_pids(profile_dir):
    """PIDs whose cmdline carries this exact profile marker and a browser exe."""
    wanted = ("chrome", "brave")
    found = []
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        try:
            with open(f"/proc/{entry}/cmdline", "rb") as handle:
                line = handle.read()
        except OSError:
            continue
        if not line:
            continue
        marker = b"--user-data-dir=" + profile_dir.encode()
        start = line.find(marker)
        if start == -1:
            continue
        end = start + len(marker)
        if end < len(line) and line[end : end + 1] not in (b" ", b"\0", b"/"):
            continue
        if b"--type=" in line:
            continue
        try:
            exe = os.path.basename(os.readlink(f"/proc/{entry}/exe"))
        except OSError:
            continue
        if exe in wanted:
            found.append(int(entry))
    return sorted(found)


def process_tree(root):
    """All PIDs descending from `root`, using /proc/<pid>/stat PPid."""
    parents = {}
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        try:
            with open(f"/proc/{entry}/stat", "rb") as handle:
                stat = handle.read()
        except OSError:
            continue
        close = stat.rfind(b")")
        if close == -1:
            continue
        fields = stat[close + 1 :].split()
        if len(fields) < 2:
            continue
        parents[int(entry)] = int(fields[1])

    tree = set()
    frontier = [root]
    while frontier:
        pid = frontier.pop()
        if pid in tree:
            continue
        tree.add(pid)
        frontier.extend(child for child, parent in parents.items() if parent == pid)
    return sorted(tree)


def pss_kib(pid):
    try:
        with open(f"/proc/{pid}/smaps_rollup", "r", encoding="ascii") as handle:
            for line in handle:
                if line.startswith("Pss:"):
                    return int(line.split()[1])
    except OSError:
        return 0
    return 0


def tree_pss(root):
    return sum(pss_kib(pid) for pid in process_tree(root))


def window_for_pid(pid):
    """Window id whose _NET_WM_PID is `pid`, or 0.

    This is the same attribution NEXUS performs (xwininfo + xprop), so the
    launch time measured here is the time NEXUS waits for.
    """
    try:
        tree = subprocess.run(
            ["xwininfo", "-root", "-tree"],
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        ).stdout
    except (OSError, subprocess.SubprocessError):
        return 0

    for line in tree.splitlines():
        token = line.strip().split(" ", 1)[0]
        if not token.startswith("0x"):
            continue
        try:
            props = subprocess.run(
                ["xprop", "-id", token, "_NET_WM_PID", "_NET_WM_WINDOW_TYPE"],
                capture_output=True,
                text=True,
                timeout=10,
                check=False,
            ).stdout
        except (OSError, subprocess.SubprocessError):
            continue
        if f"_NET_WM_PID(CARDINAL) = {pid}" not in props:
            continue
        if "_NET_WM_WINDOW_TYPE_NORMAL" in props:
            return int(token, 16)
    return 0


def launch(browser, profile, url):
    args = [
        BROWSERS[browser][0],
        f"--user-data-dir={profile}",
        f"--app={url}",
        "--ozone-platform=x11",
        "--no-first-run",
        "--no-default-browser-check",
    ]
    started = time.monotonic()
    child = subprocess.Popen(
        args,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
    )
    return child, started


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--apps", type=int, default=1)
    parser.add_argument("--browser", choices=sorted(BROWSERS), default="chrome")
    parser.add_argument("--label", required=True)
    parser.add_argument("--json", required=True)
    parser.add_argument(
        "--root",
        help="Reuse this profile root instead of a fresh temp dir, to measure a "
        "warm reopen; the directory is kept for the next run.",
    )
    parser.add_argument("--settle", type=int, default=20)
    parser.add_argument("--window", type=int, default=10)
    parser.add_argument("--samples", type=int, default=5)
    args = parser.parse_args()

    if not os.environ.get("DISPLAY"):
        print("DISPLAY is not set", file=sys.stderr)
        return 1

    if args.root:
        root = os.path.abspath(args.root)
        os.makedirs(root, mode=0o700, exist_ok=True)
        keep_root = True
    else:
        root = tempfile.mkdtemp(prefix=f"nexus-2b3-measure-{args.label}-")
        keep_root = False
    profiles = [os.path.join(root, f"app-{index}") for index in range(args.apps)]
    children = []

    # A local page server: the URL NEXUS launches is an ordinary http:// one.
    site = os.path.join(root, "site")
    os.makedirs(site, exist_ok=True)
    with open(os.path.join(site, "index.html"), "w", encoding="ascii") as handle:
        handle.write(PAGE)
    # Pick a free port first: the server prints its address only when its output
    # stream is flushed, which a piped stream is not.
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
    server = subprocess.Popen(
        [
            sys.executable,
            "-m",
            "http.server",
            str(port),
            "--bind",
            "127.0.0.1",
        ],
        cwd=site,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                break
        except OSError:
            time.sleep(0.05)
    else:
        print("cannot start the local page server", file=sys.stderr)
        server.kill()
        return 1
    url = f"http://127.0.0.1:{port}/index.html"
    children.append(server)
    result = {
        "label": args.label,
        "browser": args.browser,
        "apps": args.apps,
        "settle_s": args.settle,
        "window_s": args.window,
        "samples": args.samples,
        "launch_ms": [],
    }

    try:
        for index, profile in enumerate(profiles):
            os.makedirs(profile, mode=0o700, exist_ok=True)
            child, started = launch(args.browser, profile, url)
            children.append(child)
            deadline = time.monotonic() + 30
            main_pid = 0
            while time.monotonic() < deadline:
                pids = browser_main_pids(profile)
                if pids and window_for_pid(pids[0]):
                    main_pid = pids[0]
                    break
                time.sleep(0.1)
            result["launch_ms"].append(
                {
                    "app": index,
                    "ms": round((time.monotonic() - started) * 1000),
                    "main_pid": main_pid,
                }
            )

        # Idle sample: no interaction after the windows are up.
        time.sleep(args.settle)
        samples = {index: [] for index in range(args.apps)}
        for _ in range(args.samples):
            for index, profile in enumerate(profiles):
                pids = browser_main_pids(profile)
                if pids:
                    samples[index].append(tree_pss(pids[0]))
            time.sleep(args.window)

        totals = [sum(samples[index][i] for index in samples) for i in range(args.samples)]
        result["per_app_kib"] = {index: samples[index] for index in samples}
        result["total_kib"] = totals
        result["total_median_kib"] = int(statistics.median(totals))
        result["per_app_median_kib"] = {
            index: int(statistics.median(values))
            for index, values in samples.items()
            if values
        }
        result["process_count"] = {
            index: {
                "main": len(browser_main_pids(profile)),
                "tree": len(process_tree(browser_main_pids(profile)[0]))
                if browser_main_pids(profile)
                else 0,
            }
            for index, profile in enumerate(profiles)
        }

        with open(args.json, "w", encoding="ascii") as handle:
            json.dump(result, handle, indent=2, sort_keys=True)
        print(json.dumps(result, indent=2, sort_keys=True))
    finally:
        # The page server is not in a process group of its own; stop it first so
        # a browser cannot be retried against a dead server while shutting down.
        try:
            server.terminate()
        except OSError:
            pass
        for child in children[1:]:
            try:
                os.killpg(os.getpgid(child.pid), signal.SIGTERM)
            except OSError:
                pass
        time.sleep(2)
        for child in children[1:]:
            try:
                os.killpg(os.getpgid(child.pid), signal.SIGKILL)
            except OSError:
                pass
        try:
            server.wait(timeout=5)
        except subprocess.TimeoutExpired:
            server.kill()
        if keep_root:
            print(f"kept profile root {root}", file=sys.stderr)
        else:
            shutil.rmtree(root, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
