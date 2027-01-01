#!/bin/sh
# Build the SDK v2 sample repository for host tests. The test key is disposable.
# Usage: scripts/stage-extensions.sh DIR (empty or new). Needs Cargo, npm and jq.
set -eu

dir=${1:?usage: scripts/stage-extensions.sh DIR}
mkdir -p "$dir"
dir=$(cd "$dir" && pwd)
if [ -n "$(ls -A "$dir")" ]; then
    echo "error: use an empty test repository: $dir" >&2
    exit 1
fi
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$dir/packages"

cargo build --locked -p tetrad-extension-cli --message-format=json-render-diagnostics > "$work/build"
ext=$(jq -er 'select(.target.name == "tetrad-ext" and .executable) | .executable' "$work/build")

# Keep the builds out of the checkout. NAM A2 imports A1 sources, and the
# local SDK is a relative npm dependency, so preserve the directory layout.
tar --exclude=node_modules --exclude=dist -cf "$work/source.tar" sdk extensions
tar -xf "$work/source.tar" -C "$work"
for project in "$work"/extensions/* "$work"/extensions/fixtures/*; do
    if [ -f "$project/src/index.ts" ]; then
        npm ci --prefix "$project" --ignore-scripts --no-audit --no-fund
    elif [ ! -f "$project/tetrad-extension.json" ]; then
        continue
    fi
    "$ext" build "$project"
    # The native program files are distributed separately. The CLI tests
    # exercise native packaging with synthetic files on a clean checkout.
    if [ "$project" = "$work/extensions/doom" ] && [ ! -d "$project/app" ]; then
        echo "DOOM manifest checked. Run extensions/doom/fetch.sh to include the program."
        continue
    fi
    "$ext" package "$project" --out "$work/current.tetradext"
    stem=$(jq -er '.manifest | "\(.id)-\(.version)"' "$work/current.tetradext")
    for file in "$work"/current.*; do
        mv "$file" "$dir/packages/$stem.${file##*/current.}"
    done
done

"$ext" keygen --out "$work/keys"
"$ext" catalog --repo-dir "$dir" --key "$work/keys/signing.key" --tag local
"$ext" stage --repo-dir "$dir" --source local/extensions --store "$dir/store"
