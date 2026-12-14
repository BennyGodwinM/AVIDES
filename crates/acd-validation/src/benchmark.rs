//! End-to-end benchmarks: redesign real aircraft from their public requirements and compare the
//! sized result with the published aircraft (issue #194).
//!
//! Each [`Case`] couples a project file in `benchmarks/` (public requirements only: no published
//! weight, area, thrust or fuel figure is an input) with the published figures it is compared
//! against. A published figure has a source, a [`Status`] that says how far it has been checked,
//! and a tolerance. `acd benchmark` and `tests/benchmarks.rs` run the cases, print the table and
//! fail when a sized quantity falls outside its tolerance.
//!
//! Tolerances are per quantity: weights and wing area 15 percent (25 percent for the Raymer transport case, see its note), installed
//! thrust or power 25 percent (the generic lapse and the constraints that are not modelled move it
//! most), fuel 20 percent. They are loose on purpose: the technology factors of the project files
//! (drag polar, statistical empty weight, engine mass) are class defaults, not tuned to the
//! aircraft, so the table measures how well the generic method predicts a real design.
//!
//! The project files are embedded, so the command works from an installed binary.

use acd_core::solve::solve;
use acd_core::Project;
use std::fmt::Write as _;

const LB: f64 = 0.453_592_37;
const FT2: f64 = 0.092_903_04;
const LBF: f64 = 4.448_221_615_260_5;
const HP: f64 = 745.699_871_582_270_2;

/// Tolerance for takeoff weight, operating empty weight and wing area.
pub const TOL_WEIGHT_AREA: f64 = 0.15;
/// Tolerance for installed sea-level static thrust or power.
pub const TOL_PROPULSION: f64 = 0.25;
/// Tolerance for mission fuel against the published usable fuel.
pub const TOL_FUEL: f64 = 0.20;

/// How far a published figure has been checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Printed in a book under `/mnt/project-files/aircraft-app/books/` and read from it.
    Book,
    /// Standard public manufacturer or Jane's figure written from memory; not checked against the
    /// document in this repository. Treat as unverified until someone does.
    Unverified,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Book => "book",
            Status::Unverified => "unverified",
        }
    }
}

/// The sized quantities the benchmark compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantity {
    Mtow,
    Oew,
    WingArea,
    /// Installed sea-level static thrust (lbf), total of all engines.
    Thrust,
    /// Installed sea-level shaft power (hp).
    Power,
    Fuel,
}

impl Quantity {
    pub fn label(self) -> &'static str {
        match self {
            Quantity::Mtow => "MTOW",
            Quantity::Oew => "OEW",
            Quantity::WingArea => "Wing area",
            Quantity::Thrust => "Thrust",
            Quantity::Power => "Power",
            Quantity::Fuel => "Fuel",
        }
    }
    pub fn unit(self) -> &'static str {
        match self {
            Quantity::Mtow | Quantity::Oew | Quantity::Fuel => "lb",
            Quantity::WingArea => "ft2",
            Quantity::Thrust => "lbf",
            Quantity::Power => "hp",
        }
    }
    fn default_tolerance(self) -> f64 {
        match self {
            Quantity::Mtow | Quantity::Oew | Quantity::WingArea => TOL_WEIGHT_AREA,
            Quantity::Thrust | Quantity::Power => TOL_PROPULSION,
            Quantity::Fuel => TOL_FUEL,
        }
    }
}

/// One published figure of the real aircraft.
pub struct Published {
    pub quantity: Quantity,
    pub value: f64,
    pub source: &'static str,
    pub status: Status,
}

/// One public requirement that went into the project file.
pub struct Requirement {
    pub what: &'static str,
    pub value: &'static str,
    pub source: &'static str,
    pub status: Status,
}

/// A real aircraft to redesign.
pub struct Case {
    pub id: &'static str,
    pub name: &'static str,
    /// Embedded project file (`benchmarks/<id>.toml`).
    pub project: &'static str,
    /// Why the sized empty weight is or is not an independent check.
    pub note: &'static str,
    /// Tolerance for MTOW, OEW and wing area. [`TOL_WEIGHT_AREA`] unless the case documents a
    /// known bias of its weight model (only `b737_raymer`).
    pub weight_area_tol: f64,
    pub requirements: &'static [Requirement],
    pub published: &'static [Published],
    /// Published quantities deliberately not compared, with the reason.
    pub not_compared: &'static [(&'static str, &'static str)],
}

