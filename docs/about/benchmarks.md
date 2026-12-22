# Benchmarks: real aircraft from their requirements

The textbook examples in [validation](validation.md) check one equation at a time. The benchmarks check the whole
chain. Each benchmark gives AVIDES only the public requirements of a real aircraft (range, payload, cruise, field
length, climb, ceiling), lets it size the aircraft, and compares the sized takeoff weight (MTOW), operating empty
weight (OEW), wing area, installed thrust or power and fuel with the published aircraft.

Run them with `acd benchmark` (all cases), `acd benchmark f16` (one), `acd benchmark --list`, or
`acd benchmark --markdown` for the tables below. The command exits with status 1 when any quantity is outside its
tolerance. The same cases run in CI as `cargo test -p acd-validation --test benchmarks`. The project files are in
`crates/acd-validation/benchmarks/`, embedded in the binary; the published figures and their sources are in
`crates/acd-validation/src/benchmark.rs`.

## How to read the tables

- **No published figure is an input.** A test checks that the project files do not set weights or wing area. The
  technology factors (drag polar, mass per wing area, engine mass, mission fractions) are the class defaults of
  `examples/class_*.toml`, not tuned to the aircraft. The tables therefore measure how well the generic method
  predicts a real design.
- **Tolerance** is per quantity: MTOW, OEW and wing area 15 percent; installed thrust or power 25 percent (the generic
  lapse and the requirements that are not modelled, such as one-engine-out, move it most); fuel 20 percent. One case
  documents a wider band for weights and wing area (25 percent) because of a known bias of its weight model.
- **Status** says where each figure comes from. `book` means it was read from a book in the project library: the 777-200
  and T-46A figures from Nicolai and Carichner Vol. 2 (Tables CS3.1, CS3.3 and CS8.1; the library holds a text layer only,
  so they were checked against that text, not a page image) and the F-16 weights from Roskam Part I Table 2.11. `web` means
  it was read from a public manufacturer, government or reference page that the source column names with the fetch date
  (Textron Skyhawk page, Plane & Pilot, Boeing 737NG airport planning document and page, Jenkinson Data A, the NASA F-16XL
  history, Pilatus, the Air Force and General Atomics pages, and Wikipedia for lines it cites to Boeing or leaves uncited,
  which the source column says). `assumed` is not a published figure: a class default, an assumption or a derived value, as the
  source column states. `unverified` is a figure with no public source found; one remains (the 737-800 landing stall
  speed). No figure is recalled from memory: a test rejects any source labelled "recalled". An audit on 2026-12-17 corrected
  the Cessna 172S stall and cruise power, and the 737-800 seats, range and landing weight; the results moved accordingly.
- **Fuel** is compared with the published usable or tank fuel, which is the design-range fuel only when the published range
  is the maximum-fuel range (Cessna 172S, 737-800). It is not compared for the fighter, whose internal fuel sets a ferry
  range that is not one of the requirements given.
- **Independence.** Empty weight of the 737-800 is sized twice: with Roskam Table 2.15, which was fitted to data that
  include the 737-300 (a fit check), and with Raymer Table 3.1, a different data set (the external check). The F-16A
  uses Raymer; its published MTOW and OEW come from the Roskam Table 2.11 data that the Roskam fit uses, so they are
  independent of the Raymer model.

## Results

### Cessna 172S Skyhawk SP (piston single)

Project file: `crates/acd-validation/benchmarks/c172.toml`. Simple weight closure (class_light defaults); no statistical model, no fitted data. Corrected against the Textron page: an earlier version used a recalled 53 kt flaps-up stall and a full-power cruise constraint, which made the sizing look right for the wrong reasons. The published stall is 48 kcas (landing configuration) and the published 124 ktas cruise is at 75 percent power, so the stall sets the wing loading and the cruise constraint uses thrust_factor 0.75.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Range | 640 nmi, 45 min reserve (Textron: ferry mission, one pilot, 45 percent power, IFR reserves; the payload here is the full useful load less fuel, so the range is a harder case than the published one) | Textron Aviation Skyhawk page cessna.txtav.com/en/piston/cessna-skyhawk and product card (fetched 2026-12-17) | web |
| Cruise | 124 kt at 8500 ft, at 75 percent power (the constraint uses thrust_factor 0.75) | Textron prints 124 ktas; Plane & Pilot gives 75 percent power at 8500 ft (fetched 2026-12-17) | web |
| Takeoff ground roll | 960 ft | Textron Aviation Skyhawk page cessna.txtav.com/en/piston/cessna-skyhawk and product card (fetched 2026-12-17) | web |
| Landing ground roll | 575 ft | Textron Aviation Skyhawk page cessna.txtav.com/en/piston/cessna-skyhawk and product card (fetched 2026-12-17) | web |
| Stall speed | 48 KCAS, landing configuration (Textron prints 48 kcas without naming the flap setting; Plane & Pilot gives Vso 48 kt) | Textron Aviation Skyhawk page cessna.txtav.com/en/piston/cessna-skyhawk and product card (fetched 2026-12-17) | web |
| Rate of climb | 730 ft/min at sea level | Textron Aviation Skyhawk page cessna.txtav.com/en/piston/cessna-skyhawk and product card (fetched 2026-12-17) | web |
| Service ceiling | 14000 ft | Textron Aviation Skyhawk page cessna.txtav.com/en/piston/cessna-skyhawk and product card (fetched 2026-12-17) | web |
| Payload | 560 lb (Textron useful load 878 lb less 318 lb usable fuel) | derived from the Textron figures in this table | web |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 2550 lb | 2437 lb | -4.4% | 15% | pass | Textron Aviation Skyhawk page cessna.txtav.com/en/piston/cessna-skyhawk and product card (fetched 2026-12-17) | web |
| OEW | 1680 lb | 1537 lb | -8.5% | 15% | pass | Textron Skyhawk product card, basic empty weight 1,680 lb (Plane & Pilot prints 1,663 lb; varies with equipment) | web |
| Wing area | 174 ft2 | 156 ft2 | -10.2% | 15% | pass | Plane & Pilot, 2006 Cessna 172S Skyhawk SP, planeandpilotmag.com/?p=10557 (fetched 2026-12-17) | web |
| Power | 180 hp | 189 hp | +4.8% | 25% | pass | Plane & Pilot, Lycoming IO-360-L2A 180 hp | web |
| Fuel | 318 lb | 341 lb | +7.1% | 20% | pass | Textron, 53 US gal usable, 318 lb | web |

### Boeing 737-800, Roskam empty weight (fit check)

