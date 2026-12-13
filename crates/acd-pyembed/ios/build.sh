#!/usr/bin/env bash
# Link test: build acd-pyembed (feature `embed`) for the iOS simulator against BeeWare's Python.xcframework and link a C host.
# Needs macOS + Xcode. usage: ios/build.sh [simulator|device]   env: PY_SUPPORT_TAG (default 3.13-b19), PY_VER (3.13)
# Status: written from the docs, exercised only by .github/workflows/ios-python.yml (see docs/ios-python.md).
set -euxo pipefail
cd "$(dirname "$0")/.."
TAG="${PY_SUPPORT_TAG:-3.13-b19}"; PYV="${PY_VER:-3.13}"; BN="${TAG#*-}"
WORK="${WORK:-$PWD/target/ios-python}"; mkdir -p "$WORK"
if [ ! -d "$WORK/support/Python.xcframework" ]; then
  mkdir -p "$WORK/support"
  curl -fsSL -o "$WORK/support.tar.gz" "https://github.com/beeware/Python-Apple-support/releases/download/$TAG/Python-$PYV-iOS-support.$BN.tar.gz"
  tar -xzf "$WORK/support.tar.gz" -C "$WORK/support"
fi
XCF="$WORK/support/Python.xcframework"
if [ "${1:-simulator}" = device ]; then SLICE=ios-arm64; TRIPLE=aarch64-apple-ios; CT=arm64-apple-ios13.0; SDK=iphoneos
else SLICE=ios-arm64_x86_64-simulator; TRIPLE=aarch64-apple-ios-sim; CT=arm64-apple-ios13.0-simulator; SDK=iphonesimulator; fi
ls "$XCF" "$XCF/$SLICE" "$XCF/$SLICE/lib" "$XCF/$SLICE/platform-config"/* || true
SYSCONF="$(find "$XCF/$SLICE" -name "_sysconfigdata*.py" | head -1)"; echo "sysconfigdata: $SYSCONF"
rustup target add "$TRIPLE"
# pyo3 cross build: version + stdlib dir come from the xcframework slice; no host interpreter is run.
export PYO3_CROSS=1 PYO3_CROSS_PYTHON_VERSION="$PYV" PYO3_CROSS_LIB_DIR="$(dirname "$SYSCONF")"
cargo rustc --release --features embed --target "$TRIPLE" --lib --crate-type staticlib
SDKROOT="$(xcrun --sdk $SDK --show-sdk-path)"
clang -target "$CT" -isysroot "$SDKROOT" ios/host.c \
  "target/$TRIPLE/release/libacd_pyembed.a" -F "$XCF/$SLICE" -framework Python -framework CoreFoundation \
  -Wl,-rpath,@executable_path/Frameworks -o "$WORK/acd_pyembed_host"
file "$WORK/acd_pyembed_host"
echo "LINK OK ($TRIPLE)"
