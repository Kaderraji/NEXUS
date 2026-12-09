#!/usr/bin/env bash
# run_webkit_bench.sh - WebKitGTK proxy measurement for NEXUS Phase 0.
#
# Runs the GTK3 + WebKit2GTK-4.1 harness with N URLs, then samples its process
# tree. Visible windows appear on the desktop during the run and close by
# themselves. Nothing is installed, configured or modified.
#
# Usage: run_webkit_bench.sh <label> <url> [<url> ...]
set -uo pipefail

LABEL="${1:?label required}"; shift
[ "$#" -ge 1 ] || { echo "need at least one url"; exit 2; }

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RAW="$HERE/../raw"
LOADJSON="$RAW/webkit-${LABEL}-loads.json"
OUTJSON="$RAW/webkit-${LABEL}.json"
HOLD="${NEXUS_HOLD:-45}"

echo "== [$LABEL] WebKitGTK proxy with $# view(s)"
START_NS=$(date +%s%N)
python3 "$HERE/webkit_harness.py" --label "$LABEL" --hold "$HOLD" --json "$LOADJSON" --urls "$@" \
  >"$RAW/webkit-${LABEL}.log" 2>&1 &
HARNESS_PID=$!

# Wait until the WebKit network/GPU helper processes appear.
FIRST=""
for _ in $(seq 1 80); do
  sleep 0.25
  n=$(pgrep -P "$HARNESS_PID" 2>/dev/null | wc -l)
  if [ "$n" -ge 2 ]; then FIRST=$(date +%s%N); break; fi
  kill -0 "$HARNESS_PID" 2>/dev/null || { echo "== harness exited early"; tail -5 "$RAW/webkit-${LABEL}.log"; exit 4; }
done
if [ -n "$FIRST" ]; then
  echo "== child processes up after $(( (FIRST - START_NS) / 1000000 )) ms"
else
  echo "== warning: helper processes not detected before timeout"
fi

python3 "$HERE/measure_tree.py" \
  --root "$HARNESS_PID" \
  --settle "${NEXUS_SETTLE:-25}" \
  --window "${NEXUS_WINDOW:-8}" \
  --json "$OUTJSON"
STATUS=$?

kill -TERM "$HARNESS_PID" 2>/dev/null
sleep 2
kill -KILL "$HARNESS_PID" 2>/dev/null
pkill -f -- "webkit_harness.py --label $LABEL" 2>/dev/null
sleep 1
pkill -f -- "--label $LABEL" 2>/dev/null

echo "== [$LABEL] done -> raw/webkit-${LABEL}.json"
[ -f "$LOADJSON" ] && { echo "== page loads:"; cat "$LOADJSON"; }
exit "$STATUS"