Project file: `crates/acd-validation/benchmarks/b737.toml`. Roskam Table 2.15 was fitted to data that include the 737-300, so the empty weight is a fit check, not independent.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Payload | 160 passengers x (175 + 30) lb = 32800 lb | 160 two-class seats: Boeing ACAP REV C section 2.1.3, p. 2-4; passenger weight Roskam Part I Table 2.18 | web |
| Range | 2800 nmi | Boeing 737NG page: 737-800 range up to 2,800 nmi (fetched 2026-12-17); Wikipedia lists 2,935 nmi, the older figure for a 162-seat layout | web |
| Cruise | Mach 0.785 at 35000 ft | Mach 0.785 from the Wikipedia 737NG fuel-burn passage (citing Boeing); 35000 ft is an assumption (the passage gives FL410) | web |
| Service ceiling | 41000 ft, 300 ft/min at Mach 0.785, 0.8 W0 | 41000 ft: Wikipedia 737NG specifications citing Boeing (fetched 2026-12-14 stored copy); 300 ft/min and 0.8 W0 are assumptions | web |
| Landing stall speed | 108 kt, 0.827 W0 | 0.827 W0 = maximum design landing weight 144,000 lb / 174,200 lb, Boeing ACAP REV C section 2.1.3, p. 2-4; the 108 kt stall (approach 140 kt / 1.3) is NOT found in any public document I could fetch | unverified |
| Takeoff roll | 7000 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Landing roll | 4500 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Initial climb | 2500 ft/min | class default of examples/class_*.toml, not a published figure | assumed |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 174200 lb | 161658 lb | -7.2% | 15% | pass | Boeing 737NG airport planning document REV C, section 2.1.3 p. 2-4, maximum design takeoff weight option (155,500 lb is the baseline; fetched 2026-12-17) | web |
| OEW | 91300 lb | 86345 lb | -5.4% | 15% | pass | Boeing 737NG airport planning document REV C, section 2.1.3 p. 2-4, baseline operating empty weight (fetched 2026-12-17) | web |
| Wing area | 1341 ft2 | 1209 ft2 | -9.8% | 15% | pass | Jenkinson, Civil Jet Aircraft Design, Data A Table 2 (booksite.elsevier.com/9780340741528/appendices/data-a/table-2/table.htm), 737-800 wing area 124.60 m2 (fetched 2026-12-17) | web |
| Thrust | 52600 lbf | 60030 lbf | +14.1% | 25% | pass | 2 x CFM56-7B26 at 26300 lbf (Wikipedia, Boeing 737 Next Generation, line without a citation; fetched 2026-12-14 stored copy). Ratings of 24000 lbf (Jenkinson Data A Table 2, 7B24, 107.0 kN) to 27300 lbf are offered, so this figure is one point in a range | web |
| Fuel | 46062 lb | 42512 lb | -7.7% | 20% | pass | Boeing 737NG airport planning document REV C, section 2.1.3 p. 2-4, usable fuel 6,875 US gal = 46,062 lb (fetched 2026-12-17) | web |

### Boeing 737-800, Raymer empty weight (independent)

Project file: `crates/acd-validation/benchmarks/b737_raymer.toml`. Raymer Table 3.1 comes from a different data set than Roskam's, so this is the external check. It under-predicts transport empty weight (the residuals in docs/about/validation.md show -10 percent for the 737-300), and that bias carries into MTOW and wing area, so this case uses 25 percent for weights and wing area instead of 15 percent.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Payload | 160 passengers x (175 + 30) lb = 32800 lb | 160 two-class seats: Boeing ACAP REV C section 2.1.3, p. 2-4; passenger weight Roskam Part I Table 2.18 | web |
| Range | 2800 nmi | Boeing 737NG page: 737-800 range up to 2,800 nmi (fetched 2026-12-17); Wikipedia lists 2,935 nmi, the older figure for a 162-seat layout | web |
| Cruise | Mach 0.785 at 35000 ft | Mach 0.785 from the Wikipedia 737NG fuel-burn passage (citing Boeing); 35000 ft is an assumption (the passage gives FL410) | web |
| Service ceiling | 41000 ft, 300 ft/min at Mach 0.785, 0.8 W0 | 41000 ft: Wikipedia 737NG specifications citing Boeing (fetched 2026-12-14 stored copy); 300 ft/min and 0.8 W0 are assumptions | web |
| Landing stall speed | 108 kt, 0.827 W0 | 0.827 W0 = maximum design landing weight 144,000 lb / 174,200 lb, Boeing ACAP REV C section 2.1.3, p. 2-4; the 108 kt stall (approach 140 kt / 1.3) is NOT found in any public document I could fetch | unverified |
| Takeoff roll | 7000 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Landing roll | 4500 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Initial climb | 2500 ft/min | class default of examples/class_*.toml, not a published figure | assumed |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 174200 lb | 138346 lb | -20.6% | 25% | pass | Boeing 737NG airport planning document REV C, section 2.1.3 p. 2-4, maximum design takeoff weight option (155,500 lb is the baseline; fetched 2026-12-17) | web |
| OEW | 91300 lb | 69164 lb | -24.2% | 25% | pass | Boeing 737NG airport planning document REV C, section 2.1.3 p. 2-4, baseline operating empty weight (fetched 2026-12-17) | web |
| Wing area | 1341 ft2 | 1035 ft2 | -22.8% | 25% | pass | Jenkinson, Civil Jet Aircraft Design, Data A Table 2 (booksite.elsevier.com/9780340741528/appendices/data-a/table-2/table.htm), 737-800 wing area 124.60 m2 (fetched 2026-12-17) | web |
| Thrust | 52600 lbf | 51374 lbf | -2.3% | 25% | pass | 2 x CFM56-7B26 at 26300 lbf (Wikipedia, Boeing 737 Next Generation, line without a citation; fetched 2026-12-14 stored copy). Ratings of 24000 lbf (Jenkinson Data A Table 2, 7B24, 107.0 kN) to 27300 lbf are offered, so this figure is one point in a range | web |
| Fuel | 46062 lb | 36382 lb | -21.0% | 20% | FAIL | Boeing 737NG airport planning document REV C, section 2.1.3 p. 2-4, usable fuel 6,875 US gal = 46,062 lb (fetched 2026-12-17) | web |

### Boeing 737-800, fitted empty weight

