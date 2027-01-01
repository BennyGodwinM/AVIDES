//! Detail strength checks (`[detail_checks]`): column and crippling, fastened joint, lug and pin,
//! hole, bonded joint, sandwich panel, composite ply, fatigue and crack growth. Each is a hand-check of one part under typed-in ultimate
//! loads. Report-only: nothing here
//! changes the sized aircraft. Stored units are mm, MPa, GPa and kN.
//!
//! Sources: AFFDL-TR-69-42, Stress Analysis Manual (1969), Table 2-1 and Eqs. 2-10, 2-26, 2-28
//! (columns and crippling) and 9-1 to 9-15 (lugs); 14 CFR 25.625 (fitting factor). Hole: the
//! finite-width factor 3.00 - 3.13x + 3.66x^2 - 1.53x^3 (Roark Table 17.1, case 7a; agrees with
//! Heywood's 2 + (1 - x)^3). Bonded joint: elastic shear lag (Volkersen). Sandwich wrinkling: NASA
//! CR-1457 Eqs. 2.2-5 (solid or foam core, Q = 0.50) and 2.2-14 (honeycomb). Ply: maximum stress
//! and Tsai-Hill. Fatigue: Basquin curve, Goodman mean stress, Palmgren-Miner sum. Crack growth:
//! da/dN = C dK^m / (1 - R)^p, integrated from the starting crack to the critical one.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

/// What a mode's strength is measured in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// kN.
    Force,
    /// MPa.
    Stress,
    /// Load per unit width, N/mm (kN/m).
    LineLoad,
    /// A life or interval, in flights or cycles.
    Count,
}

/// Margin of safety of one failure mode. `strength` is what the part carries in that mode: a load,
/// a load per unit width or an allowable stress, as `unit` says.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Mode {
    pub mode: &'static str,
    pub strength: f64,
    pub unit: Unit,
    pub ms: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct CheckResult {
    /// Smallest margin first.
    pub modes: Vec<Mode>,
    /// Things that make the numbers less trustworthy, in plain words.
    pub warnings: Vec<String>,
}

impl CheckResult {
    /// Modes that share one demand: `demand_kn` is the applied ultimate load times any factor.
    fn new(strengths: &[(&'static str, f64)], demand_kn: f64, warnings: Vec<String>) -> Self {
        let modes = strengths
            .iter()
            .map(|&(mode, strength)| Mode::new(mode, strength, demand_kn, Unit::Force))
            .collect();
        Self::sorted(modes, warnings)
    }

    fn sorted(mut modes: Vec<Mode>, warnings: Vec<String>) -> Self {
        modes.sort_by(|a, b| a.ms.total_cmp(&b.ms));
        Self { modes, warnings }
    }
}

impl Mode {
    fn new(mode: &'static str, strength: f64, demand: f64, unit: Unit) -> Self {
        Self {
            mode,
            strength,
            unit,
            ms: strength / demand - 1.0,
        }
    }
}

/// How the edges of the angle's legs are held (AFFDL-TR-69-42 Fig. 2-70).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgesFree {
    #[default]
    Two,
    One,
    None,
}

impl EdgesFree {
    pub fn ce(self) -> f64 {
        match self {
            Self::Two => 0.316,
            Self::One => 0.342,
            Self::None => 0.366,
        }
    }
}

/// End restraint of the column, with the coefficient *c* of Table 2-1 (L' = L / sqrt c).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndFixity {
    FixedFree,
    #[default]
    Pinned,
    FixedPinned,
    Fixed,
}

impl EndFixity {
    pub fn c(self) -> f64 {
        match self {
            Self::FixedFree => 0.25,
            Self::Pinned => 1.0,
            Self::FixedPinned => 2.05,
            Self::Fixed => 4.0,
        }
    }
}

/// A formed-angle member in compression. Starting values are a worked example, to be replaced.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ColumnSpec {
    pub load_kn: f64,
    pub factor: f64,
    pub leg_h_mm: f64,
    pub leg_b_mm: f64,
    pub thickness_mm: f64,
    pub bend_radius_mm: f64,
    pub edges_free: EdgesFree,
    pub length_mm: f64,
    pub end_fixity: EndFixity,
    /// Radius of gyration of the section about its weakest axis.
    pub gyration_mm: f64,
    /// Compression yield strength.
    pub fcy_mpa: f64,
    pub e_gpa: f64,
}

impl Default for ColumnSpec {
    fn default() -> Self {
        Self {
            load_kn: 12.0,
            factor: 1.0,
            leg_h_mm: 25.4,
            leg_b_mm: 25.4,
            thickness_mm: 1.6256,
            bend_radius_mm: 3.175,
            edges_free: EdgesFree::Two,
            length_mm: 381.0,
            end_fixity: EndFixity::Pinned,
            gyration_mm: 7.62,
            fcy_mpa: 475.7,
            e_gpa: 72.4,
        }
    }
}

/// What the column check works out on the way to its margins.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct ColumnState {
    pub area_mm2: f64,
    /// Crippling stress (Eq. 2-26), no higher than yield.
    pub fcc_mpa: f64,
    /// Column allowable stress at this length.
    pub fc_mpa: f64,
    /// Slenderness L' / rho, and the one where the Johnson parabola meets the Euler curve.
    pub slenderness: f64,
    pub transition: f64,
}

impl ColumnSpec {
    /// Column allowable (MPa) at slenderness L'/rho: Johnson (Eq. 2-10) up to the tangency,
    /// Euler beyond it.
    pub fn allowable_mpa(&self, fcc_mpa: f64, slenderness: f64) -> f64 {
        let e = self.e_gpa * 1000.0;
        if slenderness < (2.0 * PI * PI * e / fcc_mpa).sqrt() {
            fcc_mpa * (1.0 - fcc_mpa * slenderness * slenderness / (4.0 * PI * PI * e))
        } else {
            PI * PI * e / (slenderness * slenderness)
        }
    }

