#!/usr/bin/env bash
# Install-style test: mount the dmg, copy the app out as a user would, run the bundled CLI and engine.
#   packaging/macos/test-dmg.sh acd-preview-macos-arm64.dmg
set -euo pipefail
DMG="${1:?usage: test-dmg.sh <file.dmg>}"
APP_NAME="Aircraft Constraint Designer"
MNT="$(mktemp -d)"
DEST="$(mktemp -d)"
cleanup() { hdiutil detach "$MNT" -quiet -force 2>/dev/null || true; }
trap cleanup EXIT
hdiutil attach "$DMG" -nobrowse -readonly -mountpoint "$MNT"
[ -L "$MNT/Applications" ] || { echo "missing Applications symlink" >&2; exit 1; }
cp -R "$MNT/$APP_NAME.app" "$DEST/"
APP="$DEST/$APP_NAME.app"
R="$APP/Contents/Resources"
for f in Contents/Info.plist Contents/MacOS/acd-ui Contents/MacOS/acd Contents/MacOS/acd-mdo \
         Contents/Resources/runtime/bin/python3 Contents/Resources/engine/acd_mdo/__init__.py \
         Contents/Resources/examples Contents/Resources/docs Contents/Resources/acd.icns; do
  [ -e "$APP/$f" ] || { echo "missing in app: $f" >&2; exit 1; }
done
plutil -lint "$APP/Contents/Info.plist"
codesign --verify --deep --strict "$APP"
# Environment a Finder-launched app would have: no ACD_* overrides, no PYTHONPATH.
unset PYTHONPATH ACD_PYTHON ACD_MDO_ENGINE
"$APP/Contents/MacOS/acd" --version
"$APP/Contents/MacOS/acd-mdo" engine
"$R/runtime/bin/python3" -c "import sys; print(sys.version)"
echo "dmg install test passed"