Project file: `crates/acd-validation/benchmarks/b737_fitted.toml`. Empty weight from the AVIDES fit to 61 turbofan airliners in the cited aircraft database (7.4 percent rms scatter), with the 737 family held out, so this is an independent check.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Payload | 160 passengers x (175 + 30) lb = 32800 lb | 160 two-class seats: Boeing ACAP REV C section 2.1.3, p. 2-4; passenger weight Roskam Part I Table 2.18 | web |
| Range | 2800 nmi | Boeing 737NG page: 737-800 range up to 2,800 nmi (fetched 2026-12-17); Wikipedia lists 2,935 nmi, the older figure for a 162-seat layout | web |
| Cruise | Mach 0.785 at 35000 ft | Mach 0.785 from the Wikipedia 737NG fuel-burn passage (citing Boeing); 35000 ft is an assumption (the passage gives FL410) | web |
| Service ceiling | 41000 ft, 300 ft/min at Mach 0.785, 0.8 W0 | 41000 ft: Wikipedia 737NG specifications citing Boeing (fetched 2026-12-14 stored copy); 300 ft/min and 0.8 W0 are assumptions | web |
| Landing stall speed | 108 kt, 0.827 W0 | 0.827 W0 = maximum design landing weight 144,000 lb / 174,200 lb, Boeing ACAP REV C section 2.1.3, p. 2-4; the 108 kt stall (approach 140 kt / 1.3) is NOT found in any public document I could fetch | unverified |
| Takeoff roll | 7000 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Landing roll | 4500 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Initial climb | 2500 ft/min | class default of examples/class_*.toml, not a published figure | assumed |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 174200 lb | 166030 lb | -4.7% | 15% | pass | Boeing 737NG airport planning document REV C, section 2.1.3 p. 2-4, maximum design takeoff weight option (155,500 lb is the baseline; fetched 2026-12-17) | web |
| OEW | 91300 lb | 89568 lb | -1.9% | 15% | pass | Boeing 737NG airport planning document REV C, section 2.1.3 p. 2-4, baseline operating empty weight (fetched 2026-12-17) | web |
| Wing area | 1341 ft2 | 1242 ft2 | -7.4% | 15% | pass | Jenkinson, Civil Jet Aircraft Design, Data A Table 2 (booksite.elsevier.com/9780340741528/appendices/data-a/table-2/table.htm), 737-800 wing area 124.60 m2 (fetched 2026-12-17) | web |
| Thrust | 52600 lbf | 61654 lbf | +17.2% | 25% | pass | 2 x CFM56-7B26 at 26300 lbf (Wikipedia, Boeing 737 Next Generation, line without a citation; fetched 2026-12-14 stored copy). Ratings of 24000 lbf (Jenkinson Data A Table 2, 7B24, 107.0 kN) to 27300 lbf are offered, so this figure is one point in a range | web |
| Fuel | 46062 lb | 43662 lb | -5.2% | 20% | pass | Boeing 737NG airport planning document REV C, section 2.1.3 p. 2-4, usable fuel 6,875 US gal = 46,062 lb (fetched 2026-12-17) | web |

Weight confidence: the 61 aircraft behind this empty-weight fit scatter 7.4 percent (rms) about it. At that much lighter or heavier than the fit, takeoff mass is 142010 lb (-14 percent) to 197661 lb (+19 percent).

### Boeing 737-800, Torenbeek weight buildup

Project file: `crates/acd-validation/benchmarks/b737_torenbeek.toml`. Empty weight built up component by component (Torenbeek 2013, Eqs. 8.1 to 8.10) from the 737-800 configuration, with the wing area and thrust of the design point. Across 54 airliners the buildup is 8.0 percent (rms) off published empty weights. The configuration is taken from the real aircraft, so this checks the weight method and sizing, not the choice of configuration.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Payload | 160 passengers x (175 + 30) lb = 32800 lb | 160 two-class seats: Boeing ACAP REV C section 2.1.3, p. 2-4; passenger weight Roskam Part I Table 2.18 | web |
| Range | 2800 nmi | Boeing 737NG page: 737-800 range up to 2,800 nmi (fetched 2026-12-17); Wikipedia lists 2,935 nmi, the older figure for a 162-seat layout | web |
| Cruise | Mach 0.785 at 35000 ft | Mach 0.785 from the Wikipedia 737NG fuel-burn passage (citing Boeing); 35000 ft is an assumption (the passage gives FL410) | web |
| Service ceiling | 41000 ft, 300 ft/min at Mach 0.785, 0.8 W0 | 41000 ft: Wikipedia 737NG specifications citing Boeing (fetched 2026-12-14 stored copy); 300 ft/min and 0.8 W0 are assumptions | web |
| Landing stall speed | 108 kt, 0.827 W0 | 0.827 W0 = maximum design landing weight 144,000 lb / 174,200 lb, Boeing ACAP REV C section 2.1.3, p. 2-4; the 108 kt stall (approach 140 kt / 1.3) is NOT found in any public document I could fetch | unverified |
| Takeoff roll | 7000 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Landing roll | 4500 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Initial climb | 2500 ft/min | class default of examples/class_*.toml, not a published figure | assumed |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 174200 lb | 165047 lb | -5.3% | 15% | pass | Boeing 737NG airport planning document REV C, section 2.1.3 p. 2-4, maximum design takeoff weight option (155,500 lb is the baseline; fetched 2026-12-17) | web |
| OEW | 91300 lb | 88843 lb | -2.7% | 15% | pass | Boeing 737NG airport planning document REV C, section 2.1.3 p. 2-4, baseline operating empty weight (fetched 2026-12-17) | web |
| Wing area | 1341 ft2 | 1234 ft2 | -7.9% | 15% | pass | Jenkinson, Civil Jet Aircraft Design, Data A Table 2 (booksite.elsevier.com/9780340741528/appendices/data-a/table-2/table.htm), 737-800 wing area 124.60 m2 (fetched 2026-12-17) | web |
| Thrust | 52600 lbf | 61289 lbf | +16.5% | 25% | pass | 2 x CFM56-7B26 at 26300 lbf (Wikipedia, Boeing 737 Next Generation, line without a citation; fetched 2026-12-14 stored copy). Ratings of 24000 lbf (Jenkinson Data A Table 2, 7B24, 107.0 kN) to 27300 lbf are offered, so this figure is one point in a range | web |
| Fuel | 46062 lb | 43403 lb | -5.8% | 20% | pass | Boeing 737NG airport planning document REV C, section 2.1.3 p. 2-4, usable fuel 6,875 US gal = 46,062 lb (fetched 2026-12-17) | web |

Weight confidence: this weight buildup is 8.0 percent (rms) off published empty weights of 54 airliners. With the empty weight that much lower or higher, takeoff mass is 151192 lb (-8 percent) to 180101 lb (+9 percent).

### General Dynamics F-16A (fighter, clean)