    pub fn state(&self) -> Result<ColumnState, String> {
        positive(
            "column",
            &[
                ("load_kn", self.load_kn),
                ("factor", self.factor),
                ("leg_h_mm", self.leg_h_mm),
                ("leg_b_mm", self.leg_b_mm),
                ("thickness_mm", self.thickness_mm),
                ("length_mm", self.length_mm),
                ("gyration_mm", self.gyration_mm),
                ("fcy_mpa", self.fcy_mpa),
                ("e_gpa", self.e_gpa),
            ],
        )?;
        let t = self.thickness_mm;
        // b' = (h + b) / 2 (Fig. 2-69); area of the formed angle (Eq. 2-28).
        let slender = (self.leg_h_mm + self.leg_b_mm) / 2.0 / t;
        let area_mm2 = (slender - 0.214 * self.bend_radius_mm.max(0.0) / t) * 2.0 * t * t;
        if area_mm2 <= 0.0 {
            return Err("column: the bend radius is too large for these legs".into());
        }
        let e = self.e_gpa * 1000.0;
        let fcc_mpa = (self.edges_free.ce() * (self.fcy_mpa * e).sqrt() / slender.powf(0.75))
            .min(self.fcy_mpa);
        let slenderness = self.length_mm / self.end_fixity.c().sqrt() / self.gyration_mm;
        Ok(ColumnState {
            area_mm2,
            fcc_mpa,
            fc_mpa: self.allowable_mpa(fcc_mpa, slenderness),
            slenderness,
            transition: (2.0 * PI * PI * e / fcc_mpa).sqrt(),
        })
    }

    pub fn check(&self) -> Result<CheckResult, String> {
        let s = self.state()?;
        let column = if s.slenderness < s.transition {
            "column (Johnson)"
        } else {
            "column (Euler)"
        };
        let mut warnings = Vec::new();
        if s.slenderness < 12.0 {
            warnings.push(
                "Very short (L'/rho under 12): it fails by block compression, not as a column."
                    .into(),
            );
        }
        Ok(CheckResult::new(
            &[
                ("crippling", s.fcc_mpa * s.area_mm2 / 1000.0),
                (column, s.fc_mpa * s.area_mm2 / 1000.0),
            ],
            self.load_kn * self.factor,
            warnings,
        ))
    }
}

/// One row of equal fasteners joining two sheets; the fasteners share the load equally.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct JointSpec {
    pub load_kn: f64,
    pub factor: f64,
    pub fasteners: u32,
    pub diameter_mm: f64,
    /// Strength of one shear plane of one fastener, from the fastener's table.
    pub fastener_shear_kn: f64,
    /// 1 for a lap joint, 2 for a double strap.
    pub shear_planes: u32,
    pub thickness_mm: f64,
    pub width_mm: f64,
    /// Hole centre to the sheet edge, along the load.
    pub edge_mm: f64,
    pub ftu_mpa: f64,
    pub fbru_mpa: f64,
    pub fsu_mpa: f64,
}

impl Default for JointSpec {
    fn default() -> Self {
        Self {
            load_kn: 44.482,
            factor: 1.15,
            fasteners: 4,
            diameter_mm: 6.35,
            fastener_shear_kn: 16.37,
            shear_planes: 1,
            thickness_mm: 2.54,
            width_mm: 101.6,
            edge_mm: 15.875,
            ftu_mpa: 434.4,
            fbru_mpa: 889.4,
            fsu_mpa: 260.6,
        }
    }
}

impl JointSpec {
    pub fn check(&self) -> Result<CheckResult, String> {
        positive(
            "joint",
            &[
                ("load_kn", self.load_kn),
                ("factor", self.factor),
                ("fasteners", self.fasteners.into()),
                ("diameter_mm", self.diameter_mm),
                ("fastener_shear_kn", self.fastener_shear_kn),
                ("shear_planes", self.shear_planes.into()),
                ("thickness_mm", self.thickness_mm),
                ("width_mm", self.width_mm),
                ("edge_mm", self.edge_mm),
                ("ftu_mpa", self.ftu_mpa),
                ("fbru_mpa", self.fbru_mpa),
                ("fsu_mpa", self.fsu_mpa),
            ],
        )?;
        let (n, d, t) = (
            f64::from(self.fasteners),
            self.diameter_mm,
            self.thickness_mm,
        );
        if self.width_mm <= n * d {
            return Err("joint: the holes take up the whole width".into());
        }
        if self.edge_mm <= d / 2.0 {
            return Err("joint: the edge distance must be more than half the hole diameter".into());
        }
        let mut warnings = Vec::new();
        if self.edge_mm < 1.5 * d {
            warnings.push(
                "Edge distance under 1.5 D: handbook bearing allowables do not go that low.".into(),
            );
        }
        Ok(CheckResult::new(
            &[
                (
                    "fastener shear",
                    n * f64::from(self.shear_planes) * self.fastener_shear_kn,
                ),
                ("bearing", n * self.fbru_mpa * d * t / 1000.0),
                (
                    "net tension",
                    self.ftu_mpa * (self.width_mm - n * d) * t / 1000.0,
                ),
                (
                    "shear-out",
                    n * 2.0 * t * (self.edge_mm - d / 2.0) * self.fsu_mpa / 1000.0,
                ),
            ],
            self.load_kn * self.factor,
            warnings,
        ))
    }
}

