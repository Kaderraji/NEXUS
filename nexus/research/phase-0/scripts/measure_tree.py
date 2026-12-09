#!/usr/bin/env python3
"""
measure_tree.py - process-tree resource sampler for NEXUS Phase 0 benchmarks.

Why this exists:
  Naively summing RSS across a browser process tree double-counts shared
  memory (each Chromium/WebKit renderer maps the same shared libraries and,
  for Chromium, large shared-memory regions). This sampler reads
  /proc/<pid>/smaps_rollup, which gives the kernel's already-proportional
  PSS attribution, and sums it over the tree.

Reported per process:
  rss  - Resident Set Size (double-counts shared pages; reported for reference)
  pss  - Proportional Set Size (primary metric)
  uss  - Private_Clean + Private_Dirty (unshared, freed when process exits)

CPU:
  Sums utime+stime across the tree in clock ticks, sampled before and after a
  sleep, and reports percent-of-one-core occupancy.

Usage:
  measure_tree.py --root PID [--settle 25] [--window 10] [--json out.json]
  measure_tree.py --match PATTERN ...   (resolves root as the oldest matching proc)
"""

import argparse
import json
import os
import pathlib
import sys
import time

CLK_TCK = os.sysconf("SC_CLK_TCK")


def read_status(pid):
    """Return (ppid, utime, stime, comm) for a pid, or None if it vanished."""
    try:
        with open(f"/proc/{pid}/stat", "rb") as f:
            data = f.read().decode("utf-8", "replace")
    except (FileNotFoundError, ProcessLookupError, PermissionError):
        return None
    # comm may contain spaces/parens; parse from the last ')'
    rparen = data.rfind(")")
    comm = data[data.find("(") + 1:rparen]
    fields = data[rparen + 2:].split()
    # fields[0] == state, fields[1] == ppid, utime == index 11, stime == 12
    try:
        return int(fields[1]), int(fields[11]), int(fields[12]), comm
    except (IndexError, ValueError):
        return None


def read_mem(pid):
    """Return dict of rss/pss/uss in kB from smaps_rollup, or None."""
    try:
        with open(f"/proc/{pid}/smaps_rollup", "r", encoding="utf-8", errors="replace") as f:
            lines = f.readlines()
    except (FileNotFoundError, ProcessLookupError, PermissionError):
        return None
    mem = {"rss": 0, "pss": 0, "uss": 0}
    for line in lines:
        if line.startswith("Rss:"):
            mem["rss"] = int(line.split()[1])
        elif line.startswith("Pss:"):
            mem["pss"] = int(line.split()[1])
        elif line.startswith("Private_Clean:"):
            mem["uss"] += int(line.split()[1])
        elif line.startswith("Private_Dirty:"):
            mem["uss"] += int(line.split()[1])
    return mem


def snapshot():
    """Map pid -> (ppid, utime, stime, comm) for every visible process."""
    procs = {}
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        pid = int(entry)
        st = read_status(pid)
        if st is not None:
            procs[pid] = st
    return procs


def descendants(root, procs):
    """Return root plus all transitive children."""
    children = {}
    for pid, (ppid, *_rest) in procs.items():
        children.setdefault(ppid, []).append(pid)
    out, stack = [], [root]
    seen = set()
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        out.append(pid)
        stack.extend(children.get(pid, []))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", type=int, help="root pid of the process tree")
    ap.add_argument("--match", help="substring to match in cmdline to find root")
    ap.add_argument("--settle", type=float, default=25.0, help="seconds to wait before measuring")
    ap.add_argument("--window", type=float, default=10.0, help="CPU sampling window seconds")
    ap.add_argument("--json", help="write raw result json here")
    args = ap.parse_args()

    if args.root is None:
        if not args.match:
            ap.error("need --root or --match")
        candidates = []
        for entry in os.listdir("/proc"):
            if not entry.isdigit():
                continue
            pid = int(entry)
            try:
                cmd = pathlib.Path(f"/proc/{pid}/cmdline").read_bytes().replace(b"\0", b" ").decode("utf-8", "replace")
            except (FileNotFoundError, ProcessLookupError, PermissionError):
                continue
            if args.match in cmd:
                candidates.append((pid, cmd))
        if not candidates:
            print(f"ERROR: no process matching {args.match!r}", file=sys.stderr)
            return 2
        candidates.sort()
        args.root = candidates[0][0]
        print(f"resolved root pid {args.root}", file=sys.stderr)

    print(f"settling {args.settle}s ...", file=sys.stderr)
    time.sleep(args.settle)

    procs0 = snapshot()
    pids = descendants(args.root, procs0)
    cpu0 = {pid: procs0[pid][1] + procs0[pid][2] for pid in pids if pid in procs0}

    print(f"sampling CPU over {args.window}s ...", file=sys.stderr)
    time.sleep(args.window)

    procs1 = snapshot()
    pids1 = descendants(args.root, procs1)
    all_pids = sorted(set(pids) | set(pids1))

    per_proc = []
    totals = {"rss": 0, "pss": 0, "uss": 0, "cpu_ticks": 0, "processes": 0, "alive": 0}
    for pid in all_pids:
        mem = read_mem(pid) or {"rss": 0, "pss": 0, "uss": 0}
        c0 = cpu0.get(pid, 0)
        c1 = procs1[pid][1] + procs1[pid][2] if pid in procs1 else c0
        ticks = max(0, c1 - c0)
        rec = {
            "pid": pid,
            "comm": (procs1.get(pid) or procs0.get(pid))[3],
            "rss_kb": mem["rss"],
            "pss_kb": mem["pss"],
            "uss_kb": mem["uss"],
            "cpu_ticks": ticks,
            "alive": pid in procs1,
        }
        per_proc.append(rec)
        for k in ("rss", "pss", "uss"):
            totals[k] += mem[k]
        totals["cpu_ticks"] += ticks
        totals["processes"] += 1
        if rec["alive"]:
            totals["alive"] += 1

    cpu_pct = (totals["cpu_ticks"] / CLK_TCK) / args.window * 100.0

    result = {
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "root_pid": args.root,
        "settle_s": args.settle,
        "window_s": args.window,
        "totals": {
            "pss_mib": round(totals["pss"] / 1024, 1),
            "rss_mib_sum": round(totals["rss"] / 1024, 1),
            "uss_mib": round(totals["uss"] / 1024, 1),
            "cpu_percent_one_core": round(cpu_pct, 2),
            "processes": totals["processes"],
            "alive": totals["alive"],
        },
        "per_process": sorted(per_proc, key=lambda r: -r["pss_kb"]),
    }

    if args.json:
        with open(args.json, "w", encoding="utf-8") as f:
            json.dump(result, f, indent=2)

    print(json.dumps(result["totals"], indent=2))
    print("\ntop processes by PSS:")
    for rec in result["per_process"][:12]:
        print(f"  pid {rec['pid']:>7}  pss {rec['pss_kb']/1024:8.1f} MiB  rss {rec['rss_kb']/1024:8.1f} MiB  "
              f"cpu {rec['cpu_ticks']:>4}t  {rec['comm'][:28]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
