#!/usr/bin/env bash
# End-to-end test of the GUI half of the updater on Linux (Xvfb + software GL), against a fake local
# release feed. The Windows installer step itself is tested by update-e2e.ps1; here the app must
#   1. find the fake release, download it, verify its SHA-256 and reach "applying" (Linux cannot
#      install, so the apply step reports that and the run is stopped), and
#   2. on a start after an update, show the what's-new card for the version recorded in its
#      settings, once, and not again.
# Usage: tools/ci/update-e2e-gui.sh [path/to/acd-ui]
set -euo pipefail
ui="${1:-target/debug/acd-ui}"
w="$(mktemp -d)"
trap 'kill $(jobs -p) 2>/dev/null || true' EXIT
mkdir -p "$w/feed" "$w/cfg/acd"
name=acd-v9.9.9-windows-x64.zip
head -c 300000 /dev/urandom > "$w/feed/$name"
echo "$(sha256sum "$w/feed/$name" | cut -d' ' -f1)  $name" > "$w/feed/SHA256SUMS.txt"
python3 - "$w/feed" <<'PY'
import json, os, sys
d = sys.argv[1]
base = "http://127.0.0.1:8777"
name = "acd-v9.9.9-windows-x64.zip"
rel = [{"tag_name": "v9.9.9", "draft": False, "prerelease": False, "published_at": "2027-01-01T00:00:00Z",
        "html_url": base + "/notes",
        "body": "v9.9.9 is the GUI update test release.\n\n### Added\n- A fake feature.\n\n### Fixed\n- A fake fix.\n",
        "assets": [{"name": name, "browser_download_url": f"{base}/{name}", "size": os.path.getsize(f"{d}/{name}")},
                   {"name": "SHA256SUMS.txt", "browser_download_url": f"{base}/SHA256SUMS.txt", "size": 100}]}]
json.dump(rel, open(f"{d}/releases", "w"))
PY
python3 -m http.server 8777 --bind 127.0.0.1 --directory "$w/feed" >/dev/null 2>&1 &
for _ in $(seq 1 20); do curl -fs http://127.0.0.1:8777/releases >/dev/null && break; sleep 0.5; done
export XDG_CONFIG_HOME="$w/cfg" ACD_UPDATE_FEED=http://127.0.0.1:8777 ACD_UPDATE_AUTO=1 LIBGL_ALWAYS_SOFTWARE=1

run_ui() { xvfb-run -a -s "-screen 0 1280x800x24" "$ui" >"$w/ui.out" 2>&1 & echo $!; }
wait_for() { # file pattern seconds
  for _ in $(seq 1 "$3"); do grep -q "$2" "$1" 2>/dev/null && return 0; sleep 1; done
  echo "timed out waiting for '$2' in $1"; cat "$1" 2>/dev/null; echo "--- ui output"; cat "$w/ui.out"; return 1
}

echo "== 1: find, download, verify, apply =="
export ACD_UPDATE_LOG="$w/one.log"
pid=$(run_ui)
wait_for "$w/one.log" "applying" 90
kill "$pid" 2>/dev/null || true; pkill -x acd-ui 2>/dev/null || true
for e in "started" "found v9.9.9" "verified" "applying"; do
  grep -q "$e" "$w/one.log" || { echo "missing event: $e"; cat "$w/one.log"; exit 1; }
done
grep -q '"tag": "v9.9.9"' "$w/cfg/acd/update.json" || { echo "what's-new notes were not saved for the restart"; cat "$w/cfg/acd/update.json"; exit 1; }
cat "$w/one.log"

echo "== 2: what's new after the update =="
# The app that was installed (here: pretend the update to a version at or below this one happened).
cat > "$w/cfg/acd/update.json" <<'JSON'
{"check_on_startup": false, "skipped": null,
 "whats_new": {"tag": "v0.0.1", "body": "It got better.\n\n### Added\n- Something new.\n\n### Fixed\n- Something fixed.\n"}}
JSON
export ACD_UPDATE_LOG="$w/two.log"
pid=$(run_ui)
wait_for "$w/two.log" "whats_new v0.0.1" 60
for _ in $(seq 1 20); do kill -0 "$pid" 2>/dev/null || break; sleep 1; done
if kill -0 "$pid" 2>/dev/null; then echo "app did not close after the what's-new card"; exit 1; fi
if grep -q '"whats_new": {' "$w/cfg/acd/update.json"; then echo "what's-new was not cleared"; cat "$w/cfg/acd/update.json"; exit 1; fi
echo "== 3: the card does not show again =="
export ACD_UPDATE_LOG="$w/three.log"
pid=$(run_ui)
sleep 12
kill "$pid" 2>/dev/null || true; pkill -x acd-ui 2>/dev/null || true
if grep -q "whats_new" "$w/three.log"; then echo "what's-new shown twice"; exit 1; fi
grep -q "started" "$w/three.log" || { echo "app did not start"; cat "$w/ui.out"; exit 1; }
echo "GUI update end-to-end: all scenarios passed"