/// A symmetric double-shear clevis under axial load: one male lug between two equal female lugs,
/// no bushings. `k` and `kn` are read off AFFDL-TR-69-42 Figs. 9-2 and 9-4 by the user.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LugSpec {
    pub load_kn: f64,
    pub factor: f64,
    pub diameter_mm: f64,
    /// Hole centre to the end of the lug.
    pub edge_mm: f64,
    pub width_mm: f64,
    pub male_mm: f64,
    /// Thickness of each female lug.
    pub female_mm: f64,
    pub gap_mm: f64,
    /// Cross-grain ultimate and yield (F_tux, F_tyx), for bearing.
    pub ftux_mpa: f64,
    pub ftyx_mpa: f64,
    /// Ultimate and yield in the load direction, for net tension.
    pub ftu_mpa: f64,
    pub fty_mpa: f64,
    pub k: f64,
    pub kn: f64,
    pub pin_fsu_mpa: f64,
    pub pin_ftu_mpa: f64,
}

impl Default for LugSpec {
    fn default() -> Self {
        Self {
            load_kn: 106.757,
            factor: 1.15,
            diameter_mm: 19.05,
            edge_mm: 28.575,
            width_mm: 57.15,
            male_mm: 12.7,
            female_mm: 7.62,
            gap_mm: 1.27,
            ftux_mpa: 510.2,
            ftyx_mpa: 441.3,
            ftu_mpa: 510.2,
            fty_mpa: 441.3,
            k: 1.25,
            kn: 0.90,
            pin_fsu_mpa: 565.4,
            pin_ftu_mpa: 861.8,
        }
    }
}

/// Plastic bending coefficient of a ductile pin, over 5 % elongation (Sec. 9.4.3).
const PIN_KB: f64 = 1.56;

impl LugSpec {
    pub fn check(&self) -> Result<CheckResult, String> {
        positive(
            "lug",
            &[
                ("load_kn", self.load_kn),
                ("factor", self.factor),
                ("diameter_mm", self.diameter_mm),
                ("edge_mm", self.edge_mm),
                ("width_mm", self.width_mm),
                ("male_mm", self.male_mm),
                ("female_mm", self.female_mm),
                ("ftux_mpa", self.ftux_mpa),
                ("ftyx_mpa", self.ftyx_mpa),
                ("ftu_mpa", self.ftu_mpa),
                ("fty_mpa", self.fty_mpa),
                ("k", self.k),
                ("kn", self.kn),
                ("pin_fsu_mpa", self.pin_fsu_mpa),
                ("pin_ftu_mpa", self.pin_ftu_mpa),
            ],
        )?;
        let (d, e, w) = (self.diameter_mm, self.edge_mm, self.width_mm);
        if w <= d || e <= d / 2.0 {
            return Err("lug: the hole does not fit inside the width and edge distance".into());
        }
        if self.gap_mm < 0.0 {
            return Err("lug: the gap cannot be negative".into());
        }
        // Shear-bearing (Eqs. 9-1 to 9-3): K a/D below e/D = 1.5, with a the hole edge to lug edge.
        let reach = if e / d < 1.5 { (e - d / 2.0) / d } else { 1.0 };
        let bearing_stress = self.k * reach * self.ftux_mpa.min(1.304 * self.ftyx_mpa);
        // Net tension (Eqs. 9-4 to 9-6).
        let net_stress = self.kn * self.ftu_mpa.min(1.304 * self.fty_mpa);
        let bearing = |t: f64| bearing_stress * d * t / 1000.0;
        let net = |t: f64| net_stress * (w - d) * t / 1000.0;
        // Pin shear in two planes (Eq. 9-12) and bending under uniform bearing (Eq. 9-15).
        let pin_shear = 1.571 * d * d * self.pin_fsu_mpa / 1000.0;
        let arm = self.female_mm / 2.0 + self.male_mm / 4.0 + self.gap_mm;
        let pin_bending = 0.1963 * PIN_KB * d.powi(3) * self.pin_ftu_mpa / arm / 1000.0;
        let lugs = [
            ("shear-bearing, male lug", bearing(self.male_mm)),
            ("net tension, male lug", net(self.male_mm)),
            ("shear-bearing, female lugs", 2.0 * bearing(self.female_mm)),
            ("net tension, female lugs", 2.0 * net(self.female_mm)),
        ];
        let weakest_lug = lugs.iter().map(|l| l.1).fold(f64::INFINITY, f64::min);
        let mut warnings = Vec::new();
        if pin_bending < weakest_lug && pin_bending < pin_shear {
            warnings.push("Weak pin: it bends before the lugs fail, and the load then peaks at the shear faces. The lug strengths assume even bearing; the manual's redistribution (Eqs. 9-15a to 9-19) is not applied.".into());
        }
        let mut all = lugs.to_vec();
        all.push(("pin shear, two planes", pin_shear));
        all.push(("pin bending", pin_bending));
        Ok(CheckResult::new(&all, self.load_kn * self.factor, warnings))
    }
}

/// A flat strip with a central hole under uniaxial ultimate load.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HoleSpec {
    pub load_kn: f64,
    pub factor: f64,
    pub width_mm: f64,
    pub diameter_mm: f64,
    pub thickness_mm: f64,
    pub ftu_mpa: f64,
    pub fty_mpa: f64,
}

impl Default for HoleSpec {
    fn default() -> Self {
        Self {
            load_kn: 13.345,
            factor: 1.0,
            width_mm: 76.2,
            diameter_mm: 19.05,
            thickness_mm: 2.032,
            ftu_mpa: 434.4,
            fty_mpa: 289.6,
        }
    }
}

