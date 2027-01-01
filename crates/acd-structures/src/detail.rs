//! Detail strength checks (`[detail_checks]`): column and crippling, fastened joint, lug and pin.
//! Each is a hand-check of one part under one typed-in ultimate load. Report-only: nothing here
//! changes the sized aircraft. Stored units are mm, MPa, GPa and kN.
//!
//! Sources: AFFDL-TR-69-42, Stress Analysis Manual (1969), Table 2-1 and Eqs. 2-10, 2-26, 2-28
//! (columns and crippling) and 9-1 to 9-15 (lugs); 14 CFR 25.625 (fitting factor).

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

/// Margin of safety of one failure mode. `strength_kn` is the load the part carries in that mode.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Mode {
    pub mode: &'static str,
    pub strength_kn: f64,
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
    /// `demand_kn` is the applied ultimate load times any special factor.
    fn new(strengths: &[(&'static str, f64)], demand_kn: f64, warnings: Vec<String>) -> Self {
        let mut modes: Vec<Mode> = strengths
            .iter()
            .map(|&(mode, strength_kn)| Mode {
                mode,
                strength_kn,
                ms: strength_kn / demand_kn - 1.0,
            })
            .collect();
        modes.sort_by(|a, b| a.ms.total_cmp(&b.ms));
        Self { modes, warnings }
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

/// The `[detail_checks]` table: the inputs of each check.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DetailSpec {
    pub column: ColumnSpec,
    pub joint: JointSpec,
    pub lug: LugSpec,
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
        r.modes.iter().find(|m| m.mode == mode).unwrap().strength_kn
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
