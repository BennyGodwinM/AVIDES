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

## Validation dossier

`acd validate` compares AVIDES with every published value in the dossier and prints each error, then the mean
error, RMSPE and worst case per class. `acd validate --json` writes the same as JSON, with the source, page or table,
tolerance, where the tolerance comes from and whether the published value was verified against that source.
`--out FILE` writes to a file. The command exits non-zero when a case misses its tolerance without being a documented
miss, or when a documented miss starts to pass; `cargo test` applies the same gate in CI.

The textbook and aircraft-data values are in `crates/acd-validation/dossier/cases.toml`. The
[benchmarks](benchmarks.md) are added from the benchmark suite, so each published number is written once.
Per-class statistics use verified values only, and a class without any reads "not validated". The dossier does not
yet re-evaluate every textbook test; the test files it lists as CI-only are checked by `cargo test` alone.

In the app, on the desktop and the web, the **Validation** tab of the Learn stage shows the same numbers: the
statistics by class (click a class to filter), every case with its source (a link where the source is a web page),
and a **Misses only** switch.

## Method registry and range warnings

`acd_core::method_registry` lists each correlation with its citation, applicable range, what the code does outside
that range, and the tests that cover it. A range is recorded only when the source states it (ground effect
`h/b` 0.033 to 0.25 from Nicolai and Carichner p. 259-260; typical Oswald `e` 0.7 to 0.85 from Raymer p. 444) or the
code enforces it (wave drag held above Mach 1.05; rotor induced-power factor 1 to 2; the takeoff mass of the sample for each fitted empty-weight row and for the jet transport buildup). The constraint-analysis
methods carry citations but no ranges, because their sources state none. When a project's inputs fall outside a
range, the solve adds a note starting "Range warning" with the citation, so it shows in the Overview notes and the
reports.

## Known gaps

- Real-aircraft comparisons cover empty weight, jet-transport takeoff field length and propeller-airplane takeoff (below). Fighters and mission range are not covered: fighter takeoff distances and mission range inputs (cruise fuel flow, reserves, L/D) are not published in primary public sources in a form that supports a cited check, so none is claimed.
- No lapse model for older low-bypass commercial turbofans (JT8D: 737-200, DC-9, MD-80). They are excluded from the takeoff comparison.
- End-to-end redesigns of real aircraft from their requirements are in [benchmarks](benchmarks.md); they check weights only, not range or takeoff roll.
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
caught. The figures and bands are the `weight_*` cases of the dossier.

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

## Real aircraft: takeoff field length of jet transports

`crates/acd-validation/tests/civil_jet_takeoff.rs` runs the Torenbeek balanced-field relation (Eq. 9.11) for
twin-engine jet transports with high-bypass turbofans and compares it with the published takeoff distance at ISA
sea level. Source: Jenkinson, Simpkin and Rhodes, *Civil Jet Aircraft Design*, Appendix Data A (Tables 1, 2 and
5), <https://booksite.elsevier.com/9780340741528/appendices/data-a/>: maximum takeoff weight, static thrust per
engine, wing area, aspect ratio, CLmax (takeoff) and the takeoff distance. The same generic assumptions apply to
every aircraft, with no per-aircraft tuning: CD0 0.021 plus 0.020 for flaps and gear, e = 0.80, run factor 0.85,
V2 = 1.2 Vs, static thrust lapsed to V2 by the engine's high-bypass model.

| Aircraft | Source table | MTOW (kg) | T/W (SL static) | W/S (N/m²) | Published (m) | Predicted (m) | Residual |
|---|---|---|---|---|---|---|---|
| Airbus A319-100 | 1 | 64000 | 0.318 | 5128 | 1750 | 1831 | +4.6% |
| Airbus A320-200 | 1 | 73500 | 0.309 | 5889 | 2180 | 2169 | -0.5% |
| Airbus A310-300 | 1 | 150000 | 0.314 | 6717 | 2290 | 2453 | +7.1% |
| Airbus A300-600R | 1 | 170500 | 0.307 | 6431 | 2280 | 3519 | +54.3% |
| Boeing 737-300 | 2 | 56470 | 0.321 | 6083 | 1939 | 2070 | +6.7% |
| Boeing 737-400 | 2 | 62820 | 0.318 | 6767 | 2222 | 2315 | +4.2% |
| Boeing 737-500 | 2 | 52390 | 0.320 | 5643 | 1832 | 1971 | +7.6% |

Mean absolute residual 12.2 percent; without the A300-600R, 5.0 percent. The A300-600R is an outlier, possibly
because its published figure applies to a lighter weight than MTOW; that is a hypothesis, not checked. Older
low-bypass turbofan aircraft (737-200, DC-9-30, MD-80 series) are left out because the engine has no lapse model
for them. The data file has a few slips of its own (for example identical initial-service dates across the 737
family), so only its weight, geometry and performance rows are used.

## Real aircraft: propeller airplane takeoff

`crates/acd-validation/tests/propeller_takeoff.rs` compares the engine's takeoff-roll model (Mattingly Case 6,
with the obstacle option) with manufacturer figures for two propeller airplanes. Sources: the Cessna 172S Skyhawk SP
Quick Reference Handbook, "Performance - Standard Specifications"
(<https://www.manualslib.com/manual/1253878/Cessna-172s.html?page=5>) and the Textron Aviation Skyhawk page
(<https://cessna.txtav.com/en/piston/cessna-skyhawk>), which agree on takeoff weight 2550 lb, wing loading 14.7
lb/ft², 180 hp, span 36 ft 1 in, stall 48 KIAS flaps up, ground roll 960 ft and 1630 ft over a 50 ft obstacle (sea
level, standard day); and the Textron Caravan page (<https://cessna.txtav.com/en/turboprop/caravan>): 8000 lb, 675 shp,
279 ft², span 52 ft 1 in, stall 61 kcas, ground roll 1160 ft, takeoff distance 2055 ft. The Caravan page does not
state the obstacle height of its second figure; 50 ft is assumed.

Assumptions, not tuned to the result: mu 0.04, liftoff at 1.2 Vs, 3 s rotation, propeller efficiency 0.6, e = 0.75,
CLmax from the published stall speed, CD0 0.030 for the 172 and 0.033 for the larger strut-braced Caravan.

| Aircraft | Ground roll published (ft) | predicted (ft) | Residual | Over obstacle published (ft) | predicted (ft) | Residual |
|---|---|---|---|---|---|---|
| Cessna 172S Skyhawk SP (IO-360-L2A, 180 hp) | 960 | 830 | -13.5% | 1630 | 1267 | -22.3% |
| Cessna Caravan (PT6A-114A, 675 shp) | 1160 | 1292 | +11.3% | 2055 | 1848 | -10.1% |

The model is optimistic for the 172 (published handbook figures include conservative technique margins) and within
about 11 percent for the Caravan ground roll. Both are inside the 30 percent band the test enforces.