/// Stresses around the hole (MPa).
#[derive(Clone, Copy, Debug, Serialize)]
pub struct HoleState {
    /// Factor on the net-section stress.
    pub kt: f64,
    pub net_mpa: f64,
    pub peak_mpa: f64,
}

impl HoleSpec {
    pub fn state(&self) -> Result<HoleState, String> {
        positive(
            "hole",
            &[
                ("load_kn", self.load_kn),
                ("factor", self.factor),
                ("width_mm", self.width_mm),
                ("diameter_mm", self.diameter_mm),
                ("thickness_mm", self.thickness_mm),
                ("ftu_mpa", self.ftu_mpa),
                ("fty_mpa", self.fty_mpa),
            ],
        )?;
        if self.diameter_mm >= self.width_mm {
            return Err("detail_checks.hole: the hole is as wide as the strip".into());
        }
        let x = self.diameter_mm / self.width_mm;
        let kt = 3.00 - 3.13 * x + 3.66 * x * x - 1.53 * x * x * x;
        let net_mpa = self.load_kn * self.factor * 1000.0
            / (self.thickness_mm * (self.width_mm - self.diameter_mm));
        Ok(HoleState {
            kt,
            net_mpa,
            peak_mpa: kt * net_mpa,
        })
    }

    pub fn check(&self) -> Result<CheckResult, String> {
        let s = self.state()?;
        let warnings = if s.peak_mpa > self.fty_mpa {
            vec!["The peak at the hole edge is past yield. A ductile metal sheds it locally under a static load, but it governs fatigue; a brittle material fails there.".into()]
        } else {
            Vec::new()
        };
        Ok(CheckResult::sorted(
            vec![
                Mode::new(
                    "net section, ultimate",
                    self.ftu_mpa,
                    s.net_mpa,
                    Unit::Stress,
                ),
                Mode::new(
                    "hole-edge peak, yield",
                    self.fty_mpa,
                    s.peak_mpa,
                    Unit::Stress,
                ),
            ],
            warnings,
        ))
    }
}

/// A double-lap bonded joint: one inner sheet between two outer ones of the same material.
/// `load_n_mm` is the ultimate load per unit width.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BondSpec {
    pub load_n_mm: f64,
    pub factor: f64,
    pub overlap_mm: f64,
    pub inner_mm: f64,
    /// Thickness of each outer sheet.
    pub outer_mm: f64,
    pub e_gpa: f64,
    /// Adhesive shear modulus, bond line thickness and ultimate shear strength.
    pub g_mpa: f64,
    pub bond_mm: f64,
    pub shear_mpa: f64,
    /// Sheet ultimate tension.
    pub ftu_mpa: f64,
}

impl Default for BondSpec {
    fn default() -> Self {
        Self {
            load_n_mm: 200.0,
            factor: 1.0,
            overlap_mm: 25.4,
            inner_mm: 3.2004,
            outer_mm: 1.6002,
            e_gpa: 72.39,
            g_mpa: 841.2,
            bond_mm: 0.1524,
            shear_mpa: 45.0,
            ftu_mpa: 434.4,
        }
    }
}

impl BondSpec {
    fn check_inputs(&self) -> Result<(), String> {
        positive(
            "bond",
            &[
                ("load_n_mm", self.load_n_mm),
                ("factor", self.factor),
                ("overlap_mm", self.overlap_mm),
                ("inner_mm", self.inner_mm),
                ("outer_mm", self.outer_mm),
                ("e_gpa", self.e_gpa),
                ("g_mpa", self.g_mpa),
                ("bond_mm", self.bond_mm),
                ("shear_mpa", self.shear_mpa),
                ("ftu_mpa", self.ftu_mpa),
            ],
        )
    }

    /// Adhesive shear stress (MPa) at `n` + 1 points along the overlap, for the factored load.
    /// Elastic shear lag: tau'' = lambda^2 tau, with the end slopes set by which sheets carry the
    /// load there.
    pub fn shear_along(&self, n: usize) -> Result<Vec<[f64; 2]>, String> {
        self.check_inputs()?;
        let (e, l, p) = (
            self.e_gpa * 1000.0,
            self.overlap_mm,
            self.load_n_mm * self.factor,
        );
        let k = self.g_mpa / self.bond_mm;
        let lambda = (k * (1.0 / (e * self.outer_mm) + 2.0 / (e * self.inner_mm))).sqrt();
        let slope0 = -k * p / (e * self.inner_mm);
        let slope1 = k * p / (2.0 * e * self.outer_mm);
        // A cosh(lambda x) + B sinh(lambda x), written with exponentials that cannot overflow.
        let sinh_l = 1.0 - (-2.0 * lambda * l).exp();
        Ok((0..=n)
            .map(|i| {
                let x = l * i as f64 / n as f64;
                // cosh(lambda (l - x)) / sinh(lambda l) and cosh(lambda x) / sinh(lambda l).
                let from0 = ((-lambda * x).exp() + (-lambda * (2.0 * l - x)).exp()) / sinh_l;
                let from1 = ((-lambda * (l - x)).exp() + (-lambda * (l + x)).exp()) / sinh_l;
                [x, (slope1 * from1 - slope0 * from0) / lambda]
            })
            .collect())
    }

