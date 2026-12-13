#!/usr/bin/env bash
# Download official macOS builds of SU2 and Gmsh into <dest>/tools/.
#   usage: bundle-tools.sh <dest> <arch>      arch: arm64 | x86_64
# Result:  <dest>/tools/su2/bin/SU2_CFD ...   (LICENSE-SU2.txt next to it)
#          <dest>/tools/gmsh/bin/gmsh, <dest>/tools/gmsh/lib/libgmsh*.dylib
# <dest> is the app's Contents/Resources, so the app finds them at ../Resources/tools.
# Runs on macOS only (it executes the binaries to verify them).
set -euo pipefail

SU2_VERSION="${SU2_VERSION:-v8.5.0}"   # newest tag that still ships a macOS asset (v8.6.0 has none)
SU2_SHA256="${SU2_SHA256:-90a967598cccef540355450bd6c52961942ee8868764749d53191387623eba79}"
GMSH_VERSION="${GMSH_VERSION:-4.15.2}"

dest="${1:?usage: bundle-tools.sh <dest> <arch: arm64|x86_64>}"
arch="${2:?usage: bundle-tools.sh <dest> <arch: arm64|x86_64>}"
case "$arch" in
  arm64)  gmsh_flavor=MacOSARM ;;
  x86_64) gmsh_flavor=MacOSX ;;
  *) echo "unknown arch '$arch'" >&2; exit 2 ;;
esac

tools="$dest/tools"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
rm -rf "$tools/su2" "$tools/gmsh"
mkdir -p "$tools/su2" "$tools/gmsh"

sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }

# --- SU2 (LGPL-2.1). Upstream publishes one macOS zip, x86_64 only (SU2-<v>-macos64.zip, which
# contains macos64.zip -> bin/). On Apple silicon it runs under Rosetta 2.
su2_url="https://github.com/su2code/SU2/releases/download/${SU2_VERSION}/SU2-${SU2_VERSION}-macos64.zip"
curl -fsSL -o "$work/su2.zip" "$su2_url"
[ "$(sha256 "$work/su2.zip")" = "$SU2_SHA256" ] || { echo "SU2 checksum mismatch" >&2; exit 1; }
unzip -q "$work/su2.zip" -d "$work/su2-outer"
unzip -q "$work/su2-outer/macos64.zip" -d "$work/su2"
cp -R "$work/su2/bin" "$tools/su2/bin"
chmod +x "$tools/su2/bin/"SU2_* 2>/dev/null || true
curl -fsSL -o "$tools/su2/LICENSE-SU2.txt" "https://raw.githubusercontent.com/su2code/SU2/${SU2_VERSION}/LICENSE.md"

# --- Gmsh (GPL-2.0+), native arm64 and x86_64 SDK tarballs from gmsh.info.
# The SDK holds bin/gmsh (rpath -> ../lib/libgmsh) without the GUI app.
g="gmsh-${GMSH_VERSION}-${gmsh_flavor}-sdk.tgz"
curl -fsSL -o "$work/$g" "https://gmsh.info/bin/macOS/$g"
want="$(curl -fsSL "https://gmsh.info/bin/macOS/$g.sha256" | cut -d' ' -f1)"
[ "$(sha256 "$work/$g")" = "$want" ] || { echo "Gmsh checksum mismatch" >&2; exit 1; }
tar -xzf "$work/$g" -C "$work"
sdk="$work/gmsh-${GMSH_VERSION}-${gmsh_flavor}-sdk"
mkdir -p "$tools/gmsh/bin" "$tools/gmsh/lib"
cp "$sdk/bin/gmsh" "$tools/gmsh/bin/"
cp -R "$sdk"/lib/libgmsh*.dylib "$tools/gmsh/lib/"
cp "$sdk/README.txt" "$tools/gmsh/README-gmsh.txt"
printf 'Gmsh is GPL-2.0-or-later with exceptions: https://gmsh.info/LICENSE.txt\nSource: https://gmsh.info/src/gmsh-%s-source.tgz\n' "$GMSH_VERSION" > "$tools/gmsh/LICENSE-GMSH.txt"

# --- Verify they run (arm64 hosts need Rosetta for SU2: softwareupdate --install-rosetta).
"$tools/su2/bin/SU2_CFD" --help >/dev/null
"$tools/gmsh/bin/gmsh" --version
echo "bundled SU2 ${SU2_VERSION} and Gmsh ${GMSH_VERSION} ($arch) into $tools"
