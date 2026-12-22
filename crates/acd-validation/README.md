# acd-validation

Regression tests that reproduce worked examples from the textbooks and check `acd-core` against
the printed numbers. Run: `cargo test -p acd-validation`.

`dossier/cases.toml` holds published values with their source and tolerance; `acd validate [--json]` evaluates
them together with the benchmarks. Add a case there (and an evaluator in `src/dossier.rs` if needed).

| File | Source | Status |
|---|---|---|
| `mattingly_aaf.rs` | Mattingly, Heiser & Pratt, *Aircraft Engine Design* 2e, ch. 2 AAF example pp. 40-54: lapse tables, supercruise, 1.6 M and 0.9 M turns, acceleration, max Mach, Ps | passing, 1 % tolerance |
| `mattingly_takeoff.rs` | same, Case 5/6 takeoff pp. 42-43, 50 | book tables reproduced by closed form; engine checked on ISA day |
| `aaf_design_point.rs` | same, Sec. 2.4.2, design point 1.25 / 64 psf | passing |
| `sadraey_example_4_4.rs` | Sadraey, *Aircraft Design: A Systems Engineering Approach*, Ex. 4.4 stall limit | passing |
| `raymer_asw.rs` | Raymer 6th ed. Ch. 3 ASW sizing example, Boxes 3.1-3.3 (pp. 46-49): segment fractions, W0 = 56 702 lb, range and payload trades | passing |
| `nicolai_examples.rs` | Nicolai & Carichner Vol. 1 Example 5.1 (LWF weight sizing, pp. 134-138) and Examples 6.5/6.6 (best W/S for Ps) | passing |
| `roskam_part1_ch2.rs` | Roskam Part I Ch. 2 Examples 1-3 (twin prop 7 900 lb, jet transport 127 000 lb, fighter 64 500 lb), pp. 49-66 | passing |
| `roskam_part1_ch3.rs` | Roskam Part I Ch. 3 stall, landing and max-speed sizing examples, pp. 92, 115, 168, 171 | passing |
| `roskam_part5_examples.rs` | Roskam Part V Sec. 4.3 Class II examples (Selene, Ourania, Eris), pp. 48-63; records two book inconsistencies (Selene n_ult 5.16 vs 6.6, Torenbeek wing 410 lb) | passing |
| `fitted_weights.rs` | The fitted empty-weight rows recomputed from `data/aircraft` | passing |
| `transport_buildup.rs` | Torenbeek transport buildup against 54 airliners (`data/jenkinson_airliners.toml`) | passing |
| `real_aircraft.rs` | Empty-weight models against Roskam Part I weight tables (the dossier `weight_*` cases) | passing |
| `dossier.rs` | Gate on the whole dossier | passing |
| `parallel_determinism.rs` | 1 vs 2/4/8 threads give bit-identical results | passing |
| `torenbeek_ch9.rs` | Torenbeek 2013 ch. 9 internal relations (the chapter prints no numeric example) | passing |
| `benchmarks.rs` | End-to-end redesigns of a Cessna 172S, 737-800 (two weight models) and F-16A from public requirements against published MTOW, OEW, wing area, thrust or power and fuel; same cases as `acd benchmark` (see docs/about/benchmarks.md) | passing, 15 to 25 % tolerance per quantity |
| `pending_books.rs` | Roskam Part VII (mil-spec tables) and Part V (weights, pending OCR); Raymer ch. 5 has no printed numeric example | `#[ignore]` stubs: the Drive connector cannot deliver those pages |

Known gaps in the engine found by this suite (not test failures): no ISA temperature offset (the
book's takeoff and landing are 100 F hot day); the landing roll is a simplified decel model, not
Mattingly Case 7 (free roll plus braking plus drag chute); obstacle-clearance takeoff (Eqs. 2.27-2.30).

Benchmarks: `cargo bench -p acd-bench` (Criterion, per thread count) and
`cargo run --release -p acd-bench --bin scaling` (table of ms per thread count; CI budget 16 ms).
