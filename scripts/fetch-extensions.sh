#!/bin/sh
# Downloads a published extension repository into DIR, in the layout `tetrad-ext` reads: the
# catalog, its signature and key, and every package in DIR/packages/, each checked against the
# catalog's SHA-256. Program files of packages with `app` stay in their releases.
#
# - Local SDK v2 tests: build and stage the repo's own extensions with `scripts/stage-extensions.sh`,
#   then run `TETRAD_EXTENSIONS_DIR=DIR cargo test --locked --workspace` (DIR must be absolute).
# - Published catalog check: `scripts/check-published-extensions.sh DIR [OWNER/REPO]` fetches with
#   this script, verifies the catalog signature, checks API 10 packages once present, and verifies
#   older API packages are rejected.
# - Publishing: fetch into a clone of the repository, add the new package, then `tetrad-ext
#   catalog` signs a catalog with every package (JudahZF/tetrad-extensions README).
#
# Usage: scripts/fetch-extensions.sh DIR [OWNER/REPO]   (default JudahZF/tetrad-extensions)
# Needs Cargo, curl and sha256sum. Run from a Tetrad checkout.
set -eu

dir=${1:?usage: scripts/fetch-extensions.sh DIR [OWNER/REPO]}
repo=${2:-JudahZF/tetrad-extensions}
mkdir -p "$dir/packages"
dir=$(cd "$dir" && pwd)
cd "$(dirname "$0")/.."
work=$(mktemp -d "$dir/.fetch.XXXXXXXX")
trap 'rm -rf "$work"' EXIT

for file in tetrad-extensions.json tetrad-extensions.sig tetrad-extensions.pub; do
    curl -fsSL --max-filesize 262144 -o "$work/$file" "https://raw.githubusercontent.com/$repo/HEAD/$file"
done

# Verify the signature and the path segments before using any name from the catalog.
cargo run --quiet --locked -p tetrad-extension-cli -- verify-catalog \
    --repo-dir "$work" --source "$repo" > "$work/assets"
while read -r tag name sha256 size; do
    package="$dir/packages/$name"
    if ! printf '%s  %s\n' "$sha256" "$package" | sha256sum -c --status - 2>/dev/null; then
        curl -fsSL --max-filesize "$size" -o "$work/package" "https://github.com/$repo/releases/download/$tag/$name"
        printf '%s  %s\n' "$sha256" "$work/package" | sha256sum -c --quiet -
        mv "$work/package" "$package"
    fi
done < "$work/assets"
mv "$work"/tetrad-extensions.* "$dir/"
echo "$repo: $(wc -l < "$work/assets") packages in $dir/packages"
