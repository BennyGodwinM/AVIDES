#!/usr/bin/env bash
# Fills the @@FILL@@ markers of an AVIDES-generated FLOWUnsteady case with the rotor database's
# APC 10x7 blade and the blownwing example's wing polar, and shrinks the solver settings so the
# case runs in minutes on a CI runner. Used by .github/workflows/flowunsteady-smoke.yml only:
# the values are the FLOWUnsteady examples' own, not a design choice.
set -euo pipefail
f="$1"
sed -i \
  -e 's|^blade_file      = "@@FILL@@"|blade_file      = "apc10x7_blade.csv"|' \
  -e 's|^pitch           = "@@FILL@@"|pitch           = 5.0|' \
  -e 's|airfoilpolar="@@FILL@@"|airfoilpolar="xf-rae101-il-1000000.csv"|' \
  -e 's|^n_wing = 50; r_wing = 2.0; n_rotor = 15; r_rotor = 1/10|n_wing = 20; r_wing = 2.0; n_rotor = 8; r_rotor = 1/10|' \
  -e 's|^nrevs = 15; nsteps_per_rev = 36; p_per_step = 4|nrevs = 2; nsteps_per_rev = 24; p_per_step = 2|' \
  -e 's|^t_transition = 10.0 .*|t_transition = 0.3|' \
  -e 's|^nrevs = ceil(Int, t_transition\*RPM/60); nsteps_per_rev = 36; p_per_step = 4|nrevs = ceil(Int, t_transition*RPM/60); nsteps_per_rev = 12; p_per_step = 2|' \
  "$f"
if grep -v '^#' "$f" | grep -n '@@FILL@@'; then echo "unfilled markers remain" >&2; exit 1; fi