Project file: `crates/acd-validation/benchmarks/f16.toml`. Raymer Table 3.1 jet-fighter empty weight (a different data set than the Roskam table the weights come from).

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Maximum Mach | 2.0 at 40000 ft | US Air Force F-16 fact sheet, af.mil/About-Us/Fact-Sheets/Display/Article/104505: Mach 2 at altitude (fetched 2026-12-17); 40000 ft is an assumption | web |
| Service ceiling | 50000 ft | same fact sheet: ceiling above 50,000 ft | web |
| Takeoff roll | 1500 ft | assumed typical clean takeoff roll, not a published figure | assumed |
| Landing roll | 2500 ft | assumed | assumed |
| Sustained turn | 5 g at Mach 0.9, 30000 ft | assumed class default of class_fighter.toml | assumed |
| Mission | 250 nmi radius at Mach 0.85, 20 min reserve | assumed design radius; published radii depend on the loadout | assumed |
| Payload | 1800 kg: pilot, M61 gun and ammunition, 2 AIM-9, 2 AIM-120 | rounded estimate of the stores weights | assumed |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 23810 lb | 23570 lb | -1.0% | 15% | pass | Roskam Part I Table 2.11, clean takeoff weight | book |
| OEW | 15586 lb | 15243 lb | -2.2% | 15% | pass | Roskam Part I Table 2.11, empty weight | book |
| Wing area | 300 ft2 | 272 ft2 | -9.4% | 15% | pass | NASA, Elegance in Flight (F-16XL history), Table 1 baseline F-16 wing area 300 sq ft, p. 8, nasa.gov/sites/default/files/atoms/files/elegance_in_flight.pdf (fetched 2026-12-17) | web |
| Thrust | 23830 lbf | 26538 lbf | +11.4% | 25% | pass | Pratt & Whitney F100-PW-200 rated 23830 lbf (Wikipedia, General Dynamics F-16 Fighting Falcon, line without a citation; fetched 2026-12-14 stored copy). The Air Force fact sheet gives only 27000 lb for the F-16C/D engines | web |
| Fuel | not compared | | | | | published internal fuel of about 6970 lb sets the ferry range, not the 250 nmi radius mission, so the comparison would test the radius assumption | |

### Boeing 777-200, Roskam empty weight

Project file: `crates/acd-validation/benchmarks/b777.toml`. Roskam Table 2.15 jet transport empty weight; the 777 is far larger than the data behind the fit, so this is an extrapolation. Wing area is derived from span and aspect ratio, the only way the library gives it.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Payload | 305 passengers x (175 + 30) lb = 62525 lb | 305 three-class seats from Nicolai Vol. 2 Table CS3.1, p. 606; passenger weight Roskam Part I Table 2.18; that the maximum range is flown with this load is an assumption (text layer only, no PDF in the library to render) | assumed |
| Range | 5235 nmi | Nicolai Vol. 2 Table CS3.3, 777-200 maximum range, p. 611 (Table CS3.1 prints 5200 nmi; text layer only, no PDF in the library to render) | book |
| Cruise | Mach 0.84 at 35000 ft | Nicolai Vol. 2 Table CS3.1, p. 606 (text layer only, no PDF in the library to render) | book |
| Takeoff roll | 7000 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Landing roll | 4500 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Landing stall speed | 120 kt, 0.8 W0 | class default of examples/class_*.toml, not a published figure | assumed |
| Top of climb | 300 ft/min at 35000 ft, Mach 0.84, 0.9 W0 | class default of examples/class_transport.toml at the 777 cruise Mach | assumed |
| Initial climb | 2500 ft/min | class default of examples/class_*.toml, not a published figure | assumed |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 545000 lb | 545974 lb | +0.2% | 15% | pass | Nicolai and Carichner, Fundamentals of Aircraft and Airship Design Vol. 2, Case Study 3, Table CS3.1, p. 606 | book |
| OEW | 307000 lb | 278815 lb | -9.2% | 15% | pass | same, Empty weight (also Table CS3.3, p. 611) | book |
| Wing area | 4598 ft2 | 3200 ft2 | -30.4% | 15% | FAIL | derived, not printed: span 200 ft (Table CS3.1) squared over aspect ratio 8.7 (text of Case Study 3, p. 608) | book |
| Thrust | 154000 lbf | 209674 lbf | +36.2% | 25% | FAIL | same, 2 engines at 77,000 lb SLS each (PW 4077, RR 877, GE 90-77B) | book |
| Fuel | 201500 lb | 204636 lb | +1.6% | 20% | pass | Nicolai Vol. 2 Table CS3.3, max fuel weight, 777-200, p. 611 (tank capacity; the OCR-like digits '201 ,500' are read as 201,500) | book |

Weight confidence: low. Payload is only 11 percent of takeoff mass, so one point more empty-weight fraction raises takeoff mass by about 8 percent.

### Boeing 777-200, Raymer empty weight

Project file: `crates/acd-validation/benchmarks/b777_raymer.toml`. Raymer Table 3.1 jet transport empty weight, the data set that under-predicts transport empty weight by about 10 percent (see the 737-800 case); the tolerance stays at 15 percent so that any bias shows as a miss.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Payload | 305 passengers x (175 + 30) lb = 62525 lb | 305 three-class seats from Nicolai Vol. 2 Table CS3.1, p. 606; passenger weight Roskam Part I Table 2.18; that the maximum range is flown with this load is an assumption (text layer only, no PDF in the library to render) | assumed |
| Range | 5235 nmi | Nicolai Vol. 2 Table CS3.3, 777-200 maximum range, p. 611 (Table CS3.1 prints 5200 nmi; text layer only, no PDF in the library to render) | book |
| Cruise | Mach 0.84 at 35000 ft | Nicolai Vol. 2 Table CS3.1, p. 606 (text layer only, no PDF in the library to render) | book |
| Takeoff roll | 7000 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Landing roll | 4500 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Landing stall speed | 120 kt, 0.8 W0 | class default of examples/class_*.toml, not a published figure | assumed |
| Top of climb | 300 ft/min at 35000 ft, Mach 0.84, 0.9 W0 | class default of examples/class_transport.toml at the 777 cruise Mach | assumed |
| Initial climb | 2500 ft/min | class default of examples/class_*.toml, not a published figure | assumed |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 545000 lb | 400429 lb | -26.5% | 15% | FAIL | Nicolai and Carichner, Fundamentals of Aircraft and Airship Design Vol. 2, Case Study 3, Table CS3.1, p. 606 | book |
| OEW | 307000 lb | 187822 lb | -38.8% | 15% | FAIL | same, Empty weight (also Table CS3.3, p. 611) | book |
| Wing area | 4598 ft2 | 2347 ft2 | -49.0% | 15% | FAIL | derived, not printed: span 200 ft (Table CS3.1) squared over aspect ratio 8.7 (text of Case Study 3, p. 608) | book |
| Thrust | 154000 lbf | 153779 lbf | -0.1% | 25% | pass | same, 2 engines at 77,000 lb SLS each (PW 4077, RR 877, GE 90-77B) | book |
| Fuel | 201500 lb | 150084 lb | -25.5% | 20% | FAIL | Nicolai Vol. 2 Table CS3.3, max fuel weight, 777-200, p. 611 (tank capacity; the OCR-like digits '201 ,500' are read as 201,500) | book |

