# Static stability

Add a `[stability]` table (see [project file](../reference/project-file.md)) and the report gains a design-level static stability section. Nothing here is a time simulation, and it never feeds the sizing.

## What is computed

1. **Tail sizing** by the volume coefficient method: S_h = c_HT c S / l_h and S_v = c_VT b S / l_v, with the class typical values of Raymer Table 6.4 unless you give your own.
2. **Neutral point** by Raymer Eq. 16.9 without propeller or inlet terms: wing and tail lift slopes (Helmbold form, Raymer Eq. 12.6), downwash gradient 2 CLa/(pi AR), tail efficiency, and a Munk fuselage term that moves the neutral point forward.
3. **Static margin** (x_np - x_cg)/MAC, Cm_alpha = -CLa_total x margin, and the aft CG limit that keeps the class minimum margin (at least 5 %).
4. **Cn_beta** from the fin (eta CLa_v S_v l_v / S b) and the fuselage (Nelson Ch. 3), and **Cl_beta** from dihedral by strip theory.

## Control surface sizing

Static, design-level sizing of the aileron, elevator and rudder (no flight simulation, no trim solution; Raymer Sec. 6.6 says final sizing needs dynamic analysis).

1. **Chord ratios.** The elevator and rudder take Raymer Table 6.5 for the class (for example GA single 0.45 and 0.40, jet transport 0.25 and 0.32, fighter 0.30 and 0.30); classes the table lacks map to the nearest one. The aileron takes 0.20 (0.25 for twins; Raymer 15 to 25 %, Roskam Part II Table 8.3b 0.22 to 0.30). Give `aileron_chord_ratio`, `elevator_chord_ratio` or `rudder_chord_ratio` to override.
2. **Areas.** Constant percent chord over the span, so the area is the chord ratio times the planform area between the span stations: aileron from `aileron_span_inner` to `aileron_span_outer` of the semispan (Raymer: about 50 to 90 %), elevator and rudder from the fuselage side to `tail_control_span` of the tail span (Raymer: about 90 %), with `tail_taper`.
3. **Aileron roll power.** Strip integral `Cl_da = 2 CLa tau cr / (S b) * int (1 - (1 - taper) 2 y/b) y dy` over the aileron span, with the thin-airfoil flap effectiveness tau reduced by 0.8 for viscous losses (the 0.8 is a placeholder, not a book value), and roll damping `Cl_p = -CLa (1 + 3 taper) / (12 (1 + taper))`.
4. **Helix angle** `p b / 2V = Cl_da delta_a / |Cl_p|` (steady roll, Raymer Eq. 16.63 and 16.64) at `aileron_deflection_deg`, checked against 0.07 (0.09 for fighters, NACA 715 via Raymer Sec. 16.6.2). The military roll-time requirements (Raymer Table 16.2) and the requirements library are not wired to this check yet; the number is reported only.
5. **Rudder for crosswind.** The deflection that balances `Cn_beta` at the 11.5 degree sideslip of a crosswind of 20 % of takeoff speed (Raymer Sec. 16.5), against the 20 degree limit given there.

The aileron span is also compared with the historical band of Raymer Fig. 6.3 (aileron span ratio against chord ratio; the band is read off the figure, accurate to about 0.02). Elevator and rudder chord ratios are compared with the 25 to 50 % of Raymer Sec. 6.6. 6. **Engine-out rudder** (optional). Give `engine_out_thrust_n`, `engine_out_arm_m` and `engine_out_speed_ms` (Raymer: 1.1 times the stall speed) and the report adds the rudder deflection that holds zero sideslip with one engine failed, `delta_r = (T (1 + D_wm/T) y_e) / (q S b Cn_dr)`, against the 20 degree limit of Raymer Sec. 16.5 (Eq. 16.35 and 16.38 at zero sideslip). `engine_out_type` (`fixed_pitch_prop`, `variable_pitch_prop` default, `jet_low_bypass`, `jet_high_bypass`) adds the windmilling or stopped drag moment as 0.25, 0.10, 0.15 or 0.25 of the thrust moment (Roskam Part II Sec. 11.3, Eq. 11.13 to 11.16). Roskam allows 25 degrees of rudder and 1.2 times the stall speed for the check; Raymer 20 degrees and 1.1, which is what the check uses. Sea-level density is used and propwash is ignored.

