#!/bin/sh
# Keep signed release history separate from the locally built runner tests.
set -eu

dir=${1:?usage: scripts/check-published-extensions.sh DIR [OWNER/REPO]}
repo=${2:-JudahZF/tetrad-extensions}
mkdir -p "$dir"
dir=$(cd "$dir" && pwd)
cd "$(dirname "$0")/.."
scripts/fetch-extensions.sh "$dir" "$repo"
cargo run --quiet --locked -p tetrad-extension-cli -- verify-catalog \
    --repo-dir "$dir" --source "$repo" --packages
