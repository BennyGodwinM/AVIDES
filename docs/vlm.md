# Vortex-lattice screening

`acd vlm` is a native (pure Rust) vortex-lattice solver for the lifting surfaces of a design: a wing and an optional horizontal tail. It gives lift slope, induced drag, span efficiency, the neutral point and the static margin without an external program. For detail (fuselage, control surfaces, sideslip derivatives) use AVL, see [Analysis tools](analysis-tools.md).

```console
$ acd vlm --span 10 --root-chord 1.2 --taper 0.6 --sweep-le 5 --tail-span 3.5 --tail-x 4.5 --xcg 0.5
```

## Method

Horseshoe vortices with the bound vortex at the quarter chord and the control point at the three-quarter chord, trailing legs parallel to the free stream (Katz and Plotkin, *Low-Speed Aerodynamics*, 2nd ed., Sec. 12.4). Lift and moments use the Kutta-Joukowski force on each bound segment. Induced drag is taken in the Trefftz plane (Katz and Plotkin Sec. 12.5; Drela, *Flight Vehicle Aerodynamics*, Sec. 6.5). The neutral point follows from the central difference of $C_m$ and $C_L$ in angle of attack: $x_{np} = x_{cg} - \bar c\,C_{m_\alpha}/C_{L_\alpha}$.

The code is written from these textbook references. The Zephyr VLM project (GPL-3.0) was reviewed for ideas only, and none of its code is used.

## Checks

The test suite (`crates/acd-vlm/tests/analytic.rs`) compares with closed forms (Anderson, *Fundamentals of Aerodynamics*, Sec. 5.3): for an elliptic wing of aspect ratio 8, $C_{D_i} = C_L^2/(\pi AR)$ and $C_{L_\alpha} = 2\pi/(1 + 2/AR)$, both within 4 %. The neutral point of an unswept rectangular wing falls at the quarter chord within 0.02 chord, and a tail behind the CG gives a positive static margin. For a rectangular wing of aspect ratio 10 the solver gives $e = 0.98$ and $C_{L_\alpha} = 4.97$ per radian.

## Sideslip derivatives and the fin

`--fin-height` adds a vertical fin. `acd vlm` then prints $C_{Y_\beta}$, $C_{l_\beta}$ and $C_{n_\beta}$ per radian from central differences at $\pm 2°$ sideslip. They are the lifting-surface contribution only: no fuselage, no wing-body interference, no sidewash correction. Tests check that an isolated fin's $C_{Y_\beta} S$ matches the Helmbold lift slope times fin area within 10 % (Raymer Eq. 12.6), and that dihedral and sweep make $C_{l_\beta}$ more negative and a fin behind the CG makes $C_{n_\beta}$ positive.

## Limits

Flat panels (no camber), incompressible, no fuselage, no viscous drag, no stall. The Trefftz drag is evaluated in the y-z plane, so keep angles moderate. Induced drag between two surfaces uses the exact flux of the other surface's trailing vortices through each strip, which keeps the wing-plus-tail drag within about 5 % across grids (lift, moment and neutral point vary less than 1 %). Span efficiency of a single wing may read up to about 2 % above the ideal.