### Boeing 777-200, fitted empty weight

Project file: `crates/acd-validation/benchmarks/b777_fitted.toml`. Same fit as the 737-800 fitted case, with the 777 family held out. The published figures do not close: 545,000 lb less 307,000 lb empty less 62,525 lb payload leaves 175,475 lb of fuel, not the 201,500 lb tank capacity, and 307,000 lb is 0.563 of MTOW against 0.49 from the fit (13 percent above the sample trend). With the published empty fraction the same mission would need a far heavier aircraft than 545,000 lb, so no empty-weight method alone can match this case.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Payload | 305 passengers x (175 + 30) lb = 62525 lb | 305 three-class seats from Nicolai Vol. 2 Table CS3.1, p. 606; passenger weight Roskam Part I Table 2.18; that the maximum range is flown with this load is an assumption (text layer only, no PDF in the library to render) | assumed |
| Range | 5235 nmi | Nicolai Vol. 2 Table CS3.3, 777-200 maximum range, p. 611 (Table CS3.1 prints 5200 nmi; text layer only, no PDF in the library to render) | book |
| Cruise | Mach 0.84 at 35000 ft | Nicolai Vol. 2 Table CS3.1, p. 606 (text layer only, no PDF in the library to render) | book |
| Takeoff roll | 7000 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Landing roll | 4500 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Landing stall speed | 120 kt, 0.8 W0 | class default of examples/class_*.toml, not a published figure | assumed |
| Top of climb | 300 ft/min at 35000 ft, Mach 0.84, 0.9 W0 | class default of examples/class_transport.toml at the 777 cruise Mach | assumed |
| Initial climb | 2500 ft/min | class default of examples/class_*.toml, not a published figure | assumed |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 545000 lb | 477590 lb | -12.4% | 15% | pass | Nicolai and Carichner, Fundamentals of Aircraft and Airship Design Vol. 2, Case Study 3, Table CS3.1, p. 606 | book |
| OEW | 307000 lb | 236062 lb | -23.1% | 15% | FAIL | same, Empty weight (also Table CS3.3, p. 611) | book |
| Wing area | 4598 ft2 | 2799 ft2 | -39.1% | 15% | FAIL | derived, not printed: span 200 ft (Table CS3.1) squared over aspect ratio 8.7 (text of Case Study 3, p. 608) | book |
| Thrust | 154000 lbf | 183412 lbf | +19.1% | 25% | pass | same, 2 engines at 77,000 lb SLS each (PW 4077, RR 877, GE 90-77B) | book |
| Fuel | 201500 lb | 179005 lb | -11.2% | 20% | pass | Nicolai Vol. 2 Table CS3.3, max fuel weight, 777-200, p. 611 (tank capacity; the OCR-like digits '201 ,500' are read as 201,500) | book |

Weight confidence: low. Payload is only 13 percent of takeoff mass, so one point more empty-weight fraction raises takeoff mass by about 6 percent.

Weight confidence: the 61 aircraft behind this empty-weight fit scatter 7.4 percent (rms) about it. At that much lighter or heavier than the fit, takeoff mass is 391118 lb (-18 percent) to 599725 lb (+26 percent).

### Boeing 777-200, Torenbeek weight buildup

Project file: `crates/acd-validation/benchmarks/b777_torenbeek.toml`. Same component buildup with the 777-200 configuration. The published MTOW, empty weight and payload leave 175,475 lb of fuel, not the 201,500 lb tank capacity the table compares with.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Payload | 305 passengers x (175 + 30) lb = 62525 lb | 305 three-class seats from Nicolai Vol. 2 Table CS3.1, p. 606; passenger weight Roskam Part I Table 2.18; that the maximum range is flown with this load is an assumption (text layer only, no PDF in the library to render) | assumed |
| Range | 5235 nmi | Nicolai Vol. 2 Table CS3.3, 777-200 maximum range, p. 611 (Table CS3.1 prints 5200 nmi; text layer only, no PDF in the library to render) | book |
| Cruise | Mach 0.84 at 35000 ft | Nicolai Vol. 2 Table CS3.1, p. 606 (text layer only, no PDF in the library to render) | book |
| Takeoff roll | 7000 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Landing roll | 4500 ft | class default of examples/class_*.toml, not a published figure | assumed |
| Landing stall speed | 120 kt, 0.8 W0 | class default of examples/class_*.toml, not a published figure | assumed |
| Top of climb | 300 ft/min at 35000 ft, Mach 0.84, 0.9 W0 | class default of examples/class_transport.toml at the 777 cruise Mach | assumed |
| Initial climb | 2500 ft/min | class default of examples/class_*.toml, not a published figure | assumed |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 545000 lb | 580146 lb | +6.4% | 15% | pass | Nicolai and Carichner, Fundamentals of Aircraft and Airship Design Vol. 2, Case Study 3, Table CS3.1, p. 606 | book |
| OEW | 307000 lb | 300179 lb | -2.2% | 15% | pass | same, Empty weight (also Table CS3.3, p. 611) | book |
| Wing area | 4598 ft2 | 3400 ft2 | -26.1% | 15% | FAIL | derived, not printed: span 200 ft (Table CS3.1) squared over aspect ratio 8.7 (text of Case Study 3, p. 608) | book |
| Thrust | 154000 lbf | 222797 lbf | +44.7% | 25% | FAIL | same, 2 engines at 77,000 lb SLS each (PW 4077, RR 877, GE 90-77B) | book |
| Fuel | 201500 lb | 217444 lb | +7.9% | 20% | pass | Nicolai Vol. 2 Table CS3.3, max fuel weight, 777-200, p. 611 (tank capacity; the OCR-like digits '201 ,500' are read as 201,500) | book |

Weight confidence: low. Payload is only 11 percent of takeoff mass, so one point more empty-weight fraction raises takeoff mass by about 3 percent.

Weight confidence: this weight buildup is 8.0 percent (rms) off published empty weights of 54 airliners. With the empty weight that much lower or higher, takeoff mass is 515291 lb (-11 percent) to 655014 lb (+13 percent).

### Fairchild Republic T-46A (jet trainer)

