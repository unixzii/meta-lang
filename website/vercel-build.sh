#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# The Vercel build image may not include Rust. Keep the toolchain local to this build.
if ! command -v cargo >/dev/null; then
    toolchain="$(mktemp -d)"
    trap 'rm -rf "$toolchain"' EXIT
    export CARGO_HOME="$toolchain/cargo"
    export RUSTUP_HOME="$toolchain/rustup"
    curl --proto '=https' --tlsv1.2 -fsS https://sh.rustup.rs |
        sh -s -- -y --no-modify-path --profile minimal --default-toolchain stable
    export PATH="$CARGO_HOME/bin:$PATH"
fi

./build.sh
mkdir -p dist/generated
cp index.html styles.css app.js demo.js lucide-LICENSE.txt dist/
cp favicon.svg favicon.ico apple-touch-icon.png og.png dist/
cp generated/{Rasterizer.mjs,canvas.mjs,inter-OFL.txt} dist/generated/
cp generated/{Streamark.mjs,player.mjs,player.css,language-tour.md} dist/generated/