const fn req(
    what: &'static str,
    value: &'static str,
    source: &'static str,
    status: Status,
) -> Requirement {
    Requirement {
        what,
        value,
        source,
        status,
    }
}

const fn publ(quantity: Quantity, value: f64, source: &'static str, status: Status) -> Published {
    Published {
        quantity,
        value,
        source,
        status,
    }
}

use Quantity as Q;
use Status::{Book, Unverified};

const C172_SRC: &str = "Textron Aviation Cessna 172S Skyhawk SP specification (recalled)";
const B737_SRC: &str = "Boeing 737-800 airport planning data (recalled)";
const F16_SRC: &str = "Jane's All the World's Aircraft, F-16A (recalled)";
const CLASS_DEFAULT: &str = "class default of examples/class_*.toml, not a published figure";

pub const CASES: &[Case] = &[
    Case {
        id: "c172",
        name: "Cessna 172S Skyhawk SP (piston single)",
        project: include_str!("../benchmarks/c172.toml"),
        note: "Simple weight closure (class_light defaults); no statistical model, no fitted data.",
        weight_area_tol: TOL_WEIGHT_AREA,
        requirements: &[
            req("Range", "640 nmi, 45 min reserve", C172_SRC, Unverified),
            req("Cruise", "124 kt at 8000 ft", C172_SRC, Unverified),
            req("Takeoff ground roll", "960 ft", C172_SRC, Unverified),
            req("Landing ground roll", "575 ft", C172_SRC, Unverified),
            req("Stall, flaps up", "53 kt", C172_SRC, Unverified),
            req("Rate of climb", "730 ft/min at sea level", C172_SRC, Unverified),
            req("Service ceiling", "14000 ft", C172_SRC, Unverified),
            req(
                "Payload",
                "568 lb (useful load 887 lb less 318 lb usable fuel)",
                "derived from the figures in this table",
                Unverified,
            ),
        ],
        published: &[
            publ(Q::Mtow, 2_550.0, C172_SRC, Unverified),
            publ(Q::Oew, 1_663.0, "same, standard empty weight (varies with equipment)", Unverified),
            publ(Q::WingArea, 174.0, C172_SRC, Unverified),
            publ(Q::Power, 180.0, "same, Lycoming IO-360-L2A 180 hp", Unverified),
            publ(Q::Fuel, 318.0, "same, 53 US gal usable at 6.0 lb/gal", Unverified),
        ],
        not_compared: &[],
    },
    Case {
        id: "b737",
        name: "Boeing 737-800, Roskam empty weight (fit check)",
        project: include_str!("../benchmarks/b737.toml"),
        note: "Roskam Table 2.15 was fitted to data that include the 737-300, so the empty weight is a fit check, not independent.",
        weight_area_tol: TOL_WEIGHT_AREA,
        requirements: &[
            req("Payload", "162 passengers x (175 + 30) lb = 33210 lb", "Roskam Part I Table 2.18 passenger weight; 162-seat layout recalled from Boeing", Unverified),
            req("Range", "2935 nmi", B737_SRC, Unverified),
            req("Cruise", "Mach 0.785 at 35000 ft", B737_SRC, Unverified),
            req("Service ceiling", "41000 ft, 300 ft/min at Mach 0.785, 0.8 W0", "ceiling recalled from Boeing; 0.8 W0 is an assumption", Unverified),
            req("Landing stall speed", "108 kt (approach 140 kt / 1.3), 0.84 W0", "recalled from Boeing; 0.84 W0 is MLW/MTOW recalled", Unverified),
            req("Takeoff roll", "7000 ft", CLASS_DEFAULT, Unverified),
            req("Landing roll", "4500 ft", CLASS_DEFAULT, Unverified),
            req("Initial climb", "2500 ft/min", CLASS_DEFAULT, Unverified),
        ],
        published: &[
            publ(Q::Mtow, 174_200.0, B737_SRC, Unverified),
            publ(Q::Oew, 91_300.0, "same, typical operating empty weight", Unverified),
            publ(Q::WingArea, 1_341.0, "same, 124.6 m2", Unverified),
            publ(Q::Thrust, 52_600.0, "same, 2 x CFM56-7B26 at 26300 lbf (B24 to B27 ratings are offered)", Unverified),
            publ(Q::Fuel, 46_063.0, "same, 6875 US gal at 6.7 lb/gal tank capacity", Unverified),
        ],
        not_compared: &[],
    },
    Case {
        id: "b737_raymer",
        name: "Boeing 737-800, Raymer empty weight (independent)",
        project: include_str!("../benchmarks/b737_raymer.toml"),
        note: "Raymer Table 3.1 comes from a different data set than Roskam's, so this is the external check. It under-predicts transport empty weight (the residuals in docs/about/validation.md show -10 percent for the 737-300), and that bias carries into MTOW and wing area, so this case uses 25 percent for weights and wing area instead of 15 percent.",
        weight_area_tol: 0.25,
        requirements: &[
            req("Payload", "162 passengers x (175 + 30) lb = 33210 lb", "Roskam Part I Table 2.18 passenger weight; 162-seat layout recalled from Boeing", Unverified),
            req("Range", "2935 nmi", B737_SRC, Unverified),
            req("Cruise", "Mach 0.785 at 35000 ft", B737_SRC, Unverified),
            req("Service ceiling", "41000 ft, 300 ft/min at Mach 0.785, 0.8 W0", "ceiling recalled from Boeing; 0.8 W0 is an assumption", Unverified),
            req("Landing stall speed", "108 kt (approach 140 kt / 1.3), 0.84 W0", "recalled from Boeing; 0.84 W0 is MLW/MTOW recalled", Unverified),
            req("Takeoff roll", "7000 ft", CLASS_DEFAULT, Unverified),
            req("Landing roll", "4500 ft", CLASS_DEFAULT, Unverified),
            req("Initial climb", "2500 ft/min", CLASS_DEFAULT, Unverified),
        ],
        published: &[
            publ(Q::Mtow, 174_200.0, B737_SRC, Unverified),
            publ(Q::Oew, 91_300.0, "same, typical operating empty weight", Unverified),
            publ(Q::WingArea, 1_341.0, "same, 124.6 m2", Unverified),
            publ(Q::Thrust, 52_600.0, "same, 2 x CFM56-7B26 at 26300 lbf (B24 to B27 ratings are offered)", Unverified),
            publ(Q::Fuel, 46_063.0, "same, 6875 US gal at 6.7 lb/gal tank capacity", Unverified),
        ],
        not_compared: &[],
    },
    Case {
        id: "f16",
        name: "General Dynamics F-16A (fighter, clean)",
        project: include_str!("../benchmarks/f16.toml"),
        note: "Raymer Table 3.1 jet-fighter empty weight (a different data set than the Roskam table the weights come from).",
        weight_area_tol: TOL_WEIGHT_AREA,
        requirements: &[
            req("Maximum Mach", "2.0 at 40000 ft", F16_SRC, Unverified),
            req("Service ceiling", "50000 ft", F16_SRC, Unverified),
            req("Takeoff roll", "1500 ft", "assumed typical clean takeoff roll, not a published figure", Unverified),
            req("Landing roll", "2500 ft", "assumed", Unverified),
            req("Sustained turn", "5 g at Mach 0.9, 30000 ft", "assumed class default of class_fighter.toml", Unverified),
            req("Mission", "250 nmi radius at Mach 0.85, 20 min reserve", "assumed design radius; published radii depend on the loadout", Unverified),
            req("Payload", "1800 kg: pilot, M61 gun and ammunition, 2 AIM-9, 2 AIM-120", "rounded estimate of the stores weights", Unverified),
        ],
        published: &[
            publ(Q::Mtow, 23_810.0, "Roskam Part I Table 2.11, clean takeoff weight", Book),
            publ(Q::Oew, 15_586.0, "Roskam Part I Table 2.11, empty weight", Book),
            publ(Q::WingArea, 300.0, F16_SRC, Unverified),
            publ(Q::Thrust, 23_830.0, "same, Pratt & Whitney F100-PW-200 with afterburner", Unverified),
        ],
        not_compared: &[(
            "Fuel",
            "published internal fuel of about 6970 lb sets the ferry range, not the 250 nmi radius mission, so the comparison would test the radius assumption",
        )],
    },
];

