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
check fmt fmt --all
check check check --workspace --all-targets
check clippy clippy --workspace --all-targets -- -D warnings
check test test --workspace
check build build --workspace
