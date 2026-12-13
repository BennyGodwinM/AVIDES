//! First-pass structural sizing: wing box bending material and fuselage shell, feeding a
//! structural weight. Report-only unless `use_in_sizing` is set.
//!
//! Wing (Nicolai and Carichner, *Fundamentals of Aircraft and Airship Design*, Vol. 1, Ch. 19,
//! Example 19.2 and Eqs. 19.3 and 19.4; Raymer 6th ed., Ch. 14 for the load factors):
//!
//! 1. Spanwise lift is Schrenk's approximation, the mean of the trapezoidal (Eq. 19.3) and
//!    elliptical (Eq. 19.4) distributions, scaled to `n W`.
//! 2. Inertia relief: the wing structure (proportional to chord) and fuel in the wing
//!    (uniform over a span range) are subtracted at `n` times their weight.
//! 3. Shear is the integral of the net load from the tip inward and the bending moment is
//!    the integral of shear (Part 4 of the example).
//! 4. The moment is reacted by a couple in the spar caps, `P = M / d` with `d` the box depth
//!    (Part 5), and each cap is sized to the larger of the yield (limit load over `Fty`) and
//!    ultimate (ultimate load over `Ftu`) requirements (Part 6).
//! 5. Bending material weight is the cap volume times density, times a non-optimum factor
//!    that the user supplies for webs, ribs, fasteners and skin (1.0 gives bending material
//!    only; Raymer Ch. 15 and Torenbeek's Synthesis chapters give whole-box weights by
//!    statistics, which `[component_weights]` already reports).
//!
//! Fuselage: a thin cylindrical shell, thickness the larger of the pressure hoop thickness
//! `t = f dp R / Ftu` and the bending thickness `t = M / (pi R^2 Ftu)` (thin-wall section
//! modulus `pi R^2 t`), with a minimum gauge. The bending moment is that of the loaded
//! fuselage as a uniformly loaded beam supported at the wing, `M = n W_f L / 8`.
//!
//! With `use_in_sizing = true` the box and shell masses also feed the sizing weight closure
//! (`structures_weight.rs`); the physics here is unchanged.
//!
//! Limits of this first pass: no buckling or compression knockdown, no concentrated masses,
//! no torsion or shear-web sizing, one load condition (the positive limit factor), and the
//! caps are sized with equal upper and lower area. It does not replace a finite-element
//! model; the MYSTRAN and CalculiX hooks in `acd tools` are the higher tier.

use serde::{Deserialize, Serialize};

const G0: f64 = 9.80665;
const PSI: f64 = 6_894.757_293_168;
const N_PANELS: usize = 400;

/// `[structures]` project section. Every field has a default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StructuresSpec {
    /// Limit load factor. Default: the limit factor from the `[loads]` V-n diagram.
    #[serde(default)]
    pub n_limit: Option<f64>,
    /// Ultimate factor on limit (default 1.5).
    #[serde(default = "d_ult")]
    pub ultimate_factor: f64,
    #[serde(default = "d_ar")]
    pub aspect_ratio: f64,
    #[serde(default = "d_taper")]
    pub taper_ratio: f64,
    /// Thickness to chord ratio at the box (constant along the span).
    #[serde(default = "d_tc")]
    pub thickness_to_chord: f64,
    /// Spar cap centroid spacing as a fraction of the local maximum thickness (default 0.9).
    #[serde(default = "d_depth")]
    pub box_depth_fraction: f64,
    /// Tensile yield strength of the cap material (MPa). Default 413.7 (60 ksi, Nicolai Ex. 19.2).
    #[serde(default = "d_fty")]
    pub fty_mpa: f64,
    /// Tensile ultimate strength (MPa). Default 517.1 (75 ksi, Nicolai Ex. 19.2).
    #[serde(default = "d_ftu")]
    pub ftu_mpa: f64,
    /// Material density (kg/m3). Default 2800 (7075 aluminium).
    #[serde(default = "d_rho")]
    pub density_kg_m3: f64,
    /// Wing structure mass as a fraction of takeoff mass, used only for inertia relief.
    #[serde(default = "d_wfrac")]
    pub wing_mass_fraction: f64,
    /// Fuel carried in the wing (kg, both sides) for inertia relief at the design weight.
    #[serde(default)]
    pub wing_fuel_kg: f64,
    /// Span range of the tanks as fractions of the semispan.
    #[serde(default = "d_f0")]
    pub fuel_span_start: f64,
    #[serde(default = "d_f1")]
    pub fuel_span_end: f64,
    /// Multiplier from cap bending material to total box structure (webs, ribs, skin, fasteners).
    #[serde(default = "d_one")]
    pub wing_non_optimum_factor: f64,
    /// Fuselage length (m); the fuselage is sized only when length and diameter are both given.
    #[serde(default)]
    pub fuselage_length_m: Option<f64>,
    #[serde(default)]
    pub fuselage_diameter_m: Option<f64>,
    /// Cabin pressure differential (Pa), 0 for an unpressurized fuselage.
    #[serde(default)]
    pub cabin_delta_p_pa: f64,
    /// Factor on pressure for the ultimate hoop case (default 2.0, as the pressure acts with fatigue margin).
    #[serde(default = "d_pf")]
    pub pressure_factor: f64,
    /// Mass carried by the fuselage beam as a fraction of takeoff mass (default 0.5).
    #[serde(default = "d_ffrac")]
    pub fuselage_load_fraction: f64,
    /// Minimum skin gauge (mm).
    #[serde(default = "d_gauge")]
    pub min_skin_mm: f64,
    /// Fraction of the cylinder area that is shell (nose and tail cones taper), default 0.85.
    #[serde(default = "d_area")]
    pub shell_area_factor: f64,
    /// Multiplier from bare skin to shell with frames, stringers and doors.
    #[serde(default = "d_fnon")]
    pub fuselage_non_optimum_factor: f64,
    /// Use this module as the weight model: the wing box and fuselage shell replace the
    /// statistical wing and fuselage structural mass in the sizing weight closure, iterating on
    /// takeoff mass (see `structures_weight`). Default false (report only).
    #[serde(default)]
    pub use_in_sizing: bool,
    /// With `use_in_sizing`, the fraction of takeoff mass the statistical model attributed to
    /// the fuselage structure, removed when the shell is added (default 0: the shell is added on top).
    #[serde(default)]
    pub fuselage_statistical_fraction: f64,
}