Project file: `crates/acd-validation/benchmarks/t46a.toml`. Simple weight closure (class_trainer defaults). The Raymer Table 3.1 jet-trainer empty weight was tried first and finds no takeoff weight with a payload left at the 1160 nmi ferry range, so the benchmark uses the class closure. The requirements are the USAF Next Generation Trainer RFP column of Table CS8.1. The book gives no wing area or thrust for the T-46A, so only weights and fuel are compared. Payload is derived from the published weights (MTOW less empty weight less fuel), as in the Cessna 172S case.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Payload | 503 lb (two crew), derived: 7262 - 5562 - 1197 lb | derived from Table CS8.1 figures below | book |
| Range | 1160 nmi ferry range, plus 30 min reserve | Nicolai Vol. 2 Table CS8.1, p. 836 (the ferry range of the T-46A, not an RFP item; reserve is an assumption) | book |
| Critical field length | 5000 ft (used as the takeoff roll) | Table CS8.1 RFP column, p. 836; a balanced field length is longer than a ground roll, so the constraint is easier than the RFP | book |
| Normal landing distance | 5000 ft (used as the landing roll) | Table CS8.1 RFP column, p. 836 | book |
| Approach speed | 100 KIAS (RFP 90 to 100), stall 77 kt at 1.3 | Table CS8.1 RFP column, p. 836; 1.3 factor assumed | book |
| Cruise speed | 300 KTAS at 25000 ft (Mach 0.50), cruise at 35000 ft | Table CS8.1 RFP column, p. 836 | book |
| Rate of climb | 2000 ft/min at 25000 ft | Table CS8.1 RFP column, p. 836 | book |
| Sustained load factor | 2.5 g at 25000 ft | Table CS8.1 RFP column, p. 836 | book |
| Not modelled | engine-out takeoff climb gradient 3.5 percent and go-around gradient 2.0 percent | Table CS8.1 RFP column; the constraint model has no engine count | assumed |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 7262 lb | 4523 lb | -37.7% | 15% | FAIL | Nicolai and Carichner Vol. 2, Case Study 8, Table CS8.1 (T-46A and T-37B performance comparison), p. 836 | book |
| OEW | 5562 lb | 2905 lb | -47.8% | 15% | FAIL | same, Empty weight (also Figure CS8.1, p. 834) | book |
| Fuel | 1197 lb | 1115 lb | -6.8% | 20% | pass | same, Fuel (Figure CS8.1 prints 1,200 lb) | book |
| Wing area | not compared | | | | | not printed in the project library for the T-46A | |
| Thrust | not compared | | | | | the F109-GA-100 rating is not printed in the project library (Case Study 8 gives only its 0.41 sea-level TSFC) | |

Weight confidence: low. Payload is only 11 percent of takeoff mass, so one point more empty-weight fraction raises takeoff mass by about 10 percent.

### General Atomics MQ-9A Reaper (MALE UAS, turboprop)

Project file: `crates/acd-validation/benchmarks/mq9.toml`. Simple weight closure (class_uas_male defaults). Since the 0.866 loiter correction the weights miss as well (see the notes below the results). Root cause of the power miss: the ceiling is the active constraint, and it sets both wing loading and power, because no published stall or field requirement binds (the 5000 ft runway needs only a third of the power). The published ceiling is ambiguous (50000 ft on the General Atomics page, 45000 ft on its Block 5 datasheet, none on the Air Force sheet), and the sized aircraft swings with it: see the sensitivity table below the results. The model is not at fault: the required power follows from L/D, propeller efficiency and the turboprop lapse at that altitude; the benchmark input is under-determined. The 50000 ft figure (the page the endurance and speed come from) is used, at 0.65 W0, the end-of-mission weight of the sized mission. Runway is 5000 ft (Wikipedia, citing the Air Force). Payload is derived from the Air Force fact sheet weights (MTOW less empty weight less fuel), as in the Cessna 172S case, so weights are partly constrained by it. The fact sheets print no wing area, so only weights, power and fuel are compared.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Payload | 726 kg (1600 lb), derived: 10500 - 4900 - 4000 lb | US Air Force MQ-9 Reaper fact sheet, af.mil/About-Us/Fact-Sheets/Display/Article/104470 (fetched 2026-12-17) | web |
| Endurance | 27 h total (23 h loiter after 300 nmi out and back) | General Atomics Aeronautical MQ-9A page, ga-asi.com/remotely-piloted-aircraft/mq-9a (fetched 2026-12-17) | web |
| Maximum speed | 240 KTAS | General Atomics Aeronautical MQ-9A page, ga-asi.com/remotely-piloted-aircraft/mq-9a (fetched 2026-12-17) | web |
| Ceiling | 50000 ft | General Atomics Aeronautical MQ-9A page, ga-asi.com/remotely-piloted-aircraft/mq-9a (fetched 2026-12-17) | web |
| Takeoff and landing | 5000 ft runway | Wikipedia, General Atomics MQ-9 Reaper, runway length, citing the Air Force (fetched 2026-12-14 stored copy) | web |
| Ceiling weight | 0.65 W0 | assumption: end-of-mission weight | assumed |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 10500 lb | 12536 lb | +19.4% | 15% | FAIL | US Air Force MQ-9 Reaper fact sheet, af.mil/About-Us/Fact-Sheets/Display/Article/104470 (fetched 2026-12-17) | web |
| OEW | 4900 lb | 6145 lb | +25.4% | 15% | FAIL | same, empty weight | web |
| Power | 900 hp | 2402 hp | +166.9% | 25% | FAIL | same, Honeywell TPE331-10GD, 900 shaft horsepower maximum | web |
| Fuel | 4000 lb | 4790 lb | +19.8% | 20% | pass | same, fuel capacity 4,000 lb (602 gal) | web |
| Wing area | not compared | | | | | not printed on the Air Force or manufacturer fact sheets | |

Weight confidence: low. Payload is only 13 percent of takeoff mass, so one point more empty-weight fraction raises takeoff mass by about 8 percent.

### Pilatus PC-12 PRO (pressurized turboprop single)

