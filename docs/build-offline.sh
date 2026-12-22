#!/usr/bin/env bash
# Build the offline copy of the user guide that ships with the app (the app's Help opens it).
#   bash docs/build-offline.sh OUTPUT_DIR
# Needs docs/requirements.txt installed and npm (for a local copy of MathJax, so equations
# render with no network). Videos are not part of the offline copy.
set -euo pipefail
[ $# -eq 1 ] || { echo "usage: $0 OUTPUT_DIR" >&2; exit 2; }
mkdir -p "$1"
out="$(cd "$1" && pwd)"
cd "$(dirname "$0")"
py="${PYTHON:-python3}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

"$py" -m sphinx -q -b html -j auto -d "$work/doctrees" -D mathjax_path=mathjax/tex-mml-chtml.js . "$out"

(cd "$work" && npm pack --silent mathjax@3.2.2 >/dev/null && tar -xzf mathjax-3.2.2.tgz)
rm -rf "$out/_static/mathjax"
cp -R "$work/package/es5" "$out/_static/mathjax"
cp "$work/package/LICENSE" "$out/_static/mathjax/LICENSE"
rm -rf "$out/_static/videos" "$out/_sources"
find "$out" -type f \( -name '*.mp4' -o -name '*.webm' \) -delete

test -f "$out/index.html" && test -f "$out/_static/mathjax/tex-mml-chtml.js"
# Nothing on a page may be fetched from the network. Ordinary links are fine.
if grep -rEl --include='*.html' '<(script|img|iframe|source|video)[^>]+src="(https?:)?//|<link[^>]+rel="(stylesheet|preload)"[^>]+href="(https?:)?//' "$out"; then
  echo "the pages above load something from the network" >&2
  exit 1
fi
echo "Offline guide: $out/index.html"
