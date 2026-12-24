#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
if [[ ${1:-} != --run ]]; then
    exec scripts/gui-start.sh scripts/gui-smoke-test.sh --run
fi
start=$(scripts/gui-do.sh shot start)
echo "$start"
settings=$(scripts/gui-do.sh click 1180 28 move 1 1 shot settings)
echo "$settings"
[[ $settings != "$start" ]] || { echo "Unchanged window" >&2; exit 1; }
scripts/gui-do.sh resize 500 360 shot compact
