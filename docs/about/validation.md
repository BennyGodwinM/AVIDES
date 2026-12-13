# Validation

AVIDES checks its numbers three ways. The checks run in CI on every change.

## 1. Textbook worked examples

`crates/acd-validation/tests/` reproduces published numerical examples, with the book's intermediate values
asserted, not only the final answer:

| Source | Cases |
|---|---|
| Mattingly, Aircraft Engine Design | Constraint analysis for the advanced attack fighter (Ch. 2), takeoff Cases 5 and 6 |
| Raymer | Ch. 3 sizing Boxes 3.1 to 3.3 |
| Nicolai and Carichner | Examples 5.1, 6.5, 6.6 |
| Roskam Part I and Part V | Ch. 2 Examples 1 to 3, Ch. 3 stall, landing and top speed; Class II weight examples |
| Sadraey | Example 4.4 stall |
| Torenbeek | Ch. 9 relations |

Tolerances are 0.5 to 1.5 percent because the books round intermediate values (for example ISA ratios).
Run them with `cargo test -p acd-validation`; each failure prints the book value, the computed value and the residual.

## 2. Two engines, one answer

The Rust engine and the Python/OpenMDAO engine implement the same physics. Golden files in
`python/tests/data/golden/` hold the Rust solution of every example project (and several under each method);
`python/tests/test_parity.py` requires the Python engine to match them, and the CI job `engine` regenerates the
fixtures from the checkout and fails on drift.

Source of truth for each method:

| Area | Source of truth | Mirrored in |
|---|---|---|
| Constraint equations, lapse, takeoff and landing | Rust (`acd-core`) | `python/acd_mdo/physics.py` |
| Weight closure and statistical weights | Rust | `physics.py` (gradients by complex step) |
| Mission segments | Rust | `physics.py` |
| Geometry design variables (aspect ratio, sweep, thickness) | Python only | not in Rust |
| Optimizer (SLSQP, trust-constr, pyOptSparse) | Python/OpenMDAO | native Rust optimizer (`acd-opt`) cross-checked |
| Reports, OML, uncertainty, compliance | Rust | not in Python |

Rule: change the Rust physics, mirror it in Python, run `python python/tools/update_golden.py`, commit the fixtures.

## 3. Robustness

Property tests cover unit conversion; the project parser is fuzzed with random and mutated files and must return
an error rather than panic; every example runs through the CLI to every report format (`acd-cli` e2e tests);
`acd-bench` guards the solve time.

## Known gaps

- Real-aircraft comparison covers statistical empty weight only (below). Mission range and takeoff comparisons against published aircraft are still to add.
- Component weights for unconventional layouts are placeholders.
- External-tool results are verified for AVL and XFOIL only; see [tools status](tools-status.md).

## Infeasible projects

When no design point exists, the result notes start with "No feasible design" and name the unreachable
constraint, a wing-loading ceiling that lies below the feasible range, or a weight closure that cannot carry the
mission, each with a suggested relaxation (`acd_core::infeasible`).

## Real aircraft: empty weight

`crates/acd-validation/tests/real_aircraft.rs` compares the statistical empty-weight models with rounded published
figures (maximum takeoff weight and typical empty or operating empty weight). The figures are approximate, and the
regressions are fits over many historical aircraft, so the residuals are the expected scatter of the method, not
code errors. The test pins a band for each so a code change that moves a prediction is caught.

| Aircraft | MTOW (kg) | Empty (kg) | Raymer (kg) | Residual | Roskam (kg) | Residual |
|---|---|---|---|---|---|---|
| Cessna 172S (GA single piston) | 1157 | 757 | 666 | -12.0% | 800 | +5.6% |
| Boeing 737-800 (jet transport) | 79016 | 41413 | 38960 | -5.9% | 42088 | +1.6% |
| Northrop T-38A (jet trainer) | 5485 | 3270 | 3409 | +4.2% | 3612 | +10.5% |
| General Dynamics F-16C (jet fighter) | 19187 | 8573 | 11233 | +31.0% | 9735 | +13.6% |

Reading: the transport and trainer fall within about 10 percent; the Raymer fighter row overpredicts a modern
lightweight fighter by about 30 percent, which is why the app lets you calibrate the weight model to your class.
