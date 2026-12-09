#!/usr/bin/env bash
# run_chrome_bench.sh - controlled Chrome baseline measurement for NEXUS Phase 0.
#
# Non-destructive by design:
#   * uses a throwaway profile under /tmp (never touches the user's real profile)
#   * never modifies browser or system configuration
#   * does not kill any pre-existing browser process (it only stops the instance
#     it started itself, matched by that instance's pid and unique profile dir)
#
# One Chrome instance hosts N web-app targets, created through the DevTools
# protocol. This mirrors the Chromium baseline we care about: a single browser
# process tree serving multiple installed web applications that share browser
# and GPU processes.
#
# Usage: run_chrome_bench.sh <label> <url> [<url> ...]
set -uo pipefail

LABEL="${1:?label required}"; shift
[ "$#" -ge 1 ] || { echo "need at least one url"; exit 2; }

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RAW="$HERE/../raw"
PROFILE="/tmp/nexus-bench-${LABEL}-$$"
LOG="$RAW/chrome-${LABEL}.log"
PORT=$(( 9200 + ($$ % 600) ))
mkdir -p "$RAW"
: >"$LOG"

echo "== [$LABEL] Chrome instance, apps: $*"
echo "== profile: $PROFILE  devtools port: $PORT"

START_NS=$(date +%s%N)
google-chrome \
  --headless=new \
  --user-data-dir="$PROFILE" \
  --remote-debugging-port="$PORT" \
  --no-first-run \
  --no-default-browser-check \
  --disable-features=Translate,ChromeWhatsNewUI \
  --disable-sync \
  --window-size=1600,900 \
  about:blank >>"$LOG" 2>&1 &
CHROME_PID=$!

# Wait for the DevTools endpoint to answer.
READY_NS=""
for _ in $(seq 1 120); do
  sleep 0.25
  if curl -s --max-time 1 "http://127.0.0.1:$PORT/json/version" >/dev/null 2>&1; then
    READY_NS=$(date +%s%N); break
  fi
  kill -0 "$CHROME_PID" 2>/dev/null || { echo "== chrome exited early"; tail -5 "$LOG"; exit 4; }
done
if [ -z "$READY_NS" ]; then echo "== devtools never became ready"; tail -5 "$LOG"; kill "$CHROME_PID" 2>/dev/null; exit 4; fi
echo "== devtools ready after $(( (READY_NS - START_NS) / 1000000 )) ms"

# Create one target per web application.
LOAD_LOG="$RAW/chrome-${LABEL}-targets.json"
: >"$LOAD_LOG"
for url in "$@"; do
  printf '{"url":"%s","target":' "$url" >>"$LOAD_LOG"
  curl -s --max-time 15 -X PUT "http://127.0.0.1:$PORT/json/new?$(printf '%s' "$url" | sed 's|:|%3A|g; s|/|%2F|g')" >>"$LOAD_LOG" 2>&1 || echo 'null' >>"$LOAD_LOG"
  printf '}\n' >>"$LOAD_LOG"
done
echo "== targets created, now $(curl -s "http://127.0.0.1:$PORT/json/list" | grep -c '"type": "page"') page targets"

python3 "$HERE/measure_tree.py" \
  --root "$CHROME_PID" \
  --settle "${NEXUS_SETTLE:-30}" \
  --window "${NEXUS_WINDOW:-10}" \
  --json "$RAW/chrome-${LABEL}.json"
STATUS=$?

# Stop only the instance this script started.
kill -TERM "$CHROME_PID" 2>/dev/null
sleep 3
kill -KILL "$CHROME_PID" 2>/dev/null
pkill -f -- "--user-data-dir=$PROFILE" 2>/dev/null
sleep 2
rm -rf "$PROFILE" 2>/dev/null || echo "warn: could not remove $PROFILE"

echo "== [$LABEL] done -> raw/chrome-${LABEL}.json"
exit "$STATUS"
