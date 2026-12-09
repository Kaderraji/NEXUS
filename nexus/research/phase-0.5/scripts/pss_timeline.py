#!/usr/bin/env python3
"""Sample total PSS of a process tree over time. Prints CSV to stdout."""
import json
import os
import sys
import time


def read_stat(pid):
    try:
        with open(f"/proc/{pid}/stat", "rb") as f:
            d = f.read().decode("utf-8", "replace")
    except OSError:
        return None
    r = d.rfind(")")
    f = d[r + 2:].split()
    try:
        return int(f[1])
    except (IndexError, ValueError):
        return None


def children_map():
    m = {}
    for e in os.listdir("/proc"):
        if not e.isdigit():
            continue
        ppid = read_stat(int(e))
        if ppid is not None:
            m.setdefault(ppid, []).append(int(e))
    return m


def tree(root):
    m = children_map()
    out, stack, seen = [], [root], set()
    while stack:
        p = stack.pop()
        if p in seen:
            continue
        seen.add(p)
        out.append(p)
        stack.extend(m.get(p, []))
    return out


def pss(pid):
    try:
        with open(f"/proc/{pid}/smaps_rollup") as f:
            for line in f:
                if line.startswith("Pss:"):
                    return int(line.split()[1])
    except OSError:
        return 0
    return 0


def main():
    root = int(sys.argv[1])
    interval = float(sys.argv[2]) if len(sys.argv) > 2 else 2.0
    duration = float(sys.argv[3]) if len(sys.argv) > 3 else 60.0
    out_json = sys.argv[4] if len(sys.argv) > 4 else None
    t0 = time.monotonic()
    series = []
    print("t_s,pss_mib,processes", flush=True)
    while True:
        el = time.monotonic() - t0
        if el > duration:
            break
        pids = tree(root)
        total = sum(pss(p) for p in pids)
        row = {"t": round(el, 1), "pss_mib": round(total / 1024.0, 1), "procs": len(pids)}
        series.append(row)
        print(f"{row['t']},{row['pss_mib']},{row['procs']}", flush=True)
        time.sleep(interval)
    if out_json:
        with open(out_json, "w") as f:
            json.dump(series, f, indent=2)


if __name__ == "__main__":
    main()