fn d_ult() -> f64 {
    1.5
}
fn d_ar() -> f64 {
    8.0
}
fn d_taper() -> f64 {
    0.4
}
fn d_tc() -> f64 {
    0.12
}
fn d_depth() -> f64 {
    0.9
}
fn d_fty() -> f64 {
    60.0e3 * PSI / 1.0e6
}
fn d_ftu() -> f64 {
    75.0e3 * PSI / 1.0e6
}
fn d_rho() -> f64 {
    2800.0
}
fn d_wfrac() -> f64 {
    0.08
}
fn d_f0() -> f64 {
    0.0
}
fn d_f1() -> f64 {
    0.65
}
fn d_one() -> f64 {
    1.0
}
fn d_pf() -> f64 {
    2.0
}
fn d_ffrac() -> f64 {
    0.5
}
fn d_gauge() -> f64 {
    0.8
}
fn d_area() -> f64 {
    0.85
}
fn d_fnon() -> f64 {
    1.6
}

impl Default for StructuresSpec {
    fn default() -> Self {
        toml::from_str("").expect("defaults")
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct WingStation {
    /// Distance from the centerline (m).
    pub y: f64,
    pub chord: f64,
    /// Net shear (N) and bending moment (N m) at the limit factor.
    pub shear_n: f64,
    pub moment_nm: f64,
    /// Cap load at ultimate (N) and required cap area (m2).
    pub cap_load_ult_n: f64,
    pub cap_area_m2: f64,
    pub yield_governs: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct WingResult {
    pub span_m: f64,
    pub root_chord_m: f64,
    pub n_limit: f64,
    pub root_moment_limit_nm: f64,
    pub root_cap_area_m2: f64,
    /// Cap (bending) material, both caps, both sides.
    pub bending_material_kg: f64,
    pub box_kg: f64,
    pub stations: Vec<WingStation>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FuselageResult {
    pub moment_limit_nm: f64,
    pub t_bending_mm: f64,
    pub t_pressure_mm: f64,
    pub t_used_mm: f64,
    pub governs: &'static str,
    pub shell_kg: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct StructuresResult {
    pub wing: WingResult,
    pub fuselage: Option<FuselageResult>,
    pub total_kg: f64,
    pub notes: Vec<String>,
}

/// Schrenk lift per unit span (N/m) at station `y` for total lift `lift` on span `b` and taper
/// `lambda` (Nicolai Eqs. 19.3 and 19.4, with `lift` the full-wing total as in the example).
pub fn schrenk_lift_per_span(lift: f64, b: f64, lambda: f64, y: f64) -> f64 {
    let trap = 2.0 * lift / (b * (1.0 + lambda)) * (1.0 - (1.0 - lambda) * (2.0 * y / b));
    let ell =
        4.0 * lift / (std::f64::consts::PI * b) * (1.0 - (2.0 * y / b).powi(2)).max(0.0).sqrt();
    0.5 * (trap + ell)
}

/// Spar cap area for a cap load (N): the larger of limit/Fty and ultimate/Ftu (Nicolai Ex. 19.2,
/// Part 6). Returns the area and whether yield governs.
pub fn cap_area(p_limit: f64, ult_factor: f64, fty: f64, ftu: f64) -> (f64, bool) {
    let a_y = p_limit / fty;
    let a_u = ult_factor * p_limit / ftu;
    (a_y.max(a_u), a_y > a_u)
}

impl StructuresSpec {
    pub fn check(&self) -> Result<(), String> {
        let pos = |n: &str, v: f64| {
            if v > 0.0 && v.is_finite() {
                Ok(())
            } else {
                Err(format!("[structures] {n} must be positive"))
            }
        };
        pos("ultimate_factor", self.ultimate_factor)?;
        pos("aspect_ratio", self.aspect_ratio)?;
        pos("thickness_to_chord", self.thickness_to_chord)?;
        pos("box_depth_fraction", self.box_depth_fraction)?;
        pos("fty_mpa", self.fty_mpa)?;
        pos("ftu_mpa", self.ftu_mpa)?;
        pos("density_kg_m3", self.density_kg_m3)?;
        pos("pressure_factor", self.pressure_factor)?;
        pos("min_skin_mm", self.min_skin_mm)?;
        pos("shell_area_factor", self.shell_area_factor)?;
        pos("wing_non_optimum_factor", self.wing_non_optimum_factor)?;
        pos(
            "fuselage_non_optimum_factor",
            self.fuselage_non_optimum_factor,
        )?;
        if !(0.0..1.0).contains(&self.fuselage_statistical_fraction) {
            return Err("[structures] fuselage_statistical_fraction must be in [0, 1)".into());
        }
        if let Some(n) = self.n_limit {
            pos("n_limit", n)?;
        }
        if !(self.taper_ratio > 0.0 && self.taper_ratio <= 1.0) {
            return Err("[structures] taper_ratio must be in (0, 1]".into());
        }
        if !(0.0..1.0).contains(&self.wing_mass_fraction) || self.wing_fuel_kg < 0.0 {
            return Err(
                "[structures] wing_mass_fraction must be in [0, 1) and wing_fuel_kg non-negative"
                    .into(),
            );
        }
        if !(0.0 <= self.fuel_span_start
            && self.fuel_span_start < self.fuel_span_end
            && self.fuel_span_end <= 1.0)
        {
            return Err("[structures] need 0 <= fuel_span_start < fuel_span_end <= 1".into());
        }
        if self.cabin_delta_p_pa < 0.0 {
            return Err("[structures] cabin_delta_p_pa must be non-negative".into());
        }
        if self.fuselage_length_m.is_some() != self.fuselage_diameter_m.is_some() {
            return Err(
                "[structures] give fuselage_length_m and fuselage_diameter_m together".into(),
            );
        }
        for (n, v) in [
            ("fuselage_length_m", self.fuselage_length_m),
            ("fuselage_diameter_m", self.fuselage_diameter_m),
        ] {
            if let Some(x) = v {
                pos(n, x)?;
            }
        }
        Ok(())
    }

    /// Size the wing box bending material and the fuselage shell for an airplane of mass `w0_kg`
    /// and wing area `s_m2`. `n_limit_from_loads` is used when `n_limit` is not set.
    pub fn size(
        &self,
        w0_kg: f64,
        s_m2: f64,
        n_limit_from_loads: Option<f64>,
    ) -> Result<StructuresResult, String> {
        self.check()?;
        let n = self
            .n_limit
            .or(n_limit_from_loads)
            .ok_or("no limit load factor: set n_limit in [structures] or add a [loads] table")?;
        let mut notes = Vec::new();
        let w = w0_kg * G0;
        let b = (self.aspect_ratio * s_m2).sqrt();
        let lam = self.taper_ratio;
        let cr = 2.0 * s_m2 / (b * (1.0 + lam));
        let semi = b / 2.0;
        let (fty, ftu) = (self.fty_mpa * 1.0e6, self.ftu_mpa * 1.0e6);
        let chord = |y: f64| cr * (1.0 - (1.0 - lam) * 2.0 * y / b);

        // Panel loads (N per panel, positive up), tip panel last.
        let dy = semi / N_PANELS as f64;
        let ym = |i: usize| (i as f64 + 0.5) * dy;
        let m_wing = self.wing_mass_fraction * w0_kg / 2.0;
        let m_fuel = self.wing_fuel_kg / 2.0;
        let (f0, f1) = (self.fuel_span_start * semi, self.fuel_span_end * semi);
        let net: Vec<f64> = (0..N_PANELS)
            .map(|i| {
                let y = ym(i);
                let lift = schrenk_lift_per_span(n * w, b, lam, y) * dy;
                let struct_w = m_wing * G0 * chord(y) / (cr * (1.0 + lam) / 2.0 * semi) * dy;
                let fuel_w = if y >= f0 && y <= f1 {
                    m_fuel * G0 * dy / (f1 - f0)
                } else {
                    0.0
                };
                lift - n * (struct_w + fuel_w)
            })
            .collect();

        let mut shear = vec![0.0; N_PANELS + 1]; // shear at the inboard edge of panel i
        let mut moment = vec![0.0; N_PANELS + 1];
        for i in (0..N_PANELS).rev() {
            shear[i] = shear[i + 1] + net[i];
            moment[i] = moment[i + 1] + 0.5 * (shear[i] + shear[i + 1]) * dy;
        }

        let mut stations = Vec::new();
        let mut volume = 0.0;
        for i in 0..N_PANELS {
            let y_in = i as f64 * dy;
            let c = chord(y_in);
            let d = self.box_depth_fraction * self.thickness_to_chord * c;
            let p = moment[i].max(0.0) / d;
            // The moment is at the limit factor, so `p` is the limit cap load.
            let (a, yld) = cap_area(p, self.ultimate_factor, fty, ftu);
            let c_mid = chord(ym(i));
            let d_mid = self.box_depth_fraction * self.thickness_to_chord * c_mid;
            let p_mid = 0.5 * (moment[i] + moment[i + 1]).max(0.0) / d_mid;
            let (a_mid, _) = cap_area(p_mid, self.ultimate_factor, fty, ftu);
            volume += a_mid * dy;
            if i % (N_PANELS / 20) == 0 {
                stations.push(WingStation {
                    y: y_in,
                    chord: c,
                    shear_n: shear[i],
                    moment_nm: moment[i],
                    cap_load_ult_n: self.ultimate_factor * p,
                    cap_area_m2: a,
                    yield_governs: yld,
                });
            }
        }
        // two caps, two semispans
        let bending = 4.0 * volume * self.density_kg_m3;
        let root = &stations[0];
        let wing = WingResult {
            span_m: b,
            root_chord_m: cr,
            n_limit: n,
            root_moment_limit_nm: moment[0],
            root_cap_area_m2: root.cap_area_m2,
            bending_material_kg: bending,
            box_kg: bending * self.wing_non_optimum_factor,
            stations,
        };

        let fuselage = match (self.fuselage_length_m, self.fuselage_diameter_m) {
            (Some(l), Some(dia)) => {
                let r = dia / 2.0;
                let m = n * self.fuselage_load_fraction * w * l / 8.0;
                let t_b = self.ultimate_factor * m / (std::f64::consts::PI * r * r * ftu);
                let t_p = self.pressure_factor * self.cabin_delta_p_pa * r / ftu;
                let t_min = self.min_skin_mm / 1000.0;
                let t = t_b.max(t_p).max(t_min);
                let governs = if t == t_min {
                    "minimum gauge"
                } else if t_b >= t_p {
                    "bending"
                } else {
                    "pressure"
                };
                let skin = std::f64::consts::PI
                    * dia
                    * l
                    * self.shell_area_factor
                    * t
                    * self.density_kg_m3;
                Some(FuselageResult {
                    moment_limit_nm: m,
                    t_bending_mm: t_b * 1000.0,
                    t_pressure_mm: t_p * 1000.0,
                    t_used_mm: t * 1000.0,
                    governs,
                    shell_kg: skin * self.fuselage_non_optimum_factor,
                })
            }
            _ => {
                notes.push(
                    "fuselage not sized (set fuselage_length_m and fuselage_diameter_m)".into(),
                );
                None
            }
        };
        if self.wing_non_optimum_factor == 1.0 {
            notes.push(
                "wing weight is cap bending material only (wing_non_optimum_factor = 1)".into(),
            );
        }
        notes.push(
            "no buckling, torsion, shear-web or concentrated-mass effects; one load case".into(),
        );
        let total = wing.box_kg + fuselage.as_ref().map_or(0.0, |f| f.shell_kg);
        Ok(StructuresResult {
            wing,
            fuselage,
            total_kg: total,
            notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FT: f64 = 0.3048;
    const LB: f64 = 0.453_592_37;

    /// Nicolai Ex. 19.2, Part 2: HAARP wing, L = 64,370 lb, b = 269 ft, taper 0.35. The book
    /// tabulates 326.3 lb/ft at the midpanel y = 3.80 ft (Table 19.3).
    #[test]
    fn schrenk_matches_haarp_table_19_3() {
        let lift = 64_370.0 * LB * G0;
        let b = 269.0 * FT;
        let l = schrenk_lift_per_span(lift, b, 0.35, 3.80 * FT);
        let lb_per_ft = l / (LB * G0) * FT;
        assert!((lb_per_ft - 326.3).abs() < 1.0, "{lb_per_ft}");
        let l = schrenk_lift_per_span(lift, b, 0.35, 66.81 * FT) / (LB * G0) * FT;
        assert!((l - 252.2).abs() < 1.0, "{l}");
    }

    /// Parts 5 and 6: M = 716,079 ft lb, c = 12.798 ft, t/c = 0.122 give a cap load of 459,025 lb
    /// and a required lower cap area of 9.2 in2 (ultimate governs; 7.7 in2 on yield).
    #[test]
    fn cap_sizing_matches_haarp_part_6() {
        let c = 12.798 * FT;
        let d = 0.122 * c;
        let p = 716_079.0 * LB * G0 * FT / d;
        assert!(
            (p / (LB * G0) - 459_025.0).abs() / 459_025.0 < 0.005,
            "{}",
            p / (LB * G0)
        );
        let (a, yield_gov) = cap_area(p, 1.5, 60.0e3 * PSI, 75.0e3 * PSI);
        let in2 = a / (0.0254 * 0.0254);
        assert!(!yield_gov);
        assert!((in2 - 9.2).abs() < 0.1, "{in2}");
        let ay = p / (60.0e3 * PSI) / (0.0254 * 0.0254);
        assert!((ay - 7.7).abs() < 0.1, "{ay}");
    }

    /// The Schrenk lift integrates to the total, so with no inertia relief the root shear is n W / 2.
    #[test]
    fn root_shear_is_half_the_load_without_relief() {
        let s = StructuresSpec {
            wing_mass_fraction: 0.0,
            ..Default::default()
        };
        let r = s.size(1000.0, 16.0, Some(3.8)).unwrap();
        let expect = 3.8 * 1000.0 * G0 / 2.0;
        assert!((r.wing.stations[0].shear_n - expect).abs() / expect < 0.002);
        // Bending moment of a half-load acting at roughly 0.4 semispan: sanity range.
        let semi = r.wing.span_m / 2.0;
        let arm = r.wing.root_moment_limit_nm / expect / semi;
        assert!(arm > 0.3 && arm < 0.5, "{arm}");
    }

    #[test]
    fn inertia_relief_lowers_the_moment_and_the_weight() {
        let none = StructuresSpec {
            wing_mass_fraction: 0.0,
            ..Default::default()
        };
        let relief = StructuresSpec {
            wing_mass_fraction: 0.1,
            wing_fuel_kg: 200.0,
            ..Default::default()
        };
        let a = none.size(1000.0, 16.0, Some(3.8)).unwrap().wing;
        let b = relief.size(1000.0, 16.0, Some(3.8)).unwrap().wing;
        assert!(b.root_moment_limit_nm < a.root_moment_limit_nm);
        assert!(b.bending_material_kg < a.bending_material_kg);
    }

    #[test]
    fn fuselage_pressure_governs_when_pressurized() {
        let s = StructuresSpec {
            fuselage_length_m: Some(30.0),
            fuselage_diameter_m: Some(3.5),
            cabin_delta_p_pa: 58_600.0,
            min_skin_mm: 0.1,
            ..Default::default()
        };
        // Hoop: 2 * 58.6 kPa * 1.75 m / 517 MPa = 0.397 mm; bending of a light airframe is thinner.
        let f = s.size(20_000.0, 60.0, Some(1.5)).unwrap().fuselage.unwrap();
        assert_eq!(f.governs, "pressure");
        assert!(
            (f.t_pressure_mm - 0.397).abs() < 0.01,
            "{}",
            f.t_pressure_mm
        );
        assert!(f.t_used_mm >= f.t_bending_mm);
    }

    #[test]
    fn needs_a_load_factor() {
        assert!(StructuresSpec::default().size(1000.0, 16.0, None).is_err());
    }
}