Sweep, adverse yaw, aileron reversal and rotation elevator sizing are not included.

## Checks

Each value is compared with a textbook range: tail volumes within 30 % of the class value (Raymer), static margin (Raymer Ch. 16: transports 5 to 10 %, general aviation up to about 19 %, relaxed-stability fighters 0 to -15 % with a flight control system), Cn_beta above zero (MIL-HDBK-1797, FAR 23/25; Nicolai: 0.08 to 0.17 per rad for transports) and Cl_beta and Cm_alpha in the ranges of Nicolai's example aircraft. A value outside its range is flagged; a negative margin, Cn_beta <= 0 or Cl_beta >= 0 is a failure. The ranges are guidance, not a compliance finding.

## Checking with AVL

`acd tools run avl` builds the same wing and tails (the `[tools.inputs]` tail keys match) and returns the vortex-lattice neutral point, static margin and derivatives. For a clean wing-plus-tails geometry the design-level neutral point and AVL agree within a few percent of the MAC (the test suite checks 0.568 against 0.571). AVL has no fuselage in this model, so compare with the fuselage term off.

## Limits

Power-off, rigid, subsonic. Propeller and inlet forces (Raymer: about 2 % of margin per MAC of propeller ahead of the CG), flaps and ground effect are not included; leave margin for them. The Cl_beta estimate has the dihedral term only (no sweep, wing height or fuselage interference): prefer AVL for it.

## Vortex-lattice cross-check

When a `[stability]` section is present, the report also runs the native vortex-lattice solver ([Vortex-lattice screening](../vlm.md)) on the same wing, horizontal tail and fin. The tail and fin are sized from the volume coefficients as above, with the tail quarter chord at the tail arm behind the wing quarter-MAC. The Stability card (Diagram tab) and every report format show the VLM neutral point next to the handbook one without its fuselage term, the VLM static margin at your CG, $C_{L_\alpha}$, $C_{m_\alpha}$, $C_{n_\beta}$ of the fin, $C_{l_\beta}$ and $C_{Y_\beta}$.

Read the two columns as a check, not a replacement. The lattice has no fuselage, so the Munk destabilising term and wing-body interference are missing from the VLM numbers. The VLM fin also sees the horizontal tail as an end plate, so its $C_{n_\beta}$ runs higher than the handbook value (about 50 % for a large tail on a small fin). For the example fighter, `examples/aero_buildup_fighter.toml`, the lifting-surface neutral point is 47.6 % MAC (VLM) against 39.8 % (handbook).

### Why the two neutral points differ

On the example fighter the lifting-surface neutral point is 47.6 % MAC from the lattice and 39.8 % from the handbook. Most of the 7.8 points comes from one input. The handbook takes the wing aerodynamic centre at 25 % MAC (`wing_ac_mac`), which Raymer Sec. 16.4 gives for high-aspect-ratio wings and says moves aft with sweep, low aspect ratio and Mach number (Fig. 16.5, Eq. 16.12). The lattice puts the isolated wing (aspect ratio 3.2, 40 degrees quarter-chord sweep, taper 0.25) at 31.4 % MAC, and the wing carries about 85 % of the lift slope, which accounts for about 5.5 points. The rest is the tail: the lattice sees the real downwash and tail position, the handbook a $2C_{L\alpha}/(\pi AR)$ estimate, and the handbook also uses compressible lift slopes (Mach 0.85) while the lattice is incompressible.

Set `wing_ac_from_vlm = true` to feed the lattice wing centre into the handbook estimate. On the fighter the handbook then moves to 45.5 % MAC (with the fuselage term out) against 47.6 % from the lattice, and the report neutral point to 44.3 % MAC. The VLM wing aerodynamic centre is always shown in the cross-check rows, so you can see how far the 25 % default is from it.