    pub fn check(&self) -> Result<CheckResult, String> {
        let tau = self.shear_along(1)?;
        let peak = tau[0][1].max(tau[1][1]);
        let demand = self.load_n_mm * self.factor;
        let mode = |name, strength| Mode::new(name, strength, demand, Unit::LineLoad);
        Ok(CheckResult::sorted(
            vec![
                // The elastic peak scales with the load.
                mode("peak shear at an overlap end", demand * self.shear_mpa / peak),
                mode("average shear", 2.0 * self.overlap_mm * self.shear_mpa),
                mode(
                    "sheet tension",
                    self.ftu_mpa * self.inner_mm.min(2.0 * self.outer_mm),
                ),
            ],
            vec!["The peak is elastic: a ductile adhesive yields and carries more, so treat that margin as a lower bound. Peel and the environment are not covered.".into()],
        ))
    }
}

/// The core decides which face wrinkling expression applies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Core {
    #[default]
    Honeycomb,
    Foam,
}

/// A strip of sandwich panel with two equal faces. Loads are ultimate, per unit width.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SandwichSpec {
    /// In-plane compression (N/mm), bending moment (N mm per mm) and transverse shear (N/mm).
    pub compression_n_mm: f64,
    pub moment_n: f64,
    pub shear_n_mm: f64,
    pub factor: f64,
    pub face_mm: f64,
    pub core_mm: f64,
    pub face_e_gpa: f64,
    pub face_fcy_mpa: f64,
    pub core: Core,
    /// Core compression modulus normal to the faces.
    pub core_e_mpa: f64,
    /// Core shear modulus; used by the foam core expression.
    pub core_g_mpa: f64,
    pub core_shear_mpa: f64,
}

impl Default for SandwichSpec {
    fn default() -> Self {
        Self {
            compression_n_mm: 200.0,
            moment_n: 500.0,
            shear_n_mm: 20.0,
            factor: 1.0,
            face_mm: 0.508,
            core_mm: 19.05,
            face_e_gpa: 73.77,
            face_fcy_mpa: 310.3,
            core: Core::Honeycomb,
            core_e_mpa: 310.3,
            core_g_mpa: 100.0,
            core_shear_mpa: 2.0,
        }
    }
}

impl SandwichSpec {
    /// Face wrinkling stress (MPa), elastic.
    pub fn wrinkling_mpa(&self) -> f64 {
        let ef = self.face_e_gpa * 1000.0;
        match self.core {
            Core::Honeycomb => {
                0.33 * ef * (self.core_e_mpa * self.face_mm / (ef * self.core_mm)).sqrt()
            }
            Core::Foam => 0.50 * (ef * self.core_e_mpa * self.core_g_mpa).cbrt(),
        }
    }

    pub fn check(&self) -> Result<CheckResult, String> {
        positive(
            "sandwich",
            &[
                ("factor", self.factor),
                ("face_mm", self.face_mm),
                ("core_mm", self.core_mm),
                ("face_e_gpa", self.face_e_gpa),
                ("face_fcy_mpa", self.face_fcy_mpa),
                ("core_e_mpa", self.core_e_mpa),
                ("core_g_mpa", self.core_g_mpa),
                ("core_shear_mpa", self.core_shear_mpa),
            ],
        )?;
        let loads = [self.compression_n_mm, self.moment_n, self.shear_n_mm];
        if loads.iter().any(|v| !(*v >= 0.0 && v.is_finite())) {
            return Err("detail_checks.sandwich: loads cannot be negative".into());
        }
        // Faces carry the direct load and the moment as a couple; the core carries the shear.
        let arm = self.core_mm + self.face_mm;
        let face = (self.compression_n_mm / (2.0 * self.face_mm)
            + self.moment_n / (self.face_mm * arm))
            * self.factor;
        let core = self.shear_n_mm / arm * self.factor;
        let mut modes = Vec::new();
        if face > 0.0 {
            let mode = |name, allow| Mode::new(name, allow, face, Unit::Stress);
            modes.push(mode("face wrinkling", self.wrinkling_mpa()));
            modes.push(mode("face yield", self.face_fcy_mpa));
        }
        if core > 0.0 {
            modes.push(Mode::new(
                "core shear",
                self.core_shear_mpa,
                core,
                Unit::Stress,
            ));
        }
        if modes.is_empty() {
            return Err("detail_checks.sandwich: give at least one load".into());
        }
        Ok(CheckResult::sorted(
            modes,
            vec!["Overall buckling, crimping, cell dimpling and inserts are not checked. Wrinkling formulas are estimates; confirm by test.".into()],
        ))
    }
}

/// One unidirectional ply under in-plane ultimate stresses in its own axes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlySpec {
    /// Along the fibre, across it, and in-plane shear. Compression is negative.
    pub s1_mpa: f64,
    pub s2_mpa: f64,
    pub s6_mpa: f64,
    pub factor: f64,
    /// Strengths, all positive.
    pub xt_mpa: f64,
    pub xc_mpa: f64,
    pub yt_mpa: f64,
    pub yc_mpa: f64,
    pub s_mpa: f64,
}

impl Default for PlySpec {
    fn default() -> Self {
        Self {
            s1_mpa: 827.4,
            s2_mpa: 27.58,
            s6_mpa: 41.37,
            factor: 1.0,
            xt_mpa: 2068.4,
            xc_mpa: 1200.0,
            yt_mpa: 55.16,
            yc_mpa: 200.0,
            s_mpa: 82.74,
        }
    }
}

