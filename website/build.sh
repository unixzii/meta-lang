#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
example=../examples/rasterizer
cargo run --quiet --locked -p metac -- "$example/meta/Rasterizer.meta" --target js --output generated
cp "$example/web/canvas.mjs" "$example/meta/inter-OFL.txt" generated/

example=../examples/streamark
cargo run --quiet --locked -p metac -- "$example/meta/Streamark.meta" --target js --output generated
cp -L "$example/web/"{player.mjs,player.css,language-tour.md} generated/
