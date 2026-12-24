#!/usr/bin/env bash
# Usage: test.sh [FILTER] [CARGO TEST ARGS...]
set -eu
cd "$(dirname "$0")/.."
source scripts/lib.sh
export CARGO_TERM_COLOR=never
log=$(new_run_dir test)/test.log
status=0
cargo test --workspace --locked --no-fail-fast "$@" >"$log" 2>&1 || status=$?
if ((status)); then
    show_failures "$log"
fi
if ! test_summary "$log" && ((status == 0)); then
    echo "No tests executed" >&2
    status=1
fi
echo "Log $log"
exit "$status"
