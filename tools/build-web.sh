#!/usr/bin/env bash
# Build the browser (WebAssembly) version of the app into $1 (default: web-dist).
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-bindgen-cli (same version as Cargo.lock).
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-web-dist}"
cargo build -p acd-ui --release --target wasm32-unknown-unknown
mkdir -p "$out"
wasm-bindgen --target web --no-typescript --out-dir "$out" --out-name acd-ui \
  target/wasm32-unknown-unknown/release/acd-ui.wasm
cp crates/acd-ui/web/index.html crates/acd-ui/web/manifest.webmanifest "$out/"
for f in favicon.ico favicon-32.png apple-touch-icon.png icon-256.png icon-1024.png avides-stacked-dark.png; do
  cp "assets/icons/$f" "$out/$f"
done
if command -v wasm-opt >/dev/null; then
  wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals \
    "$out/acd-ui_bg.wasm" -o "$out/acd-ui_bg.wasm" || true
fi
ls -la "$out"