Project file: `crates/acd-validation/benchmarks/pc12.toml`. Roskam Table 2.15 regional turboprop row, the nearest pressurized turboprop row (the table has no single-engine turboprop row). Chosen before any result was seen. Root cause of the empty-weight miss (-26 percent against the basic operating weight, about -19 percent against a plain empty weight of 6195 lb): the regional-turboprop fit is built from larger twin-engine aircraft and gives a 0.57 empty fraction against the PC-12 0.64 (equipment, pressurization and a 1200 shp engine on a small airframe); the MTOW miss follows because payload, fuel and empty weight must close. The Raymer Table 3.1 general aviation single-engine row, fitted to mostly piston aircraft, finds no feasible design for this mission: its empty-weight fraction plus the fuel fraction leave nothing for payload, so it is not a case here.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Range | 1765 nmi with 4 passengers, 45 min reserve (the 1850 nmi maximum is flown with almost no payload) | Pilatus PC-12 PRO Just the Facts 2025, pp. 10-11, pilatus-aircraft.com/assets/files/PC-12-PRO-Just-The-Facts-2025-web.pdf (fetched 2026-12-17) | web |
| Cruise for the range | 250 kt at 25000 ft | assumption: the document prints only the 290 KTAS maximum cruise, not the range-cruise speed | assumed |
| Takeoff | 2485 ft over a 50 ft obstacle | Pilatus PC-12 PRO Just the Facts 2025, pp. 10-11, pilatus-aircraft.com/assets/files/PC-12-PRO-Just-The-Facts-2025-web.pdf (fetched 2026-12-17) | web |
| Stall speed | 67 KIAS, landing configuration, 0.95 W0 | speed from the same table; 0.95 W0 (maximum landing weight) is an assumption | web |
| Rate of climb | 1920 ft/min at sea level | Pilatus PC-12 PRO Just the Facts 2025, pp. 10-11, pilatus-aircraft.com/assets/files/PC-12-PRO-Just-The-Facts-2025-web.pdf (fetched 2026-12-17) | web |
| Maximum altitude | 30000 ft (100 ft/min at 0.85 W0) | altitude from the same table; the rate and weight are assumptions | web |
| Payload | 372 kg (820 lb): 4 passengers x (175 + 30) lb; the pilot is inside the published basic operating weight | passenger count from the same table; weight per passenger Roskam Part I Table 2.18 | web |
| Not modelled | landing distance 2170 ft over 50 ft: the landing constraint is a ground roll, so the stall speed sets the wing loading instead | Pilatus PC-12 PRO Just the Facts 2025, pp. 10-11, pilatus-aircraft.com/assets/files/PC-12-PRO-Just-The-Facts-2025-web.pdf (fetched 2026-12-17) | web |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 10450 lb | 8807 lb | -15.7% | 15% | FAIL | Pilatus PC-12 PRO Just the Facts 2025, pp. 10-11, pilatus-aircraft.com/assets/files/PC-12-PRO-Just-The-Facts-2025-web.pdf (fetched 2026-12-17) | web |
| OEW | 6703 lb | 4989 lb | -25.6% | 15% | FAIL | same, basic operating weight (includes crew and fluids, so slightly above an empty weight) | web |
| Wing area | 278 ft2 | 250 ft2 | -10.0% | 15% | pass | same, pp. 4-5 | web |
| Power | 1200 hp | 1381 hp | +15.1% | 25% | pass | same, PT6A-67P flat-rated 1200 shp (thermodynamic rating 1845 shp) | web |
| Fuel | 2704 lb | 2998 lb | +10.9% | 20% | pass | same, usable fuel 402 US gal | web |

Weight confidence: low. Payload is only 9 percent of takeoff mass, so one point more empty-weight fraction raises takeoff mass by about 17 percent.

## Reading the results

Rows marked FAIL are real misses, not bugs in the table. `acd benchmark` exits with status 1 while any exist. The CI
test lists the documented misses per case (`known_misses`) and fails if a new miss appears or a listed one starts to
pass, so this page cannot drift from the code. No input was changed to hide a miss.

