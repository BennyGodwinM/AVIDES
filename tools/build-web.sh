#!/usr/bin/env bash
# Build the browser (WebAssembly) version of the app into $1 (default: web-dist).
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-bindgen-cli (same version as Cargo.lock).
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-web-dist}"
# The build id is compiled into the app and published in version.json so an open tab can tell a newer
# deploy exists (see crates/acd-ui/src/updater_web.rs).
export ACD_BUILD="${ACD_BUILD:-$(git rev-parse --short HEAD 2>/dev/null || date +%s)}"
cargo build -p acd-ui --release --target wasm32-unknown-unknown
cargo build -p acd-crypto-wasm --release --target wasm32-unknown-unknown
mkdir -p "$out"
wasm-bindgen --target web --no-typescript --out-dir "$out" --out-name acd-ui \
  target/wasm32-unknown-unknown/release/acd-ui.wasm
# The encryption module the page runs in a Web Worker (keeps Argon2id off the UI thread).
wasm-bindgen --target web --no-typescript --out-dir "$out" --out-name crypto \
  target/wasm32-unknown-unknown/release/acd_crypto_wasm.wasm
cp crates/acd-ui/web/crypto-worker.js "$out/"
cp crates/acd-ui/web/index.html crates/acd-ui/web/manifest.webmanifest "$out/"
python3 tools/ci/web-version.py "$out" "$ACD_BUILD"
sed "s/__BUILD__/$ACD_BUILD/" crates/acd-ui/web/sw.js > "$out/sw.js"
for f in favicon.ico favicon-32.png apple-touch-icon.png icon-256.png icon-1024.png avides-stacked-dark.png; do
  cp "assets/icons/$f" "$out/$f"
done
if command -v wasm-opt >/dev/null; then
  wasm-opt -Oz --all-features "$out/acd-ui_bg.wasm" -o "$out/acd-ui_bg.wasm" || true
  wasm-opt -Oz --all-features "$out/crypto_bg.wasm" -o "$out/crypto_bg.wasm" || true
fi
ls -la "$out"
