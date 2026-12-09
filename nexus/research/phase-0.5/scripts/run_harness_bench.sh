#!/usr/bin/env bash
# run_harness_bench.sh — native GTK4 + WebKitGTK 6 harness measurement.
#
# Usage: run_harness_bench.sh <label> <url> [<url>...]
set -uo pipefail
LABEL="${1:?label}"; shift
[ "$#" -ge 1 ] || { echo "need a url"; exit 2; }

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DIR="$(dirname "$HERE")"
RAW="$DIR/raw"
BIN="$DIR/target/release/nexus-bench-harness"
PROFILE="/tmp/nexus-harness-${LABEL}-$$"
HOLD="${NEXUS_HOLD:-45}"
mkdir -p "$RAW"

[ -x "$BIN" ] || { echo "harness binary missing: $BIN"; exit 3; }

echo "== [webkit6:$LABEL] $# view(s)"
"$BIN" --urls "$@" --label "$LABEL" --hold "$HOLD" \
  --profile-root "$PROFILE" --json "$RAW/webkit6-${LABEL}-loads.json" \
  >"$RAW/webkit6-${LABEL}.log" 2>&1 &
HARNESS_PID=$!

for _ in $(seq 1 60); do
  sleep 0.5
  kill -0 "$HARNESS_PID" 2>/dev/null || { echo "harness exited early"; tail -5 "$RAW/webkit6-${LABEL}.log"; exit 4; }
  n=$(ps --ppid "$HARNESS_PID" -o pid= 2>/dev/null | wc -l)
  [ "$n" -ge 2 ] && break
done

python3 "$HERE/measure_tree.py" \
  --root "$HARNESS_PID" \
  --settle "${NEXUS_SETTLE:-25}" --window "${NEXUS_WINDOW:-10}" --samples 5 \
  --label "$LABEL" --json "$RAW/webkit6-${LABEL}.json"

# Reap the harness and any WebKit helpers it orphaned.
kill -TERM "$HARNESS_PID" 2>/dev/null
sleep 2
kill -KILL "$HARNESS_PID" 2>/dev/null
pkill -KILL -f -- "WebKitWebProcess.*$PROFILE" 2>/dev/null
pkill -KILL -f -- "WebKitNetworkProcess.*$PROFILE" 2>/dev/null
sleep 1
rm -rf "$PROFILE" 2>/dev/null
echo "== [webkit6:$LABEL] done"
