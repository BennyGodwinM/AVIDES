#!/usr/bin/env bash
# Bundle a private Python runtime with OpenMDAO for the macOS app, so the OpenMDAO optimizer works
# on a Mac without Python. Produces <dest>/runtime/bin/python3 and <dest>/engine/acd_mdo, which is
# where acd-mdo looks for them (next to the executable, or ../Resources inside the .app).
#
#   python/bundle_macos.sh dist/Resources            # build machine's architecture
#   ACD_PBS_ARCH=x86_64 python/bundle_macos.sh dist/Resources
#
# Uses python-build-standalone (astral-sh/python-build-standalone, install_only, CPython 3.12) and
# installs python/requirements.txt into it with the bundle's own pip, so wheels match the arch.
set -euo pipefail

DEST="${1:?usage: bundle_macos.sh <dest-dir>}"
PY_MINOR="${ACD_PBS_PYTHON:-3.12}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
case "${ACD_PBS_ARCH:-$(uname -m)}" in
  arm64 | aarch64) ARCH=aarch64 ;;
  x86_64 | x64) ARCH=x86_64 ;;
  *) echo "unsupported architecture" >&2; exit 1 ;;
esac

mkdir -p "$DEST"
DEST="$(cd "$DEST" && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# Pick the asset from the latest (or pinned, ACD_PBS_TAG) python-build-standalone release.
api="https://api.github.com/repos/astral-sh/python-build-standalone/releases/${ACD_PBS_TAG:+tags/$ACD_PBS_TAG}"
[ -n "${ACD_PBS_TAG:-}" ] || api="${api}latest"
auth=()
[ -z "${GITHUB_TOKEN:-}" ] || auth=(-H "Authorization: Bearer $GITHUB_TOKEN")
curl -fsSL "${auth[@]}" -H "Accept: application/vnd.github+json" "$api" -o "$WORK/release.json"
url="$(python3 -I - "$WORK/release.json" "$PY_MINOR" "$ARCH" <<'PY'
import json, re, sys
rel = json.load(open(sys.argv[1]))
pat = re.compile(r"^cpython-%s\.\d+\+\d+-%s-apple-darwin-install_only\.tar\.gz$" % (re.escape(sys.argv[2]), sys.argv[3]))
hits = sorted(a["browser_download_url"] for a in rel["assets"] if pat.match(a["name"]))
if not hits:
    sys.exit("no matching python-build-standalone asset")
print(hits[-1])
PY
)"
echo "Python runtime: $url"
curl -fsSL "$url" -o "$WORK/python.tar.gz"
tar -xzf "$WORK/python.tar.gz" -C "$WORK"   # extracts to ./python

rm -rf "$DEST/runtime" "$DEST/engine"
mv "$WORK/python" "$DEST/runtime"
PY="$DEST/runtime/bin/python3"

# Requirements go into the bundle's own site-packages.
"$PY" -m pip install --disable-pip-version-check --no-warn-script-location --only-binary=:all: \
  -r "$ROOT/python/requirements.txt"

# Ship the engine package itself.
mkdir -p "$DEST/engine"
cp -R "$ROOT/python/acd_mdo" "$DEST/engine/"

# Smoke test: the bundled interpreter must import the engine and OpenMDAO.
PYTHONPATH="$DEST/engine" "$PY" -m acd_mdo --version

# Tidy: console-script launchers carry the build machine's path in their shebang, and pip, caches
# and test suites only add size. The interpreter, and the pip module, stay.
find "$DEST/runtime/bin" -type f ! -name 'python*' ! -name 'pip*' -delete 2>/dev/null || true
find "$DEST/runtime/bin" -type f -name 'pip*' -delete 2>/dev/null || true
# Dangling symlinks (to the launchers just removed) would make codesign reject the bundle.
find "$DEST" -type l ! -exec test -e {} \; -print -delete
find "$DEST" -type d -name __pycache__ -prune -exec rm -rf {} +
find "$DEST" -type f -name '*.whl' -delete
PYTHONPATH="$DEST/engine" "$PY" -m acd_mdo --version >/dev/null
echo "Bundled runtime and engine in $DEST"
