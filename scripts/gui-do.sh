#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
usage() {
    cat >&2 <<EOF
Usage: $0 [--norm] ACTION...
Runs actions in order and waits for a stable window after each input.
Starts a fresh app unless called via gui-start.sh. Reports inputs without visible effect.
Coordinates are window pixels. With --norm, coordinates and crops range from
0 to 1000 relative to the current window width and height; resize stays in pixels.
  click X Y | double X Y | right X Y | move X Y
  drag X1 Y1 X2 Y2
  scroll X Y STEPS          positive scrolls down, negative up
  type TEXT                 non-ASCII capitals arrive in lower case
  key KEYS                  e.g. key ctrl+a
  resize W H
  wait SECONDS
  shot NAME[:WxH+X+Y]       prints the image path
EOF
    exit 2
}

need() {
    (($1 <= $2)) || { echo "Missing arguments for $3" >&2; usage; }
}

is_int() {
    local value
    for value in "$@"; do
        [[ $value =~ ^-?[0-9]+$ ]] || { echo "Not an integer: $value" >&2; usage; }
    done
}

is_norm() {
    local value
    ((norm)) || return 0
    for value in "$@"; do
        ((value >= 0 && value <= 1000)) || { echo "Outside 0-1000 with --norm: $value" >&2; exit 2; }
    done
}

# Walks through all actions; validates only when run=0.
process() {
    local run=$1 action count
    shift
    while (($#)); do
        action=$1
        shift
        case $action in
            click|double|right|move|resize) count=2 ;;
            scroll) count=3 ;;
            drag) count=4 ;;
            type|key|wait|shot) count=1 ;;
            *) echo "Unknown action: $action" >&2; usage ;;
        esac
        need "$count" $# "$action"
        ((count == 1)) || is_int "${@:1:count}"
        case $action in
            click|double|right|move|scroll) is_norm "${@:1:2}" ;;
            drag) is_norm "${@:1:4}" ;;
        esac
        ((run == 0)) || perform "$action" "${@:1:count}"
        shift "$count"
    done
}

frame() {
    magick import -window "$GUI_WINDOW" rgba:- | sha256sum
}

settle() {
    local previous current i
    sleep 0.2
    previous=$(frame)
    for ((i=0; i<30; i++)); do
        sleep 0.1
        current=$(frame)
        [[ $current != "$previous" ]] || return 0
        previous=$current
    done
    echo "Window still changing after $1" >&2
}

window_size() {
    local geometry
    geometry=$(xdotool getwindowgeometry --shell "$GUI_WINDOW")
    width=$(sed -n 's/^WIDTH=//p' <<<"$geometry")
    height=$(sed -n 's/^HEIGHT=//p' <<<"$geometry")
}

pointer() {
    local x=$1 y=$2 width height
    shift 2
    if ((norm)); then
        window_size
        x=$((x * (width - 1) / 1000))
        y=$((y * (height - 1) / 1000))
    fi
    xdotool mousemove --window "$GUI_WINDOW" "$x" "$y" "$@"
}

crop() {
    local width height
    if ((norm)) && [[ $1 =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]]; then
        window_size
        echo "$((10#${BASH_REMATCH[1]} * width / 1000))x$((10#${BASH_REMATCH[2]} * height / 1000))+$((10#${BASH_REMATCH[3]} * width / 1000))+$((10#${BASH_REMATCH[4]} * height / 1000))"
    else
        echo "$1"
    fi
}

perform() {
    local action=$1 button before input="$*"
    shift
    case $action in
        move|resize|wait|shot) before= ;;
        *) before=$(frame) ;;
    esac
    case $action in
        click) pointer "$1" "$2" click 1 ;;
        double) pointer "$1" "$2" click --repeat 2 --delay 80 1 ;;
        right) pointer "$1" "$2" click 3 ;;
        move) pointer "$1" "$2" ;;
        drag)
            pointer "$1" "$2" mousedown 1
            sleep 0.1
            pointer "$((($1 + $3) / 2))" "$((($2 + $4) / 2))"
            sleep 0.1
            pointer "$3" "$4"
            sleep 0.1
            xdotool mouseup 1
            ;;
        scroll)
            pointer "$1" "$2"
            (($3 != 0)) || return 0
            button=5
            (($3 > 0)) || button=4
            xdotool click --repeat "${3#-}" --delay 30 "$button"
            ;;
        type) xdotool windowfocus --sync "$GUI_WINDOW" type --delay 20 -- "$1" ;;
        key) xdotool windowfocus --sync "$GUI_WINDOW" key -- "$1" ;;
        resize) timeout 5 xdotool windowsize --sync "$GUI_WINDOW" "$1" "$2" ;;
        wait) sleep "$1"; return ;;
        shot)
            if [[ $1 == *:* ]]; then
                scripts/screenshot.sh "${1%%:*}" "$(crop "${1#*:}")"
            else
                scripts/screenshot.sh "$1"
            fi
            return
            ;;
    esac
    settle "$action"
    [[ -z $before || $(frame) != "$before" ]] || echo "No visible change after: $input"
}

norm=0
if [[ ${1:-} == --norm ]]; then
    norm=1
    shift
fi
(($#)) || usage
process 0 "$@"
if [[ -z ${GUI_WINDOW:-} ]]; then
    ((norm == 0)) || set -- --norm "$@"
    exec scripts/gui-start.sh scripts/gui-do.sh "$@"
fi
process 1 "$@"
