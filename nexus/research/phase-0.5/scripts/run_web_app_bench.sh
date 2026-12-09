#!/usr/bin/env bash
# run_web_app_bench.sh — graphical Chromium-family app-window measurement.
#
# Launches N real application windows (--app=) under one browser instance with a
# throwaway, isolated profile. Never touches the user's real profile.
#
# Usage: run_web_app_bench.sh <chrome|brave> <label> <url> [<url>...]
set -uo pipefail
ENGINE="${1:?engine}"; LABEL="${2:?label}"; shift 2
[ "$#" -ge 1 ] || { echo "need a url"; exit 2; }

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DIR="$(dirname "$HERE")"
RAW="$DIR/raw"
PROFILE="/tmp/nexus-${ENGINE}-${LABEL}-$$"
LOG="$RAW/${ENGINE}-${LABEL}.log"
mkdir -p "$RAW"
: >"$LOG"

case "$ENGINE" in
  chrome) BIN="$(command -v google-chrome)" ;;
  brave)  BIN="/opt/brave.com/brave/brave" ;;
  *) echo "unsupported engine: $ENGINE"; exit 2 ;;
esac

echo "== [$ENGINE:$LABEL] $# app window(s) via $BIN"
for url in "$@"; do
  "$BIN" --app="$url" \
    --user-data-dir="$PROFILE" \
    --no-first-run --no-default-browser-check \
    --disable-sync --window-size=1200,800 >>"$LOG" 2>&1 &
  sleep 2
done

# Wait for the browser tree to exist.
for _ in $(seq 1 40); do
  sleep 0.5
  n=$(pgrep -f -- "--user-data-dir=$PROFILE" | wc -l)
  [ "$n" -ge 2 ] && break
done
echo "== processes in tree: $(pgrep -f -- "--user-data-dir=$PROFILE" | wc -l)"

python3 "$HERE/measure_tree.py" \
  --match-profile "$PROFILE" \
  --settle "${NEXUS_SETTLE:-25}" --window "${NEXUS_WINDOW:-10}" --samples 5 \
  --label "$LABEL" --json "$RAW/${ENGINE}-${LABEL}.json"

# Stop only this instance (unique profile path).
pkill -TERM -f -- "--user-data-dir=$PROFILE" 2>/dev/null
sleep 3
pkill -KILL -f -- "--user-data-dir=$PROFILE" 2>/dev/null
sleep 2
rm -rf "$PROFILE" 2>/dev/null
echo "== [$ENGINE:$LABEL] done"