/// One row of the comparison table.
pub struct Row {
    pub quantity: Quantity,
    pub published: f64,
    pub sized: f64,
    /// `(sized - published) / published`.
    pub error: f64,
    pub tolerance: f64,
    pub pass: bool,
    pub source: &'static str,
    pub status: Status,
}

pub struct Report {
    pub case: &'static Case,
    pub rows: Vec<Row>,
}

impl Report {
    pub fn pass(&self) -> bool {
        self.rows.iter().all(|r| r.pass)
    }

    /// Plain-text table for the terminal.
    pub fn text(&self) -> String {
        let mut s = format!("{}\n", self.case.name);
        s += "  quantity      published       AVIDES    error    tol  result\n";
        for r in &self.rows {
            let _ = writeln!(
                s,
                "  {:<10} {:>9.0} {:<3} {:>9.0} {:<3} {:>+7.1}% {:>5.0}%  {}",
                r.quantity.label(),
                r.published,
                r.quantity.unit(),
                r.sized,
                r.quantity.unit(),
                r.error * 100.0,
                r.tolerance * 100.0,
                if r.pass { "pass" } else { "FAIL" }
            );
        }
        for (q, why) in self.case.not_compared {
            let _ = writeln!(s, "  {q:<10} not compared: {why}");
        }
        s
    }

