#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
source scripts/lib.sh
export CARGO_TERM_COLOR=never
locked=()
fmt=(fmt --all)
case "${1:-}" in
    --check) locked=(--locked); fmt+=(-- --check) ;;
    "") ;;
    *) echo "Usage: $0 [--check]" >&2; exit 2 ;;
esac
logs=$(new_run_dir verify)
echo "Logs $logs"
check() {
    local name=$1
    shift
    if cargo "$@" >"$logs/$name.log" 2>&1; then
        echo "PASS $name"
    else
        echo "FAIL $name" >&2
        show_failures "$logs/$name.log"
        [[ $name != test ]] || test_summary "$logs/test.log" || true
        exit 1
    fi
}
check fmt "${fmt[@]}"
# Clippy also reports all diagnostics of cargo check.
check clippy clippy --workspace "${locked[@]}" --all-targets -- -D warnings
check test test --workspace "${locked[@]}" --no-fail-fast
test_summary "$logs/test.log"
check build build --workspace "${locked[@]}"
