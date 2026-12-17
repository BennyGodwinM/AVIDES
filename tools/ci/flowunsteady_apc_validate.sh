#!/usr/bin/env bash
# Turns an AVIDES-generated FLOWUnsteady case into the isolated APC Thin-Electric 10x7 run of
# McCrink and Gregory at J = 0.40, 9200 rpm (the setup of FLOWUnsteady's examples/propeller):
# no wing, the first rotor alone, R = 0.127 m, 2 blades, 4 revolutions at 36 steps each.
set -euo pipefail
f="$1"
sed -i \
  -e 's|^add_wing        = true|add_wing        = false|' \
  -e 's|^R  *= .*|R               = 0.127   # (m) APC 10x7|' \
  -e 's|^B  *= .*|B               = 2|' \
  -e 's|^blade_file  *= .*|blade_file      = "apc10x7_blade.csv"|' \
  -e 's|^pitch  *= .*|pitch           = 0.0|' \
  -e 's|^rho  *= .*|rho             = 1.225|' \
  -e 's|^mu  *= .*|mu              = 1.81e-5|' \
  -e 's|^speedofsound  *= .*|speedofsound    = 342.35|' \
  -e 's|^RPM  *= .*|RPM             = 9200.0|' \
  -e 's|^magVvehicle  *= .*|magVvehicle     = 0.4*9200/60*2*0.127   # J = 0.40|' \
  -e 's|^n_wing = 50; r_wing = 2.0; n_rotor = 15; r_rotor = 1/10|n_wing = 20; r_wing = 2.0; n_rotor = 20; r_rotor = 1/5|' \
  -e 's|^nrevs = 15; nsteps_per_rev = 36; p_per_step = 4|nrevs = 4; nsteps_per_rev = 36; p_per_step = 2|' \
  -e 's|^sigma_rotor_surf= R/50|sigma_rotor_surf= R/40|' \
  -e 's|^vlm_rlx  *= 0.5|vlm_rlx         = 0.7|' \
  -e 's|airfoilpolar="@@FILL@@"|airfoilpolar="xf-rae101-il-1000000.csv"|' \
  "$f"
if grep -v '^#' "$f" | grep -n '@@FILL@@'; then echo "unfilled markers remain" >&2; exit 1; fi
grep -n -E '^(add_wing|R |B |blade_file|pitch|RPM|magVvehicle|nrevs|vlm_rlx)' "$f"