impl PlySpec {
    /// Strengths are mode by mode a strength ratio on the applied stress state (1 = at failure).
    pub fn check(&self) -> Result<CheckResult, String> {
        positive(
            "ply",
            &[
                ("factor", self.factor),
                ("xt_mpa", self.xt_mpa),
                ("xc_mpa", self.xc_mpa),
                ("yt_mpa", self.yt_mpa),
                ("yc_mpa", self.yc_mpa),
                ("s_mpa", self.s_mpa),
            ],
        )?;
        let (s1, s2, s6) = (
            self.s1_mpa * self.factor,
            self.s2_mpa * self.factor,
            self.s6_mpa * self.factor,
        );
        if ![s1, s2, s6].iter().all(|v| v.is_finite()) || (s1 == 0.0 && s2 == 0.0 && s6 == 0.0) {
            return Err("detail_checks.ply: give at least one stress".into());
        }
        let x = if s1 >= 0.0 { self.xt_mpa } else { self.xc_mpa };
        let y = if s2 >= 0.0 { self.yt_mpa } else { self.yc_mpa };
        let mut modes = Vec::new();
        let mut max_stress = |name, stress: f64, strength: f64| {
            if stress != 0.0 {
                modes.push(Mode::new(name, strength, stress.abs(), Unit::Stress));
            }
        };
        max_stress("fibre direction", s1, x);
        max_stress("across the fibre", s2, y);
        max_stress("in-plane shear", s6, self.s_mpa);
        // Tsai-Hill: index = 1 at failure; every stress scales it by the square.
        let index =
            (s1 / x).powi(2) - s1 * s2 / (x * x) + (s2 / y).powi(2) + (s6 / self.s_mpa).powi(2);
        modes.push(Mode::new(
            "Tsai-Hill, combined",
            1.0 / index.sqrt(),
            1.0,
            Unit::Count,
        ));
        Ok(CheckResult::sorted(
            modes,
            vec!["In-plane ply stress only: holes, joints, ply drops, free edges and impact damage need their own data.".into()],
        ))
    }
}

/// `cycles` per flight at one amplitude and mean stress.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FatigueBlock {
    pub amplitude_mpa: f64,
    #[serde(default)]
    pub mean_mpa: f64,
    pub cycles: f64,
}

/// Safe life from an S-N curve S_a = A (2N)^b (zero mean stress) and a repeated flight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FatigueSpec {
    pub sn_a_mpa: f64,
    pub sn_b: f64,
    /// Ultimate strength, for the Goodman mean-stress correction.
    pub ftu_mpa: f64,
    pub flights: f64,
    /// Scatter factor on life.
    pub scatter: f64,
    pub blocks: Vec<FatigueBlock>,
}

impl Default for FatigueSpec {
    fn default() -> Self {
        let block = |amplitude_mpa, cycles| FatigueBlock {
            amplitude_mpa,
            mean_mpa: 0.0,
            cycles,
        };
        Self {
            sn_a_mpa: 1199.7,
            sn_b: -0.09,
            ftu_mpa: 745.0,
            flights: 10_000.0,
            scatter: 3.0,
            blocks: vec![block(413.7, 1.0), block(310.3, 20.0)],
        }
    }
}

impl FatigueSpec {
    /// Miner damage each block does in one flight.
    pub fn damage_per_flight(&self) -> Result<Vec<f64>, String> {
        positive(
            "fatigue",
            &[
                ("sn_a_mpa", self.sn_a_mpa),
                ("ftu_mpa", self.ftu_mpa),
                ("flights", self.flights),
                ("scatter", self.scatter),
            ],
        )?;
        if self.sn_b >= 0.0 || self.sn_b.is_nan() {
            return Err("detail_checks.fatigue: sn_b must be below zero".into());
        }
        self.blocks
            .iter()
            .map(|b| {
                if b.mean_mpa >= self.ftu_mpa {
                    return Err(
                        "detail_checks.fatigue: a mean stress is at or past ultimate".into(),
                    );
                }
                if b.amplitude_mpa <= 0.0 || b.cycles <= 0.0 {
                    return Ok(0.0);
                }
                // Goodman: the zero-mean amplitude that does the same damage. Compressive
                // means are taken as zero, which is on the safe side.
                let equivalent = b.amplitude_mpa / (1.0 - b.mean_mpa.max(0.0) / self.ftu_mpa);
                let n = 0.5 * (equivalent / self.sn_a_mpa).powf(1.0 / self.sn_b);
                Ok(b.cycles / n)
            })
            .collect()
    }

    pub fn check(&self) -> Result<CheckResult, String> {
        let total: f64 = self.damage_per_flight()?.iter().sum();
        if total <= 0.0 || total.is_nan() {
            return Err("detail_checks.fatigue: give at least one load level".into());
        }
        Ok(CheckResult::sorted(
            vec![Mode::new(
                "fatigue life",
                1.0 / total,
                self.flights * self.scatter,
                Unit::Count,
            )],
            vec!["The Miner sum ignores the order of the loads. Use it to compare, and support it with spectrum tests.".into()],
        ))
    }
}

/// A through crack in a wide sheet under one repeated stress range.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CrackSpec {
    /// Growth constant for da/dN in m/cycle with dK in MPa sqrt(m).
    pub c: f64,
    pub m: f64,
    /// Exponent on (1 - R).
    pub r_exp: f64,
    pub r: f64,
    pub range_mpa: f64,
    /// Stress the cracked part must still carry.
    pub limit_mpa: f64,
    pub kc: f64,
    pub beta: f64,
    pub start_mm: f64,
    pub detectable_mm: f64,
    /// Cycles of service the part must last, and the divisor on the inspection window.
    pub cycles: f64,
    pub inspect_factor: f64,
}

impl Default for CrackSpec {
    fn default() -> Self {
        Self {
            // 2.5e-10 in/cycle with ksi sqrt(in), m = 4.
            c: 4.3553e-12,
            m: 4.0,
            r_exp: 1.86,
            r: 0.0,
            range_mpa: 96.53,
            limit_mpa: 137.9,
            kc: 65.93,
            beta: 1.0,
            start_mm: 2.54,
            detectable_mm: 12.7,
            cycles: 40_000.0,
            inspect_factor: 2.0,
        }
    }
}