    /// Markdown tables (requirements and comparison) for the user guide.
    pub fn markdown(&self) -> String {
        let c = self.case;
        let mut s = format!(
            "### {}\n\nProject file: `crates/acd-validation/benchmarks/{}.toml`. {}\n\n",
            c.name, c.id, c.note
        );
        s += "Requirements given to AVIDES:\n\n| Requirement | Value | Source | Status |\n|---|---|---|---|\n";
        for r in c.requirements {
            let _ = writeln!(
                s,
                "| {} | {} | {} | {} |",
                r.what,
                r.value,
                r.source,
                r.status.label()
            );
        }
        s += "\nComparison:\n\n| Quantity | Published | AVIDES | Error | Tolerance | Result | Source | Status |\n|---|---|---|---|---|---|---|---|\n";
        for r in &self.rows {
            let _ = writeln!(
                s,
                "| {} | {:.0} {} | {:.0} {} | {:+.1}% | {:.0}% | {} | {} | {} |",
                r.quantity.label(),
                r.published,
                r.quantity.unit(),
                r.sized,
                r.quantity.unit(),
                r.error * 100.0,
                r.tolerance * 100.0,
                if r.pass { "pass" } else { "FAIL" },
                r.source,
                r.status.label()
            );
        }
        for (q, why) in c.not_compared {
            let _ = writeln!(s, "| {q} | not compared | | | | | {why} | |");
        }
        s
    }
}

/// Size one case and compare it with the published aircraft.
pub fn run(case: &'static Case) -> Result<Report, String> {
    let p = Project::from_toml(case.project).map_err(|e| format!("{}: {e}", case.id))?;
    let sol = solve(&p);
    let d = sol
        .design
        .as_ref()
        .ok_or_else(|| format!("{}: no feasible design ({})", case.id, sol.notes.join("; ")))?;
    let rows = case
        .published
        .iter()
        .map(|b| {
            let sized = match b.quantity {
                Quantity::Mtow => d.sized.w0 / LB,
                Quantity::Oew => d.sized.empty / LB,
                Quantity::WingArea => d.wing_area / FT2,
                Quantity::Thrust => d.installed / LBF,
                Quantity::Power => d.installed / HP,
                Quantity::Fuel => d.sized.fuel / LB,
            };
            let error = (sized - b.value) / b.value;
            let tolerance = match b.quantity {
                Quantity::Mtow | Quantity::Oew | Quantity::WingArea => case.weight_area_tol,
                q => q.default_tolerance(),
            };
            Row {
                quantity: b.quantity,
                published: b.value,
                sized,
                error,
                tolerance,
                pass: error.abs() <= tolerance,
                source: b.source,
                status: b.status,
            }
        })
        .collect();
    Ok(Report { case, rows })
}

pub fn find(id: &str) -> Option<&'static Case> {
    CASES.iter().find(|c| c.id == id)
}
