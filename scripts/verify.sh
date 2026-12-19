#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
mkdir -p target
logs=$(mktemp -d target/verify.XXXXXXXX)
echo "Logs $logs"
check() {
    local name=$1
    shift
    if cargo "$@" >"$logs/$name.log" 2>&1; then
        echo "PASS $name"
    else
        echo "FAIL $name" >&2
        tail -60 "$logs/$name.log" >&2
        exit 1
    fi
}
locked=()
case "${1:-}" in
    --check) locked=(--locked); check fmt fmt --all -- --check ;;
    "") check fmt fmt --all ;;
    *) echo "Usage: $0 [--check]" >&2; exit 2 ;;
esac
check check check --workspace "${locked[@]}" --all-targets
check clippy clippy --workspace "${locked[@]}" --all-targets -- -D warnings
check test test --workspace "${locked[@]}"
awk '/^test result: ok[.]/ { passed += $4; ignored += $8; filtered += $12 }
     END { printf "Tests: %d passed, %d ignored, %d filtered out\n", passed, ignored, filtered }' "$logs/test.log"
check build build --workspace "${locked[@]}"
