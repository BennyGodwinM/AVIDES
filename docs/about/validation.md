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

- The empty-weight comparison below covers statistical empty weight only. End-to-end redesigns of real aircraft from their requirements are in [benchmarks](benchmarks.md); range and takeoff-roll comparisons are still to add.
- Component weights for unconventional layouts are placeholders.
- External-tool results are verified for AVL and XFOIL only; see [tools status](tools-status.md).

## Infeasible projects

When no design point exists, the result notes start with "No feasible design" and name the unreachable
constraint, a wing-loading ceiling that lies below the feasible range, or a weight closure that cannot carry the
mission, each with a suggested relaxation (`acd_core::infeasible`).

## Real aircraft: empty weight

`crates/acd-validation/tests/real_aircraft.rs` compares the statistical empty-weight models with the published
weight data in Roskam, *Airplane Design Part I*, Chapter 2 (Tables 2.4, 2.9, 2.10 and 2.11; transports use typical
airline operating weight empty). The test pins a band for each residual so a code change that moves a prediction is
caught.

Independence: Roskam's regression (Table 2.15) was fitted to these same tables, so its residuals show how well
the regression follows its own data. Raymer's Table 3.1 comes from a different data set, so the Raymer column is
the external check. Types with no matching Roskam class in the app are compared with Raymer only.

| Aircraft | Source | MTOW (lb) | Empty (lb) | Raymer (lb) | Residual | Roskam (lb) | Residual |
|---|---|---|---|---|---|---|---|
| Cessna Skyhawk II | Roskam Part I Table 2.4 | 2400 | 1427 | 1397 | -2.1% | n/a | n/a |
| Cessna Skylane RG | Roskam Part I Table 2.4 | 3100 | 1757 | 1724 | -1.9% | n/a | n/a |
| Boeing 737-300 | Roskam Part I Table 2.9 | 124500 | 69930 | 62637 | -10.4% | 67142 | -4.0% |
| BAe Hawk Mk 1 | Roskam Part I Table 2.10 | 11100 | 8040 | 6957 | -13.5% | n/a | n/a |
| General Dynamics F-16A (clean) | Roskam Part I Table 2.11 | 23810 | 15586 | 15021 | -3.6% | 15557 | -0.2% |
| General Dynamics F-16A (external load) | Roskam Part I Table 2.11 | 35400 | 15586 | 21210 | +36.1% | 17795 | +14.2% |

Reading: general aviation, the clean fighter and the transport land within about 10 percent. The external-load
fighter row overpredicts because the statistical fraction assumes empty weight grows with takeoff weight, while
external stores add weight without adding structure; size fighters on the clean takeoff weight or calibrate the model.
