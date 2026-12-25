#!/usr/bin/env bash
# Usage: check.sh [CARGO CHECK ARGS...]
set -eu
cd "$(dirname "$0")/.."
source scripts/lib.sh
export CARGO_TERM_COLOR=never
log=$(new_run_dir check)/check.log
status=0
cargo check --workspace --locked --all-targets "$@" >"$log" 2>&1 || status=$?
if ((status)); then
    show_failures "$log"
    echo "FAIL check"
else
    echo "PASS check"
fi
echo "Log $log"
exit "$status"
