#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

if [[ $# -eq 0 ]]; then
    set -- rasterizer solid streamark
fi

for example in "$@"; do
    case "$example" in
        rasterizer) module=Rasterizer ;;
        solid) module=Solid ;;
        streamark) module=Streamark ;;
        *) echo "Usage: $0 [rasterizer|solid|streamark] ..." >&2; exit 2 ;;
    esac

    source_file="$example/meta/$module.meta"
    swift_dir="$example/swift/Sources/${module}App/Generated"
    cargo run --quiet --locked -p metac -- "$source_file" --target js --output "$example/web/gen"
    cargo run --quiet --locked -p metac -- "$source_file" --target swift --output "$swift_dir"
    echo "Generated $example/web/gen/$module.mjs and $swift_dir/$module.swift"
done
