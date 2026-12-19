#!/usr/bin/env bash
set -eu
: "${GUI_DIR:?Run via gui-start.sh}" "${GUI_WINDOW:?Missing app window}"
name=${1:?Expected image name}
[[ $name =~ ^[a-zA-Z0-9_-]+$ ]]
args=()
if [[ -n ${2:-} ]]; then
    [[ $2 =~ ^[0-9]+x[0-9]+\+[0-9]+\+[0-9]+$ ]]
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
