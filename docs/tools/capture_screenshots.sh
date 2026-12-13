#!/usr/bin/env bash
# Capture user-guide screenshots from the real desktop app (acd-ui) and the HTML reports.
#
# Runs the release build under a virtual X server, drives it with xdotool, and writes PNGs to
# docs/_static/screenshots/. Linux only (the screenshots look the same as on Windows because
# egui draws its own widgets).
#
#   sudo apt-get install xvfb xdotool imagemagick libxkbcommon-x11-0 libgl1-mesa-dri
#   cargo build --release -p acd -p acd-ui -p acd-mdo
#   bash docs/tools/capture_screenshots.sh
#
# Re-run it whenever the UI changes; the guide pages reference the files by name.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BIN="$ROOT/target/release"
OUT="$ROOT/docs/_static/screenshots"
TMP="$(mktemp -d)"
mkdir -p "$OUT"
export DISPLAY="${ACD_SHOT_DISPLAY:-:97}"
export LIBGL_ALWAYS_SOFTWARE=1
export ACD_MDO_ENGINE="${ACD_MDO_ENGINE:-$ROOT/python}"
W=1400; H=1020          # virtual screen; the app window is 1360x1000 at the top left
CW=1360; CH=1000        # crop size
export ACD_UI_SIZE="${CW}x${CH}"
export ACD_THEME="${ACD_THEME:-dark}"
# A throw-away config folder so the first-run tour does not cover the window and the
# user's own presets never leak into the pictures.
export XDG_CONFIG_HOME="$TMP/config"
mkdir -p "$XDG_CONFIG_HOME/acd"
echo 1 > "$XDG_CONFIG_HOME/acd/tour_done"

Xvfb "$DISPLAY" -screen 0 "${W}x${H}x24" >/dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2>/dev/null || true; rm -rf "$TMP"' EXIT
sleep 1

grab() { import -window root -crop "${CW}x${CH}+0+0" +repage "$OUT/$1.png"; echo "  $1.png"; }
shot() { # shot <name> [settle seconds]: park the mouse off the plot, let egui settle, grab the window
  xdotool mousemove 5 1015
  sleep "${2:-1.5}"
  grab "$1"
}
start_ui() { # start_ui [tab]
  "$BIN/acd-ui" ${1:-} >/dev/null 2>&1 &
  UI=$!
  sleep 5
  xdotool windowfocus --sync "$(xdotool search --name 'Aircraft Constraint Designer' | head -1)" || true
}
click() { xdotool mousemove "$1" "$2"; sleep 0.3; xdotool mousedown 1; sleep 0.2; xdotool mouseup 1; sleep 0.6; }
drag_x() { # drag_x <x0> <y> <x1>: drag a slider in small steps so egui sees the motion
  xdotool mousemove "$1" "$2"; sleep 0.3; xdotool mousedown 1
  local step=$(( ($3 - $1) / 8 )) x=$1
  for _ in 1 2 3 4 5 6 7 8; do x=$((x + step)); sleep 0.1; xdotool mousemove "$x" "$2"; done
  sleep 0.2; xdotool mouseup 1; sleep 1
}
stop_ui() { kill $UI 2>/dev/null || true; wait $UI 2>/dev/null || true; }
load_project() { # load_project <path>: type the path into the Load box and press Load
  click 100 189
  xdotool key ctrl+a
  xdotool type --delay 30 "$1"
  sleep 0.5
  click 213 189
  sleep 2
}

echo "Desktop app:"
for t in overview editor diagram surface buildup pareto mdo requirements tools report; do
  start_ui $t; shot "ui-$t"; stop_ui
done

# Units switched to SI.
start_ui diagram
click 155 321
click 120 345     # "SI" entry of the drop-down
shot ui-diagram-si
stop_ui

# Live slider: drag CLmax takeoff to the right and watch the takeoff line move.
start_ui diagram
drag_x 107 808 150
shot ui-diagram-clmax-to
stop_ui

# Drop-downs.
start_ui diagram; click 155 372; sleep 1; grab ui-objective-menu; stop_ui
start_ui diagram; click 155 556; sleep 1; grab ui-layout-menu; stop_ui
start_ui diagram; click 155 240; sleep 1; grab ui-class-menu; stop_ui

# Methods overlaid: tick Torenbeek and Loftin / Scholz.
start_ui diagram
click 113 475
click 30 505
shot ui-methods-overlay
stop_ui

# In-app guide window and the first-run tour.
ACD_UI_GUIDE=constraint.takeoff_roll start_ui diagram; shot ui-guide-window; stop_ui
ACD_UI_GUIDE=tour start_ui overview; shot ui-tour; stop_ui

# Light theme.
ACD_THEME=light start_ui overview; shot ui-overview-light; stop_ui

# OpenMDAO tab: run the optimizer (needs python + openmdao).
start_ui mdo
click 385 642
sleep 15
shot ui-mdo-run 1
stop_ui

# Trade study: run the sweep.
start_ui pareto
click 380 172
sleep 3
shot ui-pareto-run
stop_ui

# Tactical airlifter and turboprop trainer, loaded through the Load box.
for tab in overview diagram surface buildup; do
  start_ui $tab
  load_project "$ROOT/examples/tactical_airlifter.toml"
  shot "ui-${tab}-airlifter"
  stop_ui
done
start_ui diagram
load_project "$ROOT/examples/turboprop_trainer.toml"
shot ui-diagram-trainer
stop_ui

# 3D surface rotated by dragging.
start_ui surface
xdotool mousemove 800 500; sleep 0.3; xdotool mousedown 1
for p in "830 495" "870 488" "910 480" "950 472" "990 465"; do sleep 0.1; xdotool mousemove $p; done
sleep 0.2; xdotool mouseup 1
shot ui-surface-rotated
stop_ui

echo "PDF reports (rendered with pdftoppm):"
"$BIN/acd" run "$ROOT/examples/fighter.toml" --format pdf --out "$TMP/pdf" >/dev/null
pdftoppm -r 70 -png -f 1 -l 1 "$TMP/pdf/design_summary.pdf" "$OUT/report-pdf-summary"
pdftoppm -r 70 -png -f 2 -l 2 "$TMP/pdf/design_buildup.pdf" "$OUT/report-pdf-buildup"

echo "Reports (rendered with Playwright/Chromium):"
"$BIN/acd" run "$ROOT/examples/fighter.toml" --out "$TMP/fighter" >/dev/null
"$BIN/acd-mdo" run "$ROOT/examples/turboprop_trainer.toml" --out "$TMP/trainer" >/dev/null
node "$ROOT/docs/tools/shoot_reports.js" "$TMP/fighter/report.html" "$OUT/report-fighter" \
                                        "$TMP/trainer/mdo_report.html" "$OUT/mdo-report-trainer"
