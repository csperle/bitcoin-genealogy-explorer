#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
if [[ ${1:-} != --run ]]; then
    exec scripts/gui-start.sh scripts/gui-smoke-test.sh --run
fi
start=$(scripts/screenshot.sh start)
echo "$start"
xdotool mousemove --window "$GUI_WINDOW" 1180 28 click 1 mousemove 1 1
sleep 0.5
settings=$(scripts/screenshot.sh settings)
echo "$settings"
[[ $settings != "$start" ]] || { echo "Unchanged window" >&2; exit 1; }
timeout 5 xdotool windowsize --sync "$GUI_WINDOW" 500 360
sleep 0.5
scripts/screenshot.sh compact
