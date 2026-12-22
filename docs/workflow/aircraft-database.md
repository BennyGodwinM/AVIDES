# Historical aircraft database

(aircraft-database)=

The **Aircraft database** tab, the `acd fleet` command and the crate `acd-fleet` put about 1,980
historical aircraft next to your design. Designers have always sized new aircraft against old ones: the
typical wing loading, thrust-to-weight ratio and empty-weight fraction of a class are the first sanity
check on any constraint diagram (Raymer Ch. 3 and 5, Roskam Part I Ch. 2 and 3, Nicolai Ch. 3).

```{warning}
The numbers are **approximate**. They are read from public aircraft infoboxes that cite manufacturer and
operator data. Weights and areas differ between variants and over a type's life, and a few entries
mix variants. Verify against the manufacturer's data before relying on any value.
```

```{figure} /_static/screenshots/ui-fleet.png
:alt: The Aircraft database tab
:class: screenshot

The Aircraft database tab on the lightweight fighter example: fighters, We/W0 against W0 on log axes, the fit with
its 95 percent band, and the design (star) with its percentiles.
```

## What is in it

`data/aircraft/aircraft.toml` holds one `[[aircraft]]` table per aircraft: a stable `id`, display name,
class, propulsion kind (piston, turboprop, turbojet, turbofan, turboshaft, other), first-flight year when
known, and in SI units the take-off mass, empty mass, wing area, span, length, engine count, thrust or
power per engine (static, sea level, dry), speeds, range, ceiling, rotor diameter and disc area. Every
entry has a `source` naming the article and revision it was read from.

| Class | Aircraft | Examples |
|---|---|---|
| General aviation, single and twin | 61 | Cessna 172, Piper PA-28, Beechcraft Baron |
| Turboprop | 21 | Beechcraft 1900, Saab 340, PC-9 |
| Business jet | 25 | Learjet 35, Gulfstream G200 |
| Airliner | 22 | DC-3, Boeing 727, Concorde |
| Transport and patrol | 28 | C-130, C-5, P-3 |
| Bomber | 19 | B-52, Vulcan, B-17 |
| Fighter and attack | 119 | F-16, MiG-21, Spitfire |
| Trainer | 25 | T-38, Hawk, T-6 |
| UAV | 4 | MQ-1 Predator (few public infoboxes give a wing area) |
| Glider | 22 | ASK 21, ASW 27 |
| Seaplane and amphibian | 31 | PBY Catalina, DHC-5 |
| Helicopter | 66 | UH-60, Mi-8, Bell 206 |
| Tiltrotor and jet VTOL | 8 | V-22, XV-15, Do 31 |

Entries that lack take-off mass or wing area (disc area for rotorcraft) are left out, together with
records known to be wrong (for example a Boeing 767 whose thrust was recorded in the wrong unit) and
records outside sanity limits on wing loading, thrust-to-weight, power-to-weight, disc loading or empty
fraction. The reason for every omission is in `tools/aircraft_db/build_report.txt`; a field whose value
is implausible but whose mass and area are fine (for example an empty weight equal to gross weight)
is blanked rather than the whole aircraft dropped.

## Derived quantities

| Quantity | Definition |
|---|---|
| W/S | `W0 g / S` (N/m2) |
| T/W | total static thrust over `W0 g` (dry) |
| P/W | total shaft power over `W0 g` (W/N, the unit of the constraint diagram for propeller aircraft) |
| We/W0 | empty mass over take-off mass |
| Disc loading | `W0 g / A_disc` (N/m2) |

## The tab

Choose classes (colour and marker shape identify them), propulsion, first-flight years and a search
text on the left. **Quick plots** sets the axes for the usual comparisons: We/W0 against W0, We
against W0, T/W or P/W against W/S, span against area, W/S or T/W against maximum speed, disc loading
against W0. Any two quantities can be plotted, on linear or logarithmic axes. Hovering a point shows the
aircraft's numbers and source; clicking pins the full details under the plot. Your open design is the
star.

The **fit** is a least-squares line through the shown aircraft, straight on the chosen axes, so with both axes
logarithmic it is the power law `y = a x^b` of Raymer's Table 3.1 and Roskam's `log10 W0 = A + B log10 We`.
The shaded **95 percent band** is the prediction band for a new aircraft. The line shows R2, the
residual sigma (in natural-log units on a log axis, so 0.1 means about 10 percent) and how many sigma your
design is from the fit.

**Where my design sits** gives the percentile and a verdict for take-off mass, wing loading, thrust or power
loading, empty fraction and wing area among the selected aircraft. With no class selected the peers are all
fixed-wing aircraft with the same engine kind.

## On the diagram and the Buildup tab