/// Where the crack ends and how long it takes.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct CrackState {
    /// Critical half-length or edge length (mm).
    pub critical_mm: f64,
    /// Cycles from the start crack, and from the detectable one, to critical.
    pub life: f64,
    pub window: f64,
}

impl CrackSpec {
    /// Cycles to grow from `from_m` to `to_m`.
    fn cycles_between(&self, from_m: f64, to_m: f64) -> f64 {
        if to_m <= from_m {
            return 0.0;
        }
        // Simpson's rule in ln a, where the integrand is smooth.
        const N: usize = 400;
        let h = (to_m / from_m).ln() / N as f64;
        let rate = self.c / (1.0 - self.r).powf(self.r_exp);
        let f = |i: usize| {
            let a = from_m * (h * i as f64).exp();
            let dk = self.beta * self.range_mpa * (PI * a).sqrt();
            a / (rate * dk.powf(self.m))
        };
        let sum: f64 = (0..=N)
            .map(|i| {
                let w = if i == 0 || i == N {
                    1.0
                } else if i % 2 == 1 {
                    4.0
                } else {
                    2.0
                };
                w * f(i)
            })
            .sum();
        sum * h / 3.0
    }

    /// Crack length (mm) against cycles, for the plot.
    pub fn curve(&self, points: usize) -> Result<Vec<[f64; 2]>, String> {
        let s = self.state()?;
        let (a0, ac) = (self.start_mm, s.critical_mm);
        Ok((0..=points)
            .map(|i| {
                let a = a0 * (ac / a0).powf(i as f64 / points as f64);
                [self.cycles_between(a0 / 1000.0, a / 1000.0), a]
            })
            .collect())
    }

    pub fn state(&self) -> Result<CrackState, String> {
        positive(
            "crack",
            &[
                ("c", self.c),
                ("m", self.m),
                ("range_mpa", self.range_mpa),
                ("limit_mpa", self.limit_mpa),
                ("kc", self.kc),
                ("beta", self.beta),
                ("start_mm", self.start_mm),
                ("detectable_mm", self.detectable_mm),
                ("cycles", self.cycles),
                ("inspect_factor", self.inspect_factor),
            ],
        )?;
        if self.r >= 1.0 || self.r.is_nan() {
            return Err("detail_checks.crack: the stress ratio must be below 1".into());
        }
        let critical_mm = (self.kc / (self.beta * self.limit_mpa)).powi(2) / PI * 1000.0;
        if self.start_mm >= critical_mm {
            return Err("detail_checks.crack: the starting crack is already critical".into());
        }
        let to = critical_mm / 1000.0;
        Ok(CrackState {
            critical_mm,
            life: self.cycles_between(self.start_mm / 1000.0, to),
            window: self.cycles_between(self.detectable_mm.max(self.start_mm) / 1000.0, to),
        })
    }

    pub fn check(&self) -> Result<CheckResult, String> {
        let s = self.state()?;
        let mut warnings = vec!["One stress range, constant beta, no retardation or stiffeners. Enter your own material's growth constants.".into()];
        if s.window <= 0.0 {
            warnings.push(
                "The crack is critical before it can be found, so inspection cannot protect it."
                    .into(),
            );
        }
        Ok(CheckResult::sorted(
            vec![Mode::new(
                "crack growth life",
                s.life,
                self.cycles * self.inspect_factor,
                Unit::Count,
            )],
            warnings,
        ))
    }
}

/// The `[detail_checks]` table: the inputs of each check.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DetailSpec {
    pub column: ColumnSpec,
    pub joint: JointSpec,
    pub lug: LugSpec,
    pub hole: HoleSpec,
    pub bond: BondSpec,
    pub sandwich: SandwichSpec,
    pub ply: PlySpec,
    pub fatigue: FatigueSpec,
    pub crack: CrackSpec,
}

