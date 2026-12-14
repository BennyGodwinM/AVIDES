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
- **Status** says how far each published figure has been checked. `book` means it was read from a book in the project
  library (Roskam Part I Table 2.11). `unverified` means a standard public manufacturer or Jane's figure written from
  memory that has not been checked against the manufacturer document in this repository. Treat every `unverified` figure
  as a claim to confirm before relying on it, and fix the table if one is wrong.
- **Fuel** is compared with the published usable or tank fuel, which is the design-range fuel only when the published range
  is the maximum-fuel range (Cessna 172S, 737-800). It is not compared for the fighter, whose internal fuel sets a ferry
  range that is not one of the requirements given.
- **Independence.** Empty weight of the 737-800 is sized twice: with Roskam Table 2.15, which was fitted to data that
  include the 737-300 (a fit check), and with Raymer Table 3.1, a different data set (the external check). The F-16A
  uses Raymer; its published MTOW and OEW come from the Roskam Table 2.11 data that the Roskam fit uses, so they are
  independent of the Raymer model.

## Results

### Cessna 172S Skyhawk SP (piston single)

Project file: `crates/acd-validation/benchmarks/c172.toml`. Simple weight closure (class_light defaults); no statistical model, no fitted data.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Range | 640 nmi, 45 min reserve | Textron Aviation Cessna 172S Skyhawk SP specification (recalled) | unverified |
| Cruise | 124 kt at 8000 ft | Textron Aviation Cessna 172S Skyhawk SP specification (recalled) | unverified |
| Takeoff ground roll | 960 ft | Textron Aviation Cessna 172S Skyhawk SP specification (recalled) | unverified |
| Landing ground roll | 575 ft | Textron Aviation Cessna 172S Skyhawk SP specification (recalled) | unverified |
| Stall, flaps up | 53 kt | Textron Aviation Cessna 172S Skyhawk SP specification (recalled) | unverified |
| Rate of climb | 730 ft/min at sea level | Textron Aviation Cessna 172S Skyhawk SP specification (recalled) | unverified |
| Service ceiling | 14000 ft | Textron Aviation Cessna 172S Skyhawk SP specification (recalled) | unverified |
| Payload | 568 lb (useful load 887 lb less 318 lb usable fuel) | derived from the figures in this table | unverified |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 2550 lb | 2463 lb | -3.4% | 15% | pass | Textron Aviation Cessna 172S Skyhawk SP specification (recalled) | unverified |
| OEW | 1663 lb | 1535 lb | -7.7% | 15% | pass | same, standard empty weight (varies with equipment) | unverified |
| Wing area | 174 ft2 | 185 ft2 | +6.3% | 15% | pass | Textron Aviation Cessna 172S Skyhawk SP specification (recalled) | unverified |
| Power | 180 hp | 153 hp | -15.1% | 25% | pass | same, Lycoming IO-360-L2A 180 hp | unverified |
| Fuel | 318 lb | 359 lb | +12.9% | 20% | pass | same, 53 US gal usable at 6.0 lb/gal | unverified |

### Boeing 737-800, Roskam empty weight (fit check)

Project file: `crates/acd-validation/benchmarks/b737.toml`. Roskam Table 2.15 was fitted to data that include the 737-300, so the empty weight is a fit check, not independent.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Payload | 162 passengers x (175 + 30) lb = 33210 lb | Roskam Part I Table 2.18 passenger weight; 162-seat layout recalled from Boeing | unverified |
| Range | 2935 nmi | Boeing 737-800 airport planning data (recalled) | unverified |
| Cruise | Mach 0.785 at 35000 ft | Boeing 737-800 airport planning data (recalled) | unverified |
| Service ceiling | 41000 ft, 300 ft/min at Mach 0.785, 0.8 W0 | ceiling recalled from Boeing; 0.8 W0 is an assumption | unverified |
| Landing stall speed | 108 kt (approach 140 kt / 1.3), 0.84 W0 | recalled from Boeing; 0.84 W0 is MLW/MTOW recalled | unverified |
| Takeoff roll | 7000 ft | class default of examples/class_*.toml, not a published figure | unverified |
| Landing roll | 4500 ft | class default of examples/class_*.toml, not a published figure | unverified |
| Initial climb | 2500 ft/min | class default of examples/class_*.toml, not a published figure | unverified |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 174200 lb | 169860 lb | -2.5% | 15% | pass | Boeing 737-800 airport planning data (recalled) | unverified |
| OEW | 91300 lb | 90561 lb | -0.8% | 15% | pass | same, typical operating empty weight | unverified |
| Wing area | 1341 ft2 | 1290 ft2 | -3.8% | 15% | pass | same, 124.6 m2 | unverified |
| Thrust | 52600 lbf | 63129 lbf | +20.0% | 25% | pass | same, 2 x CFM56-7B26 at 26300 lbf (B24 to B27 ratings are offered) | unverified |
| Fuel | 46063 lb | 46091 lb | +0.1% | 20% | pass | same, 6875 US gal at 6.7 lb/gal tank capacity | unverified |

### Boeing 737-800, Raymer empty weight (independent)

