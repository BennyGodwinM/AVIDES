# Static stability

Add a `[stability]` table (see [project file](../reference/project-file.md)) and the report gains a design-level static stability section. Nothing here is a time simulation, and it never feeds the sizing.

## What is computed

1. **Tail sizing** by the volume coefficient method: S_h = c_HT c S / l_h and S_v = c_VT b S / l_v, with the class typical values of Raymer Table 6.4 unless you give your own.
2. **Neutral point** by Raymer Eq. 16.9 without propeller or inlet terms: wing and tail lift slopes (Helmbold form, Raymer Eq. 12.6), downwash gradient 2 CLa/(pi AR), tail efficiency, and a Munk fuselage term that moves the neutral point forward.
3. **Static margin** (x_np - x_cg)/MAC, Cm_alpha = -CLa_total x margin, and the aft CG limit that keeps the class minimum margin (at least 5 %).
4. **Cn_beta** from the fin (eta CLa_v S_v l_v / S b) and the fuselage (Nelson Ch. 3), and **Cl_beta** from dihedral by strip theory.

## Checks

Each value is compared with a textbook range: tail volumes within 30 % of the class value (Raymer), static margin (Raymer Ch. 16: transports 5 to 10 %, general aviation up to about 19 %, relaxed-stability fighters 0 to -15 % with a flight control system), Cn_beta above zero (MIL-HDBK-1797, FAR 23/25; Nicolai: 0.08 to 0.17 per rad for transports) and Cl_beta and Cm_alpha in the ranges of Nicolai's example aircraft. A value outside its range is flagged; a negative margin, Cn_beta <= 0 or Cl_beta >= 0 is a failure. The ranges are guidance, not a compliance finding.

## Checking with AVL

`acd tools run avl` builds the same wing and tails (the `[tools.inputs]` tail keys match) and returns the vortex-lattice neutral point, static margin and derivatives. For a clean wing-plus-tails geometry the design-level neutral point and AVL agree within a few percent of the MAC (the test suite checks 0.568 against 0.571). AVL has no fuselage in this model, so compare with the fuselage term off.

## Limits

Power-off, rigid, subsonic. Propeller and inlet forces (Raymer: about 2 % of margin per MAC of propeller ahead of the CG), flaps and ground effect are not included; leave margin for them. The Cl_beta estimate has the dihedral term only (no sweep, wing height or fuselage interference): prefer AVL for it.