fn positive(table: &str, values: &[(&str, f64)]) -> Result<(), String> {
    match values.iter().find(|(_, v)| !(*v > 0.0 && v.is_finite())) {
        Some((name, _)) => Err(format!("detail_checks.{table}: {name} must be above zero")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LBF: f64 = 4.448_221_615 / 1000.0;

    fn near(got: f64, want: f64) {
        assert!((got / want - 1.0).abs() < 0.005, "{got} vs {want}");
    }

    fn strength(r: &CheckResult, mode: &str) -> f64 {
        r.modes.iter().find(|m| m.mode == mode).unwrap().strength
    }

    // Formed angle, 7075-T6: 34,231 psi crippling, transition 77.8, 1,291 lb at L'/rho = 100.
    #[test]
    fn column_matches_worked_example() {
        let mut c = ColumnSpec::default();
        let s = c.state().unwrap();
        near(s.fcc_mpa, 34_231.0 * 0.006_894_757);
        near(s.transition, 77.8);
        near(s.slenderness, 50.0);
        near(
            strength(&c.check().unwrap(), "column (Johnson)"),
            3384.0 * LBF,
        );
        c.length_mm = 762.0;
        near(
            strength(&c.check().unwrap(), "column (Euler)"),
            1291.0 * LBF,
        );
    }

    // Four 1/4 in bolts in 0.100 in 2024-T3: bearing governs at margin 0.12.
    #[test]
    fn joint_matches_worked_example() {
        let r = JointSpec::default().check().unwrap();
        assert_eq!(r.modes[0].mode, "bearing");
        assert!((r.modes[0].ms - 0.12).abs() < 0.005, "{}", r.modes[0].ms);
        near(strength(&r, "fastener shear"), 14_720.0 * LBF);
        near(strength(&r, "net tension"), 18_900.0 * LBF);
    }

    // Female-male clevis, AFFDL Eqs. 9-3a, 9-6a, 9-12, 9-15.
    #[test]
    fn lug_matches_worked_example() {
        let mut l = LugSpec::default();
        let r = l.check().unwrap();
        assert_eq!(r.modes[0].mode, "shear-bearing, male lug");
        near(strength(&r, "shear-bearing, male lug"), 34_700.0 * LBF);
        near(strength(&r, "net tension, male lug"), 50_000.0 * LBF);
        near(strength(&r, "shear-bearing, female lugs"), 41_600.0 * LBF);
        near(strength(&r, "pin shear, two planes"), 72_500.0 * LBF);
        near(strength(&r, "pin bending"), 49_700.0 * LBF);
        assert!(r.warnings.is_empty());
        // A short lug uses K a / D (Eq. 9-1a).
        l.edge_mm = l.diameter_mm;
        near(
            strength(&l.check().unwrap(), "shear-bearing, male lug"),
            34_700.0 * 0.5 * LBF,
        );
        l.pin_ftu_mpa = 300.0;
        assert_eq!(l.check().unwrap().warnings.len(), 1);
    }

    // 0.75 in hole in a 3 in strip, 3,000 lbf: Kt 2.42, 16,667 psi net, 40,372 psi peak.
    #[test]
    fn hole_matches_worked_example() {
        let s = HoleSpec::default().state().unwrap();
        near(s.kt, 2.422);
        near(s.net_mpa, 16_667.0 * 0.006_894_757);
        near(s.peak_mpa, 40_372.0 * 0.006_894_757);
        // Heywood's independent fit agrees.
        near(s.kt, 2.0 + (1.0f64 - 0.25).powi(3));
    }

    // Balanced double lap: tau_max / tau_av = (lambda l / 2) / tanh(lambda l / 2) = 3.92.
    #[test]
    fn bond_matches_closed_form() {
        let b = BondSpec {
            load_n_mm: 525.38,
            ..Default::default()
        };
        let tau = b.shear_along(200).unwrap();
        near(tau[0][1], 5_885.0 * 0.006_894_757);
        near(tau[200][1], tau[0][1]);
        // The shear stress adds up to the load over the two bond lines.
        let dx = b.overlap_mm / 200.0;
        let sum: f64 = tau.windows(2).map(|w| (w[0][1] + w[1][1]) / 2.0 * dx).sum();
        near(2.0 * sum, b.load_n_mm);
        // A long overlap adds nothing to the peak.
        let long = BondSpec {
            overlap_mm: 5_000.0,
            ..b.clone()
        };
        near(long.shear_along(1).unwrap()[0][1], tau[0][1]);
    }

    // 2024-T3 faces 0.020 in on 0.75 in honeycomb: wrinkling at 37,390 psi (CR-1457 Eq. 2.2-14).
    #[test]
    fn sandwich_wrinkling_matches_worked_example() {
        let s = SandwichSpec::default();
        near(s.wrinkling_mpa(), 37_390.0 * 0.006_894_757);
        let r = s.check().unwrap();
        assert_eq!(r.modes[0].mode, "face wrinkling");
        assert!(r.modes[0].ms > 0.0 && r.modes[0].ms < 0.1);
        let none = SandwichSpec {
            compression_n_mm: 0.0,
            moment_n: 0.0,
            shear_n_mm: 0.0,
            ..s
        };
        assert!(none.check().is_err());
    }

    // 120 / 4 / 6 ksi on 300 / 8 / 12 ksi: largest stress ratio 0.50, Tsai-Hill index 0.655.
    #[test]
    fn ply_matches_worked_example() {
        let r = PlySpec::default().check().unwrap();
        assert_eq!(r.modes[0].mode, "Tsai-Hill, combined");
        near(r.modes[0].strength, 1.0 / 0.6547f64.sqrt());
        assert!((r.modes[1].ms - 1.0).abs() < 0.005);
        let compression = PlySpec {
            s1_mpa: -600.0,
            ..Default::default()
        };
        let r = compression.check().unwrap();
        let fibre = r
            .modes
            .iter()
            .find(|m| m.mode == "fibre direction")
            .unwrap();
        near(fibre.strength, 1200.0);
    }

    // Annealed 4340, one 60 ksi and twenty 45 ksi cycles a flight: the small ones do 45 %.
    #[test]
    fn fatigue_matches_worked_example() {
        let f = FatigueSpec::default();
        let d = f.damage_per_flight().unwrap();
        near(d[1] / (d[0] + d[1]), 0.45);
        near(f.check().unwrap().modes[0].strength, 37_780.0);
        let mut mean = f.clone();
        mean.blocks[0].mean_mpa = 200.0;
        assert!(mean.check().unwrap().modes[0].strength < 37_000.0);
    }

    // 0.10 in to 2.86 in at 14 ksi: 101,830 cycles, 17,420 of them after the crack can be found.
    #[test]
    fn crack_growth_matches_closed_form() {
        let s = CrackSpec::default().state().unwrap();
        near(s.critical_mm, 2.865 * 25.4);
        near(s.life, 101_830.0);
        near(s.window, 17_420.0);
        let curve = CrackSpec::default().curve(10).unwrap();
        near(curve[10][0], s.life);
    }

    #[test]
    fn bad_inputs_are_named() {
        let c = ColumnSpec {
            thickness_mm: 0.0,
            ..Default::default()
        };
        assert!(c.check().unwrap_err().contains("thickness_mm"));
        let j = JointSpec {
            width_mm: 20.0,
            ..Default::default()
        };
        assert!(j.check().is_err());
    }
}
