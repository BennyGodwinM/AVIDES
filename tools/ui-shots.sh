#!/usr/bin/env bash
# Headless screenshots of every UI tab: tools/ui-shots.sh <outdir> [WxH]
# Needs xvfb and libxkbcommon-x11; build first with `cargo build --release -p acd-ui`.
set -euo pipefail
out=${1:?outdir}; size=${2:-1440x900}
cfg=$(mktemp -d); export XDG_CONFIG_HOME=$cfg
mkdir -p "$cfg/acd"; echo 1 > "$cfg/acd/tour_done"
[ -n "${ACD_ACCESS:-}" ] && printf "%b" "$ACD_ACCESS" > "$cfg/acd/access.txt"
export ACD_UI_SHEET="${ACD_UI_SHEET:-}"; [ -z "$ACD_UI_SHEET" ] && unset ACD_UI_SHEET
export LIBGL_ALWAYS_SOFTWARE=1 ACD_UI_SIZE=$size ACD_UI_SHOT=$out
xvfb-run -a -s "-screen 0 1920x1200x24" timeout 180 "$(dirname "$0")/../target/release/acd-ui"
