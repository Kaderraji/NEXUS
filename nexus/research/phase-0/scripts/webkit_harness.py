#!/usr/bin/env python3
"""
webkit_harness.py - minimal WebKitGTK host for NEXUS Phase 0 measurements.

THIS IS A MEASUREMENT PROXY, NOT NEXUS.
It exists only to obtain a first-order resource figure for a native
GTK + WebKitGTK host versus the Chromium baseline.

Important deviations from the NEXUS target architecture (documented in
ARCHITECTURE_FEASIBILITY.md and BENCHMARK_RESULTS.md):
  * NEXUS targets GTK4 + WebKitGTK 6 (webkitgtk-6.0).
  * This harness can only use GTK3 + WebKit2GTK-4.1, because the installed
    system has the WebKit-6.0 GObject typelib absent and the -dev packages
    absent. The WebKit core version is the same (2.52.6).
  * Each WebView is created with WebKit's default process model, which gives
    one WebProcess per WebView, approximating per-application isolation.
  * No NEXUS code, no dashboard, no SQLite, no Chromium fallback.

Usage:
  webkit_harness.py --urls URL [URL ...] [--label NAME] [--hold SECONDS]
"""

import argparse
import json
import os
import sys
import time

import gi

gi.require_version("Gtk", "3.0")
try:
    gi.require_version("WebKit2", "4.1")
    from gi.repository import WebKit2 as WebKit
    ENGINE = "WebKit2GTK-4.1"
except (ValueError, ImportError) as exc:  # pragma: no cover - environment dependent
    print(f"FATAL: WebKit2-4.1 GI bindings unavailable: {exc}", file=sys.stderr)
    sys.exit(3)

from gi.repository import GLib, Gtk  # noqa: E402


class Harness:
    def __init__(self, urls, label):
        self.urls = urls
        self.label = label
        self.windows = []
        self.views = []
        self.load_start = {}
        self.load_done = {}
        self.failed = {}

    def build(self):
        for url in self.urls:
            win = Gtk.Window(title=f"NEXUS Phase0 harness [{self.label}] {url}")
            win.set_default_size(1200, 800)
            view = WebKit.WebView()
            win.add(view)
            win.connect("destroy", Gtk.main_quit)
            win.show_all()
            self.windows.append(win)
            self.views.append(view)

            self.load_start[url] = None
            view.connect("load-changed", self._on_load_changed, url)
            view.connect("load-failed", self._on_load_failed, url)
            self.load_start[url] = time.monotonic()
            view.load_uri(url)

    def _on_load_changed(self, view, event, url):
        if event == WebKit.LoadEvent.FINISHED:
            if url not in self.load_done:
                self.load_done[url] = time.monotonic()

    def _on_load_failed(self, view, event, failing_uri, error, url):
        self.failed[url] = str(error)
        print(f"  load-failed {url}: {error}", file=sys.stderr)

    def report(self, out_path):
        rows = {}
        for url in self.urls:
            start = self.load_start.get(url)
            done = self.load_done.get(url)
            rows[url] = {
                "load_ms": round((done - start) * 1000) if (start and done) else None,
                "failed": self.failed.get(url),
            }
        data = {
            "label": self.label,
            "engine": ENGINE,
            "urls": self.urls,
            "loads": rows,
            "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        }
        with open(out_path, "w", encoding="utf-8") as f:
            json.dump(data, f, indent=2)
        print(json.dumps(data["loads"], indent=2))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--urls", nargs="+", required=True)
    ap.add_argument("--label", default="webkit")
    ap.add_argument("--hold", type=float, default=120.0,
                    help="seconds to keep the harness alive for external sampling")
    ap.add_argument("--json", default=None)
    args = ap.parse_args()

    out_path = args.json or os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                         "..", "raw", f"webkit-{args.label}-loads.json")

    harness = Harness(args.urls, args.label)
    harness.build()

    def _quit():
        harness.report(out_path)
        Gtk.main_quit()
        return False

    # Keep the process alive so an external sampler can read the process tree.
    GLib.timeout_add_seconds(int(args.hold), _quit)
    Gtk.main()
    print(f"wrote {out_path}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
