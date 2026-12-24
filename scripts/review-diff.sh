#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
base=${1:-HEAD}
if ! git rev-parse --verify --quiet "$base^{commit}" >/dev/null; then
    echo "Unknown revision: $base" >&2
    exit 2
fi
out=target/review.patch
mkdir -p target
# Keeps the output independent of the user's Git configuration.
plain=(--no-ext-diff --no-textconv --no-color)
patch=("${plain[@]}" --binary --src-prefix=a/ --dst-prefix=b/)
git diff "${patch[@]}" "$base" > "$out"
mapfile -d '' -t candidates < <(git ls-files --others --exclude-standard -z)
untracked=()
for file in "${candidates[@]}"; do
    [[ $file != "$out" ]] || continue
    untracked+=("$file")
    status=0
    git diff --no-index "${patch[@]}" -- /dev/null "$file" >> "$out" || status=$?
    [[ $status -le 1 ]] || exit "$status"
done
git --no-pager diff "${plain[@]}" --stat "$base"
if ((${#untracked[@]})); then
    echo "Untracked:"
    printf ' %s\n' "${untracked[@]}"
fi
echo "Patch: $out ($(wc -c <"$out") bytes)"
