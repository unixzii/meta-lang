#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
example=../examples/rasterizer
cargo run --quiet --locked -p metac -- "$example/meta/Rasterizer.meta" --target js --output generated
cp "$example/web/canvas.mjs" "$example/meta/inter-OFL.txt" generated/