Tick **Historical aircraft** above the constraint diagram and pick a class (by default fighters for a jet
project, light singles for a propeller project) to see real aircraft as translucent points at their wing loading
and thrust-to-weight (or power-to-weight) ratio. Only points inside the plot window are drawn, so the overlay never
rescales the diagram; the legend says how many of the class are shown, and hovering a point names the aircraft and its
source. The thrust and power values are the dry static ratings at take-off weight, so compare them with your
design point as a guide, not as a limit.

The **Design vs historical aircraft** card on the Buildup tab gives the percentile and verdict of the sized design
for take-off mass, wing loading, thrust or power loading, empty fraction and wing area, against one class or all
fixed-wing aircraft with the same engine type.

```{figure} /_static/screenshots/ui-diagram-overlay.png
:alt: The constraint diagram with historical fighters as translucent points
:class: screenshot

Historical fighters on the constraint diagram of the example project.
```

## Command line

```console
$ acd fleet list --class fighter --year-min 1970 --sort tw
$ acd fleet stats
$ acd fleet regress --class fighter --x w0 --y wefrac --at 20000
$ acd fleet check examples/fighter.toml --class fighter
```

`list` prints loadings per aircraft (`--sources` adds the source line). `stats` prints the 10th, 50th and
90th percentiles of W/S, T/W, P/W and We/W0 per class. `regress` fits `--y` against `--x` (metric ids:
`w0 we s b ws tw pw wefrac dl ar vmax vcruise range year`), log-log unless `--linear`, and with `--at`
prints the fit and its 95 percent band at that x (SI units). `check` solves the project and prints its
percentile among the selected aircraft.

## Checking the data

`tools/aircraft_db/spot_checks.md` compares 31 well-known aircraft with independent figures (type
certificate and manufacturer data as widely quoted, and Roskam Part I Tables 2.9). Most agree to a few
tenths of a percent; the others are variant differences, for example the database's Boeing 737 is the
-100/-200 family at 58.1 t while Roskam's 737-200 is 52.4 t, and the V-22 entry uses the typical mission
weight rather than the 23.9 t vertical-take-off maximum.

The fits also reproduce the trends in Raymer's Table 3.1: for fighters the database gives
`We/W0 = 1.88 W0^-0.129` (W0 in kg; Raymer: 2.11 and -0.13), for trainers -0.12 (Raymer -0.10) and for
jet airliners and business jets -0.075 (Raymer, jet transport: -0.06).

## Sources and licence

The numbers were read from Wikipedia's aircraft infoboxes (the "Aircraft specs" template), which cite
manufacturer and operator data and Jane's-type handbooks. Wikipedia text is licensed under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/); each entry names its article and revision id
(`source = "Wikipedia '<title>' rev <id> ..."`), which is the attribution. If you redistribute the data file, keep
that attribution and share the data under the same licence: the MIT licence of AVIDES does not cover it.

Each record carries a `licence` (`CC-BY-SA-4.0`, `US-government-work` or `cited-facts`) and `rights` field; the
**Sources and licences** section above the table counts them, and the selected aircraft shows its own.

## Fit quality

Under the plot each fit shows the number of aircraft, R2, the root mean square percentage error (RMSPE), the worst
single error and the range of x it was fitted over. When your design is outside that range the tab says so: the line
there is an extrapolation. `acd fleet regress` prints the same figures. Entries can also be added by hand from books; give the citation in `source`. Hand-added entries so far: 37 jet airliner variants from Jenkinson, Simpkin and Rhodes, *Civil Jet Aircraft Design*, Data A tables 1 to 7 (the book's Elsevier companion site), and 11 UAVs plus one eVTOL from USAF, Navy and manufacturer data sheets (URL and access date in `source`).

Entries added in the 2026-12 expansion were found through Wikipedia's aircraft categories and pass a quality
gate: first flight 1945 or later (older curated entries are kept), mass, wing area (disc area for rotorcraft),
empty weight and an engine rating all present, and ultralight and light-sport types below 450 kg are left out
(below the FAR 23 design range). Missing fields stay blank, never estimated. UAV, VTOL and tilt-wing entries may have a blank wing area, because public data sheets rarely give it, so they appear in weight, thrust and range plots but not in wing-loading plots. UAV (22) and VTOL (5) stay thin. The infobox values are not re-checked
against FAA/EASA type certificate data sheets; `tools/aircraft_db/spot_checks.md` compares about 30 types with
independent references.

## Rebuilding

```console
$ python tools/aircraft_db/fetch_wikipedia.py tools/aircraft_db/titles.txt cache/
$ python tools/aircraft_db/build_db.py tools/aircraft_db/titles.txt cache/ tools/aircraft_db/raw_wikipedia.json
$ python tools/aircraft_db/make_toml.py tools/aircraft_db/raw_wikipedia.json tools/aircraft_db/book_entries.json data/aircraft/aircraft.toml tools/aircraft_db/build_report.txt
$ python tools/aircraft_db/spot_check.py data/aircraft/aircraft.toml > tools/aircraft_db/spot_checks.md
```