Project file: `crates/acd-validation/benchmarks/b737_raymer.toml`. Raymer Table 3.1 comes from a different data set than Roskam's, so this is the external check. It under-predicts transport empty weight (the residuals in docs/about/validation.md show -10 percent for the 737-300), and that bias carries into MTOW and wing area, so this case uses 25 percent for weights and wing area instead of 15 percent.

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Payload | 162 passengers x (175 + 30) lb = 33210 lb | Roskam Part I Table 2.18 passenger weight; 162-seat layout recalled from Boeing | unverified |
| Range | 2935 nmi | Boeing 737-800 airport planning data (recalled) | unverified |
| Cruise | Mach 0.785 at 35000 ft | Boeing 737-800 airport planning data (recalled) | unverified |
| Service ceiling | 41000 ft, 300 ft/min at Mach 0.785, 0.8 W0 | ceiling recalled from Boeing; 0.8 W0 is an assumption | unverified |
| Landing stall speed | 108 kt (approach 140 kt / 1.3), 0.84 W0 | recalled from Boeing; 0.84 W0 is MLW/MTOW recalled | unverified |
| Takeoff roll | 7000 ft | class default of examples/class_*.toml, not a published figure | unverified |
| Landing roll | 4500 ft | class default of examples/class_*.toml, not a published figure | unverified |
| Initial climb | 2500 ft/min | class default of examples/class_*.toml, not a published figure | unverified |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 174200 lb | 144385 lb | -17.1% | 25% | pass | Boeing 737-800 airport planning data (recalled) | unverified |
| OEW | 91300 lb | 71998 lb | -21.1% | 25% | pass | same, typical operating empty weight | unverified |
| Wing area | 1341 ft2 | 1097 ft2 | -18.2% | 25% | pass | same, 124.6 m2 | unverified |
| Thrust | 52600 lbf | 53661 lbf | +2.0% | 25% | pass | same, 2 x CFM56-7B26 at 26300 lbf (B24 to B27 ratings are offered) | unverified |
| Fuel | 46063 lb | 39179 lb | -14.9% | 20% | pass | same, 6875 US gal at 6.7 lb/gal tank capacity | unverified |

### General Dynamics F-16A (fighter, clean)

Project file: `crates/acd-validation/benchmarks/f16.toml`. Raymer Table 3.1 jet-fighter empty weight (a different data set than the Roskam table the weights come from).

Requirements given to AVIDES:

| Requirement | Value | Source | Status |
|---|---|---|---|
| Maximum Mach | 2.0 at 40000 ft | Jane's All the World's Aircraft, F-16A (recalled) | unverified |
| Service ceiling | 50000 ft | Jane's All the World's Aircraft, F-16A (recalled) | unverified |
| Takeoff roll | 1500 ft | assumed typical clean takeoff roll, not a published figure | unverified |
| Landing roll | 2500 ft | assumed | unverified |
| Sustained turn | 5 g at Mach 0.9, 30000 ft | assumed class default of class_fighter.toml | unverified |
| Mission | 250 nmi radius at Mach 0.85, 20 min reserve | assumed design radius; published radii depend on the loadout | unverified |
| Payload | 1800 kg: pilot, M61 gun and ammunition, 2 AIM-9, 2 AIM-120 | rounded estimate of the stores weights | unverified |

Comparison:

| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |
|---|---|---|---|---|---|---|---|
| MTOW | 23810 lb | 23570 lb | -1.0% | 15% | pass | Roskam Part I Table 2.11, clean takeoff weight | book |
| OEW | 15586 lb | 15243 lb | -2.2% | 15% | pass | Roskam Part I Table 2.11, empty weight | book |
| Wing area | 300 ft2 | 272 ft2 | -9.4% | 15% | pass | Jane's All the World's Aircraft, F-16A (recalled) | unverified |
| Thrust | 23830 lbf | 26538 lbf | +11.4% | 25% | pass | same, Pratt & Whitney F100-PW-200 with afterburner | unverified |
| Fuel | not compared | | | | | published internal fuel of about 6970 lb sets the ferry range, not the 250 nmi radius mission, so the comparison would test the radius assumption | |


## Reading the results

- The piston single and the fighter land within about 10 percent on weights, with power or thrust 11 to 15 percent away
  (the sized power is the sea-level shaft power the constraints demand; the real engine is chosen from a catalog).
- The 737-800 with the Roskam fit closes within 4 percent on weights and area. With the independent Raymer regression
  it is 17 to 21 percent light, the same direction as the -10 percent that Raymer shows for the 737-300 in
  [validation](validation.md), amplified through the sizing loop. Use the Roskam model, or calibrate, for transports.
- The 737 thrust is 20 percent high with the Roskam fit and within 2 percent with Raymer: thrust follows the 41,000 ft
  ceiling requirement, so it scales with the takeoff weight that each weight model predicts.
- The fighter payload (1800 kg) and the 250 nmi radius are assumptions. A smaller payload or a longer radius does not
  close with the Raymer fighter regression, which is a known property of statistical empty-weight closure at fighter
  fuel fractions.
- The single parabolic polar cannot carry the supersonic drag rise, so the fighter benchmark uses the class_fighter
  `cdr` allowance of `examples/class_fighter.toml`.

## Adding a benchmark

1. Write `crates/acd-validation/benchmarks/<id>.toml` with public requirements only.
2. Add a `Case` to `crates/acd-validation/src/benchmark.rs` with each published figure, its source and status. Prefer
   figures printed in the books under the project library; mark everything else `Unverified`.
3. Run `acd benchmark <id>` and paste the Markdown into this page.
