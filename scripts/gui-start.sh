#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
source scripts/lib.sh
if [[ $# == 0 ]]; then
    echo "Usage: $0 COMMAND [ARGS...]" >&2
    exit 2
fi
if [[ $1 != --inside-xvfb ]]; then
    export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}"
    cargo build --locked --quiet
    export XDG_RUNTIME_DIR
    XDG_RUNTIME_DIR=$(mktemp -d)
    trap 'rm -rf "$XDG_RUNTIME_DIR"' EXIT
    export LIBGL_ALWAYS_SOFTWARE=1 WGPU_BACKEND=vulkan WINIT_UNIX_BACKEND=x11
    unset WAYLAND_DISPLAY
    xvfb-run -a -s '-screen 0 1920x1080x24 -nolisten tcp' scripts/gui-start.sh --inside-xvfb "$@"
    exit
fi
shift
export GUI_DIR GUI_WINDOW
GUI_DIR=$PWD/$(new_run_dir gui)
echo "GUI $GUI_DIR"
"${CARGO_TARGET_DIR:-target}/debug/bitcoin-genealogy-explorer" >"$GUI_DIR/app.log" 2>&1 &
app=$!
trap 'kill "$app" 2>/dev/null || true; wait "$app" || true' EXIT
fail() {
    echo "$1" >&2
    tail -20 "$GUI_DIR/app.log" >&2
    exit 1
}
for ((i=0; i<150; i++)); do
    if GUI_WINDOW=$(xdotool search --all --onlyvisible --pid "$app" --name '^Bitcoin Genealogy Explorer$' 2>/dev/null); then
        sleep 0.6
        status=0
        "$@" || status=$?
        kill -0 "$app" 2>/dev/null || fail 'App exited during the run'
        ! grep -q 'panicked at' "$GUI_DIR/app.log" || fail 'App panicked during the run'
        exit "$status"
    fi
    kill -0 "$app" 2>/dev/null || break
    sleep 0.1
done
fail 'App window unavailable'