- **MQ-9A Reaper** now misses on MTOW (+19 percent) and empty weight (+25); fuel (+20) only just passes, and installed power is
  167 percent high. (On 2026-12-20 a search fix, issue 689, moved the optimum 0.27 percent: the wing-loading search had
  fallen back to a grid point because the ceiling lift limit makes the design infeasible just beyond the best point.) Until 2026-12-20 the weights passed (within 4, 2 and 11 percent), but only because the propeller
  loiter was flown at the maximum L/D; Raymer p. 41 says a propeller loiter is most efficient at 0.866 of it, and with
  that correction the 23 h on-station loiter needs about 15 percent more exponent, which compounds to a much heavier
  aircraft. The earlier agreement was a compensating error, and the loiter sfc (0.23 1/h, an equivalent value taken
  from the class defaults) was not retuned to restore it. Checked against a published figure: the
  Wikipedia TPE331 page, citing the Honeywell TPE331-10 brochure (April 2006), lists 0.534 lb/(hp h) for the TPE331-10
  (the rating is not stated and is probably takeoff). Equivalent sfc is V c_bhp / (550 eta_p) (Raymer Eq. 6.15), so it
  depends on loiter speed. At 0.534 lb/(hp h), eta_p 0.8 and 112 kt it is 0.23 1/h, the value in the project file, but
  the 112 kt was our assumption and migflug.com (MQ-9 page, fetched 2026-12-20) says crews loiter at 150 to 170 kt, which
  would give about 0.31 to 0.35 1/h and make the weight misses larger, not smaller. The 0.23 1/h is therefore not
  confirmed by a published loiter speed, and the Honeywell brochure itself could not be fetched here. The sfc is not
  what removes the overshoot; see the weight breakdown in the next section for where it comes from.
  **Where the weight overshoot comes from** (2026-12-20, from the sized design): payload 726 kg (fixed by the input), fuel
  2179 kg (0.382 of MTOW; the published 4000 lb is 0.381, so the fuel fraction matches), wing 563 kg (46.9 m2 at
  12 kg/m2), engine 522 kg (1.79 MW installed) and other 1710 kg (the class default `fixed_fraction` 0.30). Empty weight
  is 0.490 of MTOW against the published 0.467. MTOW closes as payload / (1 - empty fraction - fuel fraction), so those
  2.3 points of empty fraction move MTOW from 4.8 t (10600 lb with the published empty fraction) to 5.7 t: the closure
  amplifies a 5 percent empty-weight difference into 20 percent. Two inputs drive the excess: the 50000 ft ceiling
  requirement sets a 47 m2 wing and 1.79 MW (2405 hp), against 900 hp published, and the class-default `fixed_fraction`
  and `wing_mass_per_area` are not fitted to this aircraft. The real wing area is not published (migflug.com: "General
  Atomics has never released a wing area for any Reaper"), so wing loading cannot be checked directly.
  Root cause of the power miss (unchanged): Root cause (checked by re-running the project with other ceilings): the ceiling requirement
  is the active constraint and fixes both wing loading and power, because no published stall or field requirement
  binds (the 5000 ft runway needs about a third of the power). The published ceiling is ambiguous, so the answer
  swings with it:

  | Ceiling (at 0.65 W0) | MTOW | Wing area | Power | Active constraint |
  |---|---|---|---|---|
  | 50000 ft (General Atomics MQ-9A page) | 12536 lb | not recomputed | 2402 hp | ceiling |
  | 45000 ft (General Atomics Block 5 datasheet) | 9251 lb | 291 ft2 | 1394 hp | ceiling |
  | 40000 ft | 7732 lb | 192 ft2 | 916 hp | ceiling |

  Published: MTOW 10500 lb, power 900 hp. The MTOW closeness at 50000 ft is therefore partly a coincidence of the
  ceiling choice, not evidence that the method is within 4 percent for this class. The model is consistent: the power
  follows from L/D, propeller efficiency and the turboprop pressure-ratio lapse at that altitude. A fair test needs a
  published wing area or stall speed, which neither the Air Force nor the manufacturer prints.
- **Raymer 737-800 fuel (-21 percent)** is the weight model, not the fuel model. The sized fuel fraction is 0.263 of takeoff
  weight, the published tank fraction 46,062/174,200 = 0.264, and the Roskam case gives 0.263 as well; the reserves and
  the Breguet fractions are the same in both cases. The Raymer regression predicts a takeoff weight 21 percent low, and
  fuel scales with it.
- **Empty-weight error band.** Across the benchmarks the statistical empty-weight fits came out 2 to 39 percent below the
  published empty weight and never above it (Raymer F-16 -2 percent, Roskam 737-800 -5, Roskam 777 -9, Raymer 737 -24,
  PC-12 on the Roskam regional turboprop row -26, Raymer 777 -39). A fit applied to the class it was built from is within about
  10 percent (6 percent for the 737-800 and F-16); a mismatched class or an extrapolation is 20 to 40 percent low. The editor states this band beside the weight model picker.
  Roskam's single-engine propeller row (Table 2.15, row 2) is available for piston and light turboprop aircraft; on the
  PC-12 it is 37 percent low on MTOW, worse than the regional turboprop row, because the PC-12 is heavier (pressurized, nine seats)
  than any row's data.
- **PC-12 PRO** gets wing area, installed power and fuel within tolerance, but MTOW is 16 percent low and empty weight 26
  percent low (about 19 percent against a plain empty weight of 6195 lb). Root cause: the nearest Roskam row
  (regional turboprop, chosen before the result was seen) gives an empty fraction of 0.57 against the PC-12's 0.64, and
  payload, fuel and empty weight must close. The Raymer general aviation single-engine row is for mostly piston
  aircraft and finds no feasible design for this mission.
- **777-200 with the Roskam fit** gets MTOW within 1 percent, empty weight 9 percent light and fuel within 2 percent,
  but wing area is 30 percent small and thrust 36 percent high. The published wing area is derived from span squared
  over aspect ratio (4598 ft2, 119 psf at the published MTOW); the sized wing loading is 171 psf, set by the
  class-default 7000 ft takeoff roll, which the library does not replace with a 777 figure. A short field length with a
  high wing loading also asks for more thrust, which is why the two misses go together. The first run of this file
  used the 737 sweep limit of 160 psf, which clipped the answer; the limit was raised to 250 psf, a grid change that
  does not depend on any published figure.
- **777-200 with Raymer Table 3.1** misses MTOW by 26 percent, empty weight by 39 percent, wing area by 49 percent and
  fuel by 25 percent: the same under-prediction as the 737-800 case, amplified at 5235 nmi. Use the Roskam model for
  transports.
- **Fitted airliner row** (61 turbofan airliners from `data/aircraft`, 737 and 777 held out, 7.4 percent rms). The 737-800
  comes out at MTOW -5 and empty weight -2 percent, against -21 and -24 with Raymer Table 3.1. The 777-200 improves from
  MTOW -26 and empty weight -39 percent to -12 and -23. The rest of the 777 miss is in the published figures: its empty
  fraction of 0.563 is 13 percent above the sample trend at that weight, and 545,000 lb less empty weight and payload
  leaves 175,475 lb of fuel, not the 201,500 lb tank capacity that the table compares with.
- **Torenbeek weight buildup** (empty weight built up from the configuration, see
  [weight models](../theory/weights.md)). Empty weight is -3 percent on the 737-800 and -2 percent on the 777-200, with
  takeoff weight -5 and +6 percent. The 777 wing area and thrust still miss, as with the other weight models, because
  those follow the field-length and climb requirements, several of which are class defaults.
- **T-46A** misses MTOW by 38 percent and empty weight by 48 percent with the class simple closure; fuel is within 7
  percent. The class closure builds the empty weight from a fixed fraction, 30 kg/m2 of wing and a 5.5 installed T/W; it comes
  out 48 percent light, so the generic structure allowance is too small for this airframe (pressurized cabin,
  ejection seats). The Raymer jet-trainer empty weight, tried first, finds no takeoff weight
  with payload left at the 1160 nmi ferry range, so it is not used. The library does not give the T-46A wing area or
  thrust.
- **Cases that could not be sourced.** A turboprop commuter, a business jet and a cargo transport were looked for.
  Roskam Part I Tables 2.4 to 2.12 hold MTOW, empty weight and fuel for such aircraft, but the OCR splits each table
  into separate unaligned columns and has no wing area or engine rating. Sadraey (Tables 4.4, 4.9, 8.2) and Kundu give
  wing area, power or MTOW per aircraft in separate tables, with no empty weight or requirements for the same type.
  None of them gives requirements and comparison figures for one aircraft in one place, so no case was added.

Earlier findings:

- The piston single (Cessna 172S, after the Textron correction: MTOW -4, empty weight -8, wing area -10 percent) and the fighter land within about 10 percent on weights, with power or thrust 4 to 11 percent away
  (the sized power is the sea-level shaft power the constraints demand; the real engine is chosen from a catalog).
- The 737-800 with the Roskam fit closes within 10 percent on weights and area (MTOW -7, empty weight -5, wing area
  -10 percent), thrust 14 percent high. With the independent Raymer regression it is 21 to 24 percent light on weights
  and area and fuel is 21 percent low, a documented miss (the 20 percent fuel tolerance), the same direction as the -10
  percent that Raymer shows for the 737-300 in [validation](validation.md), amplified through the sizing loop. Use the
  Roskam model, or calibrate, for transports. The audit of 2026-12-17 replaced the recalled 162 seats and 2935 nmi with the
  Boeing figures of 160 seats and 2800 nmi, and the 0.84 landing weight fraction with 144,000/174,200 = 0.827; this moved the
  Roskam weights from within 4 percent to within 10 percent.
- The 737 thrust follows the 41,000 ft ceiling requirement, so it scales with the takeoff weight that each weight model
  predicts (Raymer: 2 percent low, Roskam: 14 percent high).
- The fighter payload (1800 kg) and the 250 nmi radius are assumptions. A smaller payload or a longer radius does not
  close with the Raymer fighter regression, which is a known property of statistical empty-weight closure at fighter
  fuel fractions.
- The single parabolic polar cannot carry the supersonic drag rise, so the fighter benchmark uses the class_fighter
  `cdr` allowance of `examples/class_fighter.toml`.

## Adding a benchmark

1. Write `crates/acd-validation/benchmarks/<id>.toml` with public requirements only. Do not change inputs after a
   miss to make it pass; list the miss in `known_misses` and explain it on this page.
2. Add a `Case` to `crates/acd-validation/src/benchmark.rs` with each published figure, its source and status. Cite every figure: a book
   page (`book`), a public page with its URL and fetch date (`web`), or label it `assumed`. Never write a figure from memory;
   a test rejects "recalled" sources.
3. Run `acd benchmark <id>` and paste the Markdown into this page.
