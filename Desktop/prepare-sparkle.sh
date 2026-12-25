#!/bin/bash
set -euo pipefail
# Also sourced by package.sh for the shared verified_asset function.
cd "$(dirname "${BASH_SOURCE[0]}")"
mkdir -p target/assets
verified_asset() {
    local url="$1" path="$2" hash="$3"
    if [[ ! -f "$path" ]]; then
        curl --fail --location --retry 3 --max-time 300 --output "$path.part" "$url"
        echo "$hash  $path.part" | shasum -a 256 -c -
        mv "$path.part" "$path"
    fi
    echo "$hash  $path" | shasum -a 256 -c -
}
sparkle=target/assets/Sparkle
verified_asset "https://github.com/sparkle-project/Sparkle/releases/download/2.10.0/Sparkle-for-Swift-Package-Manager.zip" \
    target/assets/Sparkle.zip 17e28312b8e18ab7cdbbe09a6fb28cc55a5479ec6c371dbc07cdecd2a14fd959
mkdir -p "$sparkle"
ditto -x -k target/assets/Sparkle.zip "$sparkle"
