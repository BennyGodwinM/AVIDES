#!/usr/bin/env bash
# Assemble "AVIDES.app" and a .dmg (Applications symlink) from release builds.
#
#   packaging/macos/build-app.sh --version 0.2.4 --out acd-preview-macos-arm64.dmg [--arch arm64|x64]
#
# Expects `cargo build --release -p acd -p acd-ui -p acd-mdo` to have run (target/release).
# Signing: with MACOS_SIGN_IDENTITY set the bundle is signed inside-out with the hardened runtime
# and, when APPLE_ID, APPLE_TEAM_ID and APPLE_APP_PASSWORD are also set, notarized and stapled.
# Otherwise it is ad-hoc signed (`codesign -s -`) and ships unsigned.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HERE="$ROOT/packaging/macos"
APP_NAME="AVIDES"
VERSION="" OUT="" ARCH="$(uname -m)" BIN="$ROOT/target/release" STAGE="$ROOT/dist/macos"
while [ $# -gt 0 ]; do
  case "$1" in
    --version) VERSION="$2"; shift 2 ;;
    --out) OUT="$2"; shift 2 ;;
    --arch) ARCH="$2"; shift 2 ;;
    --bin) BIN="$2"; shift 2 ;;
    --stage) STAGE="$2"; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 1 ;;
  esac
done
[ -n "$VERSION" ] && [ -n "$OUT" ] || { echo "--version and --out are required" >&2; exit 1; }
case "$ARCH" in arm64 | aarch64) PBS=aarch64 ;; x64 | x86_64) PBS=x86_64 ;; *) echo "bad arch $ARCH" >&2; exit 1 ;; esac
case "$OUT" in /*) ;; *) OUT="$PWD/$OUT" ;; esac

APP="$STAGE/$APP_NAME.app"
rm -rf "$STAGE"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

for b in acd-ui acd acd-mdo; do cp "$BIN/$b" "$APP/Contents/MacOS/$b"; done
sed "s/@VERSION@/$VERSION/g" "$HERE/Info.plist.in" > "$APP/Contents/Info.plist"
cp "$HERE/../../assets/icons/acd.icns" "$APP/Contents/Resources/acd.icns"
cp -R "$ROOT/examples" "$APP/Contents/Resources/"
# The offline user guide that Help opens (needs docs/requirements.txt and npm).
bash "$ROOT/docs/build-offline.sh" "$APP/Contents/Resources/help"
cp "$ROOT/README.md" "$ROOT/LICENSE" "$ROOT/CHANGELOG.md" "$APP/Contents/Resources/"
# Python + OpenMDAO runtime and engine for the optimizer.
ACD_PBS_ARCH="$PBS" "$ROOT/python/bundle_macos.sh" "$APP/Contents/Resources"

# --- Optional: SU2 / Gmsh (written by a separate change; skipped when the script is absent) ---
if [ -x "$HERE/bundle-tools.sh" ]; then
  # bundle-tools.sh takes arm64 | x86_64.
  "$HERE/bundle-tools.sh" "$APP/Contents/Resources" "$([ "$PBS" = aarch64 ] && echo arm64 || echo x86_64)"
fi
# --- end optional step ---

# --- Code signing, inside-out: every Mach-O in Resources, then the executables, then the app ---
IDENTITY="${MACOS_SIGN_IDENTITY:--}"
if [ "$IDENTITY" = "-" ]; then
  FLAGS=(--force --sign -)
else
  FLAGS=(--force --sign "$IDENTITY" --timestamp --options runtime --entitlements "$HERE/entitlements.plist")
fi
echo "Signing as: $([ "$IDENTITY" = "-" ] && echo ad-hoc || echo "$IDENTITY")"
find "$APP/Contents/Resources" -type f -print0 | while IFS= read -r -d '' f; do
  if file -b "$f" | grep -q 'Mach-O'; then codesign "${FLAGS[@]}" "$f"; fi
done
for b in acd acd-mdo acd-ui; do codesign "${FLAGS[@]}" "$APP/Contents/MacOS/$b"; done
codesign "${FLAGS[@]}" "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

# --- DMG with an Applications symlink ---
DMGSRC="$STAGE/dmg"
mkdir -p "$DMGSRC"
cp -R "$APP" "$DMGSRC/"
ln -s /Applications "$DMGSRC/Applications"
rm -f "$OUT"
hdiutil create -volname "$APP_NAME" -srcfolder "$DMGSRC" -fs HFS+ -format UDZO -ov "$OUT"
[ "$IDENTITY" = "-" ] || codesign --force --sign "$IDENTITY" --timestamp "$OUT"

if [ "$IDENTITY" != "-" ] && [ -n "${APPLE_API_KEY_P8:-}" ] && [ -n "${APPLE_API_KEY_ID:-}" ] && [ -n "${APPLE_API_ISSUER_ID:-}" ]; then
  # App Store Connect API key (preferred): no Apple ID password needed.
  echo "Notarizing $OUT (API key)"
  KEYFILE="$(mktemp -d)/AuthKey.p8"
  printf '%s\n' "$APPLE_API_KEY_P8" > "$KEYFILE"
  xcrun notarytool submit "$OUT" --key "$KEYFILE" --key-id "$APPLE_API_KEY_ID" \
    --issuer "$APPLE_API_ISSUER_ID" --wait
  rm -f "$KEYFILE"
  xcrun stapler staple "$OUT"
elif [ "$IDENTITY" != "-" ] && [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ] && [ -n "${APPLE_APP_PASSWORD:-}" ]; then
  echo "Notarizing $OUT"
  xcrun notarytool submit "$OUT" --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" \
    --password "$APPLE_APP_PASSWORD" --wait
  xcrun stapler staple "$OUT"
else
  echo "Not notarized (signing identity or Apple credentials not set)."
fi
echo "Built $OUT"
