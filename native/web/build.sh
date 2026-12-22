#!/usr/bin/env bash
# Builds the game for the browser into native/web/dist. Needs the wasm32-unknown-unknown target and wasm-bindgen-cli.
# Try it with: python3 -m http.server -d dist 8000, then open http://localhost:8000/?server=localhost:27700
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked --release -p openheim --target wasm32-unknown-unknown
rm -rf web/dist
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir web/dist target/wasm32-unknown-unknown/release/openheim.wasm
cargo run --locked --release -p openheim-net --bin openheim-server -- --content content --pack web/dist/content.pack
sed "s/data-build=\"dev\"/data-build=\"$(git rev-parse --short HEAD)\"/" web/index.html > web/dist/index.html
ls -l web/dist
