#!/usr/bin/env bash
set -eu
: "${GUI_DIR:?Run via gui-start.sh}" "${GUI_WINDOW:?Missing app window}"
name=${1:?Expected image name}
[[ $name =~ ^[a-zA-Z0-9_-]+$ ]] || { echo "Invalid image name: $name" >&2; exit 2; }
args=()
if [[ -n ${2:-} ]]; then
    [[ $2 =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]] || { echo "Invalid crop, expected WxH+X+Y: $2" >&2; exit 2; }
    right=$((10#${BASH_REMATCH[1]} + 10#${BASH_REMATCH[3]}))
    bottom=$((10#${BASH_REMATCH[2]} + 10#${BASH_REMATCH[4]}))
    geometry=$(xdotool getwindowgeometry --shell "$GUI_WINDOW")
    width=$(sed -n 's/^WIDTH=//p' <<<"$geometry")
    height=$(sed -n 's/^HEIGHT=//p' <<<"$geometry")
    if ((right > width || bottom > height)); then
        echo "Crop $2 exceeds window ${width}x${height}" >&2
        exit 2
    fi
    args=(-crop "$2" +repage)
fi
file="$GUI_DIR/$name.png"
[[ ! -e $file ]] || { echo "Duplicate name $name" >&2; exit 1; }
magick import -window "$GUI_WINDOW" "${args[@]}" -strip "$file"
signature=$(magick identify -format '%wx%h-%#' "$file")
index="$GUI_DIR/.$signature"
if [[ -f $index ]]; then
    rm "$file"
    file=$(cat "$index")
else
    echo "$file" >"$index"
fi
preview=${file%.png}.preview.png
if [[ ${FULL_SIZE:-0} == 1 ]]; then
    echo "$file"
else
    if [[ ! -f $preview ]]; then
        magick "$file" -resize '960x720>' "$preview"
    fi
    echo "$preview"
fi
