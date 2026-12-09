#!/usr/bin/env python3
"""
measure_tree.py (Phase 0.5)

Process-tree resource sampler. Supersedes the Phase 0 version by adding:
  * repeated sampling over a window (mean and peak, not a single snapshot)
  * system memory / swap context before and after
  * safe OFF-TREE matching by unique profile path (for browsers that are not
    direct children of the launcher)

Metric rationale: RSS double-counts shared pages; PSS from
/proc/<pid>/smaps_rollup is the primary attribution. USS = Private_Clean +
Private_Dirty.

Usage:
  measure_tree.py --root PID [--settle 25] [--window 10] [--samples 5] --json out.json
  measure_tree.py --match-profile /tmp/nexus-chrome-x [same opts]
"""

import argparse
import json
import os
import sys
import time

CLK_TCK = os.sysconf("SC_CLK_TCK")


def read_stat(pid):
    try:
        with open(f"/proc/{pid}/stat", "rb") as f:
            data = f.read().decode("utf-8", "replace")
    except (FileNotFoundError, ProcessLookupError, PermissionError):
        return None
    r = data.rfind(")")
    fields = data[r + 2:].split()
    try:
        return int(fields[1]), int(fields[11]), int(fields[12]), data[data.find("(") + 1:r]
    except (IndexError, ValueError):
        return None


def read_mem(pid):
    try:
        with open(f"/proc/{pid}/smaps_rollup", "r", encoding="utf-8", errors="replace") as f:
            lines = f.readlines()
    except (FileNotFoundError, ProcessLookupError, PermissionError):
        return None
    m = {"rss": 0, "pss": 0, "uss": 0}
    for line in lines:
        if line.startswith("Rss:"):
            m["rss"] = int(line.split()[1])
        elif line.startswith("Pss:"):
            m["pss"] = int(line.split()[1])
        elif line.startswith("Private_Clean:"):
            m["uss"] += int(line.split()[1])
        elif line.startswith("Private_Dirty:"):
            m["uss"] += int(line.split()[1])
    return m


def snapshot():
    procs = {}
    for e in os.listdir("/proc"):
        if not e.isdigit():
            continue
        st = read_stat(int(e))
        if st:
            procs[int(e)] = st
    return procs


def descendants(root, procs):
    kids = {}
    for pid, (ppid, *_r) in procs.items():
        kids.setdefault(ppid, []).append(pid)
    out, stack, seen = [], [root], set()
    while stack:
        p = stack.pop()
        if p in seen:
            continue
        seen.add(p)
        out.append(p)
        stack.extend(kids.get(p, []))
    return out


def find_by_profile(path):
    """Find browser PIDs whose cmdline references this unique profile dir."""
    hits = []
    for e in os.listdir("/proc"):
        if not e.isdigit():
            continue
        try:
            with open(f"/proc/{e}/cmdline", "rb") as f:
                cmd = f.read().replace(b"\0", b" ").decode("utf-8", "replace")
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            continue
        if path in cmd:
            hits.append(int(e))
    return hits


def sysmem():
    out = {}
    try:
        with open("/proc/meminfo") as f:
            for line in f:
                k, v = line.split(":", 1)
                if k in ("MemTotal", "MemAvailable", "SwapTotal", "SwapFree", "SWAPFREE"):
                    out[k] = int(v.split()[0])
    except OSError:
        pass
    return out


def sample(root, external_pids):
    procs = snapshot()
    pids = set(descendants(root, procs)) if root else set()
    pids |= {p for p in external_pids if p in procs}
    mem = {"rss": 0, "pss": 0, "uss": 0}
    cpu = 0
    for pid in pids:
        m = read_mem(pid)
        if m:
            for k in mem:
                mem[k] += m[k]
        st = procs.get(pid)
        if st:
            cpu += st[1] + st[2]
    return mem, cpu, len(pids)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", type=int)
    ap.add_argument("--match-profile")
    ap.add_argument("--settle", type=float, default=25.0)
    ap.add_argument("--window", type=float, default=10.0)
    ap.add_argument("--samples", type=int, default=5)
    ap.add_argument("--json")
    ap.add_argument("--label", default="")
    a = ap.parse_args()

    if not a.root and not a.match_profile:
        ap.error("need --root or --match-profile")

    before = sysmem()
    print(f"settle {a.settle}s ...", file=sys.stderr)
    time.sleep(a.settle)

    external = find_by_profile(a.match_profile) if a.match_profile else []
    mem0, cpu0, n0 = sample(a.root, external)

    interval = a.window / max(1, a.samples)
    pss_series, cpu_series, n_series = [], [], []
    for _ in range(a.samples):
        time.sleep(interval)
        m, c, n = sample(a.root, external)
        pss_series.append(m["pss"] / 1024.0)
        cpu_series.append(c)
        n_series.append(n)
    mem1, cpu1, n1 = sample(a.root, external)

    cpu_start = cpu0
    cpu_end = cpu1
    cpu_pct = ((cpu_end - cpu_start) / CLK_TCK) / a.window * 100.0

    after = sysmem()
    res = {
        "label": a.label,
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "duration_s": round(a.settle + a.window, 1),
        "sample_count": len(pss_series),
        "pss_mib_mean": round(sum(pss_series) / len(pss_series), 1) if pss_series else 0.0,
        "pss_mib_peak": round(max(pss_series), 1) if pss_series else 0.0,
        "pss_mib_final": round(mem1["pss"] / 1024.0, 1),
        "uss_mib": round(mem1["uss"] / 1024.0, 1),
        "rss_mib_sum": round(mem1["rss"] / 1024.0, 1),
        "cpu_percent_one_core": round(cpu_pct, 2),
        "processes": n1,
        "sys_mem_available_mib_before": round(before.get("MemAvailable", 0) / 1024.0, 0),
        "sys_mem_available_mib_after": round(after.get("MemAvailable", 0) / 1024.0, 0),
        "swap_used_mib_before": round((before.get("SwapTotal", 0) - before.get("SwapFree", 0)) / 1024.0, 0),
        "swap_used_mib_after": round((after.get("SwapTotal", 0) - after.get("SwapFree", 0)) / 1024.0, 0),
    }
    if a.json:
        with open(a.json, "w") as f:
            json.dump(res, f, indent=2)
    print(json.dumps(res, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
