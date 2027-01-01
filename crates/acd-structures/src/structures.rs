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
//! Two optional fuselage cases, off by default: `hoop_stress_1p_mpa` adds the pressurization
//! fatigue thickness `t = dp R / stress` (Torenbeek, *Advanced Aircraft Design*, Eq. 6.6), and
//! `combined_pressure_bending` adds the longitudinal pressure stress `dp R / 2t` to bending at
//! the ultimate factor (14 CFR 25.365(a)).
//!
//! With `use_in_sizing = true` the box and shell masses also feed the sizing weight closure
//! (`structures_weight.rs`); the physics here is unchanged.
//!
//! Optional terms, all off by default so the plain bending-only numbers do not move:
//!
//! * `buckling = true`: the upper (compression) cover is limited by the stiffened-panel stress
//!   of Torenbeek, *Advanced Aircraft Design* (2013), Eq. 11.71, `sigma_c = kF sqrt(Et L/(w r))`
//!   (`L/w` the cover running load, `r` the rib pitch, `kF` Farrar's efficiency, capped at
//!   420 MPa, Sec. 11.7.2); the spar webs are limited by simply supported plate shear buckling
//!   `tau_cr = ks pi^2 E / (12 (1 - nu^2)) (t/b)^2`, `ks = 5.35 + 4 (b/a)^2` (Raymer Eq. 14.37
//!   with `K` from the plate formula; Timoshenko and Gere, *Theory of Elastic Stability*); the
//!   fuselage shell compression by Raymer Eq. 14.33, `F_crippling = 0.3 E t / R`.
//! * `n_negative`: a second wing bending case at a negative limit factor. The covers swap
//!   tension and compression, so the upper cover is the larger of its compression requirement at
//!   `+n` and its tension requirement at `-n_negative`, and the lower cover likewise.
//! * `torsion = true`: wing torque about the elastic axis from the lift offset from the axis
//!   (sweep enters through the offset between the quarter-chord line and the axis line) and
//!   the section pitching moment `Cm0 q c^2` (Raymer Ch. 14: the airfoil moment coefficient is
//!   applied to spanwise strips and summed from the tip; Torenbeek Sec. 11.3.4), at three
//!   cases (positive limit, 1 g at dive speed, negative limit) with the critical one taken at
//!   every station. The closed single-cell box carries `q = T / (2 A)` (Bredt-Batho, Raymer
//!   Eq. 14.47); two spar webs share the vertical shear equally (Torenbeek Sec. 11.3.3) and
//!   carry the torsion shear flow added to it; cover skin is added where the torsion
//!   thickness exceeds the bending cover thickness.
//! * Fuselage vertical-tail case: the required vertical-tail normal force coefficient 0.45 at
//!   the maneuver speed (Raymer Ch. 14, tail loads) gives a side force whose side bending,
//!   shear and torque (`tau = V / (pi R t) + T / (2 pi R^2 t)`, thin circular tube) size the
//!   shell.
//!
//! Limits of this first pass: no concentrated masses; wing structure inertia is not applied to
//! the torque; stringers and frames are not credited on the fuselage; skin shear buckling is
//! not checked. It does not replace a finite-element model; the MYSTRAN and CalculiX hooks in
//! `acd tools` are the higher tier.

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
    /// Compression and shear buckling knockdowns (see module docs). Default false.
    #[serde(default)]
    pub buckling: bool,
    /// Young's modulus (MPa), used as the tangent modulus of the cover panels (Torenbeek 11.7.2: 71 GPa).
    #[serde(default = "d_e")]
    pub elastic_modulus_mpa: f64,
    /// Poisson's ratio for plate shear buckling.
    #[serde(default = "d_nu")]
    pub poisson_ratio: f64,
    /// Farrar efficiency factor `kF` of the stiffened cover (Torenbeek: 0.85 for weight prediction).
    #[serde(default = "d_kf")]
    pub farrar_efficiency: f64,
    /// Cap on the compressive stress of the cover (MPa); Torenbeek recommends 420.
    #[serde(default = "d_sc")]
    pub compression_stress_cap_mpa: f64,
    /// Rib pitch (m); Torenbeek Sec. 11.3.5 gives 0.75 m as typical.
    #[serde(default = "d_rib")]
    pub rib_pitch_m: f64,
    /// Box width between the spars as a fraction of local chord (front spar 15 percent, rear
    /// 60 percent: Torenbeek Synthesis Sec. 7.8.2). Default 0.45.
    #[serde(default = "d_bw")]
    pub box_width_fraction: f64,
    /// Magnitude of the negative limit load factor for the second bending case (default: none).
    #[serde(default)]
    pub n_negative: Option<f64>,
    /// Size spar webs for shear and the closed box for torsion. Default false.
    #[serde(default)]
    pub torsion: bool,
    /// Shear ultimate allowable as a fraction of `ftu` (Torenbeek 11.3.3 takes about half the cover stress).
    #[serde(default = "d_fsu")]
    pub shear_allowable_fraction: f64,
    /// Elastic axis position at the root as a fraction of the root chord.
    #[serde(default = "d_ea")]
    pub elastic_axis_fraction: f64,
    /// Quarter-chord sweep (deg).
    #[serde(default)]
    pub sweep_qc_deg: f64,
    /// Elastic axis sweep (deg); default: parallel to the quarter-chord line.
    #[serde(default)]
    pub elastic_axis_sweep_deg: Option<f64>,
    /// Section pitching moment coefficient about the aerodynamic center (negative nose down).
    #[serde(default)]
    pub cm0: f64,
    /// Dive speed (EAS, m/s) for the `Cm0` torque; needed when `torsion` and `cm0 != 0`.
    #[serde(default)]
    pub dive_speed_eas_ms: Option<f64>,
    /// Vertical tail area (m2) for the fuselage side-load case; give with the next three keys.
    #[serde(default)]
    pub vtail_area_m2: Option<f64>,
    /// Distance from the vertical tail center of pressure to the fuselage section sized (m).
    #[serde(default)]
    pub vtail_arm_m: Option<f64>,
    /// Height of the vertical tail center of pressure above the fuselage axis (m).
    #[serde(default)]
    pub vtail_cp_height_m: Option<f64>,
    /// Maneuver speed (EAS, m/s) for the vertical tail load.
    #[serde(default)]
    pub maneuver_speed_eas_ms: Option<f64>,
    /// Largest 1 g tensile stress of the lower cover for fatigue life (MPa). Torenbeek, Advanced
    /// Aircraft Design, Sec. 11.7.1: 75 for riveted 2024-T3 short-range transports, 110 for
    /// integrally machined long-range ones. Default: no fatigue limit.
    #[serde(default)]
    pub lower_stress_1g_mpa: Option<f64>,
    /// Minimum smeared cover and web thickness of the wing box (mm). Default: none.
    #[serde(default)]
    pub wing_min_gauge_mm: Option<f64>,
    /// Also bend the wing with empty tanks (no fuel relief, lift reduced by the fuel weight) and
    /// size each station for the worse of the two. Default false.
    #[serde(default)]
    pub zero_fuel_case: bool,
    /// Largest hoop stress of the fuselage skin at one cabin differential, for pressurization
    /// cycles (MPa): `t = dp R / stress` (Torenbeek, Advanced Aircraft Design, Eq. 6.6).
    /// Default: no fatigue limit.
    #[serde(default)]
    pub hoop_stress_1p_mpa: Option<f64>,
    /// Also add the pressure's longitudinal stress `dp R / 2t` to the limit bending stress, at
    /// the ultimate factor (14 CFR 25.365(a)). Default false.
    #[serde(default)]
    pub combined_pressure_bending: bool,
}

/// Required vertical tail normal force coefficient at maneuver speed (Raymer Ch. 14, tail loads).
const CN_VTAIL: f64 = 0.45;
const FUSELAGE_STATIONS: usize = 20;
const RHO0: f64 = 1.225;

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
fn d_e() -> f64 {
    71_000.0
}
fn d_nu() -> f64 {
    0.3
}
fn d_kf() -> f64 {
    0.85
}
fn d_sc() -> f64 {
    420.0
}
fn d_rib() -> f64 {
    0.75
}
fn d_bw() -> f64 {
    0.45
}
fn d_fsu() -> f64 {
    0.5
}
fn d_ea() -> f64 {
    0.40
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
    /// Compression buckling sets the upper cover area.
    pub buckling_governs: bool,
    /// Critical torque about the elastic axis at limit (N m); 0 unless `torsion`.
    pub torque_nm: f64,
    /// Spar web thickness (mm); 0 unless `torsion`.
    pub web_mm: f64,
    /// Box width between the spars and cap centroid depth (m).
    pub box_width_m: f64,
    pub box_depth_m: f64,
    /// Smeared (skin plus stringers) thickness of the upper and lower covers (mm).
    pub upper_mm: f64,
    pub lower_mm: f64,
    /// The empty-tank case sets the bending moment here.
    pub zero_fuel_governs: bool,
    /// Margins at the thicknesses above, smallest first (`webs` is empty unless `torsion`).
    pub upper: Vec<Check>,
    pub lower: Vec<Check>,
    pub web: Vec<Check>,
}

/// One failure mode of one part at one station.
#[derive(Clone, Debug, Serialize)]
pub struct Check {
    pub mode: &'static str,
    /// Applied and allowable stress (MPa); both 0 for the minimum gauge.
    pub applied_mpa: f64,
    pub allowable_mpa: f64,
    /// Margin of safety, allowable over applied minus one.
    pub ms: f64,
}

fn stress_check(mode: &'static str, applied_pa: f64, allowable_pa: f64) -> Check {
    Check {
        mode,
        applied_mpa: applied_pa / 1.0e6,
        allowable_mpa: allowable_pa / 1.0e6,
        ms: allowable_pa / applied_pa - 1.0,
    }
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
    /// Spar web material (both webs, both sides); 0 unless `torsion`.
    pub web_kg: f64,
    /// Cover skin added for torsion; 0 unless `torsion`.
    pub torsion_skin_kg: f64,
    /// Critical limit torque at the root (N m).
    pub root_torque_limit_nm: f64,
    pub box_kg: f64,
    /// Tip deflection from cover bending at the limit factor (m), root clamped at the centerline.
    pub tip_deflection_m: f64,
    pub stations: Vec<WingStation>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FuselageResult {
    pub moment_limit_nm: f64,
    pub t_bending_mm: f64,
    pub t_pressure_mm: f64,
    /// Thickness for the vertical tail side-load case (mm); 0 when not given.
    pub t_vtail_mm: f64,
    pub vtail_load_n: f64,
    pub t_used_mm: f64,
    pub governs: &'static str,
    pub shell_kg: f64,
    /// Thickness for the 1P hoop fatigue limit and for bending plus pressure (mm); 0 when off.
    pub t_fatigue_mm: f64,
    pub t_combined_mm: f64,
    /// Margins at `t_used_mm` at the section of largest bending moment, smallest first.
    pub checks: Vec<Check>,
    /// Required thickness from nose to tail (the vertical tail case is not distributed).
    pub stations: Vec<FuselageStation>,
}

/// The shell at one fuselage station.
#[derive(Clone, Debug, Serialize)]
pub struct FuselageStation {
    pub x_m: f64,
    /// Limit bending moment (N m).
    pub moment_nm: f64,
    /// Thickness for bending alone, and for all cases including minimum gauge (mm).
    pub bending_mm: f64,
    pub required_mm: f64,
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

/// Stiffened cover stress (Pa) from the running load `q` (N/m) and rib pitch `r` (m):
/// `kF sqrt(Et q / r)` (Torenbeek, Advanced Aircraft Design, Eq. 11.71), capped.
pub fn cover_stress(q: f64, e_t: f64, rib: f64, kf: f64, cap: f64) -> f64 {
    (kf * (e_t * q / rib).sqrt()).min(cap)
}

/// Bredt-Batho shear flow (N/m) of a closed thin-walled section of enclosed area `a` (m2) under
/// torque `t` (N m): `q = T / (2 A)`, i.e. `tau = T / (2 A t)` (Raymer Eq. 14.47).
pub fn bredt_batho_shear_flow(t: f64, a: f64) -> f64 {
    t / (2.0 * a)
}

/// Simply supported plate shear buckling coefficient `ks = 5.35 + 4 (b/a)^2` (`b` the short side).
pub fn shear_buckling_k(a: f64, b: f64) -> f64 {
    let (long, short) = if a >= b { (a, b) } else { (b, a) };
    5.35 + 4.0 * (short / long).powi(2)
}

/// Web thickness (m) such that `q / t = ks pi^2 E / (12 (1 - nu^2)) (t / h)^2`.
pub fn web_buckling_thickness(q: f64, h: f64, rib: f64, e: f64, nu: f64) -> f64 {
    let k = shear_buckling_k(rib, h) * std::f64::consts::PI.powi(2) / (12.0 * (1.0 - nu * nu));
    (q * h * h / (k * e)).cbrt()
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
        pos("elastic_modulus_mpa", self.elastic_modulus_mpa)?;
        pos("farrar_efficiency", self.farrar_efficiency)?;
        pos(
            "compression_stress_cap_mpa",
            self.compression_stress_cap_mpa,
        )?;
        pos("rib_pitch_m", self.rib_pitch_m)?;
        pos("box_width_fraction", self.box_width_fraction)?;
        pos("shear_allowable_fraction", self.shear_allowable_fraction)?;
        if !(0.0..0.5).contains(&self.poisson_ratio) {
            return Err("[structures] poisson_ratio must be in [0, 0.5)".into());
        }
        if self.box_width_fraction >= 1.0 || !(0.0..1.0).contains(&self.elastic_axis_fraction) {
            return Err(
                "[structures] box_width_fraction and elastic_axis_fraction must be below 1".into(),
            );
        }
        if let Some(n) = self.n_negative {
            pos("n_negative", n)?;
        }
        if self.torsion && self.cm0 != 0.0 && self.dive_speed_eas_ms.is_none() {
            return Err("[structures] torsion with cm0 needs dive_speed_eas_ms".into());
        }
        if let Some(v) = self.dive_speed_eas_ms {
            pos("dive_speed_eas_ms", v)?;
        }
        let vt = [
            self.vtail_area_m2,
            self.vtail_arm_m,
            self.vtail_cp_height_m,
            self.maneuver_speed_eas_ms,
        ];
        if vt.iter().any(Option::is_some) != vt.iter().all(Option::is_some) {
            return Err("[structures] give vtail_area_m2, vtail_arm_m, vtail_cp_height_m and maneuver_speed_eas_ms together".into());
        }
        for (n, v) in [
            ("vtail_area_m2", self.vtail_area_m2),
            ("vtail_arm_m", self.vtail_arm_m),
            ("maneuver_speed_eas_ms", self.maneuver_speed_eas_ms),
        ] {
            if let Some(x) = v {
                pos(n, x)?;
            }
        }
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
        if let Some(v) = self.lower_stress_1g_mpa {
            pos("lower_stress_1g_mpa", v)?;
        }
        if let Some(v) = self.wing_min_gauge_mm {
            pos("wing_min_gauge_mm", v)?;
        }
        if let Some(v) = self.hoop_stress_1p_mpa {
            pos("hoop_stress_1p_mpa", v)?;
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

        // Empty tanks: the fuel weight leaves both the lift and the relief.
        let mut zfw_governs = vec![false; N_PANELS + 1];
        if self.zero_fuel_case && m_fuel > 0.0 {
            let lift_zf = n * (w - 2.0 * m_fuel * G0);
            let (mut v, mut mz) = (0.0, 0.0);
            for i in (0..N_PANELS).rev() {
                let y = ym(i);
                let load = schrenk_lift_per_span(lift_zf, b, lam, y) * dy
                    - n * m_wing * G0 * chord(y) / (cr * (1.0 + lam) / 2.0 * semi) * dy;
                let v_in = v + load;
                mz += 0.5 * (v + v_in) * dy;
                v = v_in;
                shear[i] = f64::max(shear[i], v);
                if mz > moment[i] {
                    moment[i] = mz;
                    zfw_governs[i] = true;
                }
            }
        }

        let ult = self.ultimate_factor;
        let e_mod = self.elastic_modulus_mpa * 1.0e6;
        let n_neg_ratio = self.n_negative.map_or(0.0, |nn| nn / n);
        let t_min = self.wing_min_gauge_mm.unwrap_or(0.0) / 1000.0;
        // Area (m2) for a tension-side limit cap load `p` (N).
        let a_tension = |p: f64| cap_area(p, ult, fty, ftu).0;
        // Stiffened cover stress (Pa) for limit cap load `p` on a cover `wbox` wide, and the
        // area it asks for (0 without `buckling`).
        let a_buckling = |p: f64, wbox: f64| -> (f64, f64) {
            if !self.buckling || p <= 0.0 {
                return (0.0, 0.0);
            }
            let sig = cover_stress(
                ult * p / wbox,
                e_mod,
                self.rib_pitch_m,
                self.farrar_efficiency,
                (self.compression_stress_cap_mpa * 1.0e6).min(ftu),
            );
            (ult * p / sig, sig)
        };
        // 1 g tensile stress limit of the lower cover.
        let a_fatigue = |p: f64| {
            self.lower_stress_1g_mpa
                .map_or(0.0, |s1| p / (n * s1 * 1.0e6))
        };
        // Upper (compression at +n) and lower (tension at +n) cover areas, each also checked
        // against the negative case when `n_negative` is set.
        let covers = |p: f64, wbox: f64| -> (f64, f64, bool) {
            let pn = p * n_neg_ratio;
            let min = t_min * wbox;
            let a_b = a_buckling(p, wbox).0;
            let upper = a_tension(p).max(a_b).max(a_tension(pn)).max(min);
            let lower = a_tension(p)
                .max(a_fatigue(p))
                .max(a_tension(pn))
                .max(a_buckling(pn, wbox).0)
                .max(min);
            (upper, lower, a_b > a_tension(p) && a_b >= upper)
        };
        // Margins of a cover with area `a` under limit cap load `p`.
        let cover_checks = |p: f64, wbox: f64, a: f64, q_t: f64, is_upper: bool| {
            let mut v = Vec::new();
            let pn = p * n_neg_ratio;
            // The case that puts this cover in tension, and the one that compresses it.
            let (p_t, p_c) = if is_upper { (pn, p) } else { (p, pn) };
            if a > 0.0 && p > 0.0 {
                v.push(stress_check("yield at limit load", p / a, fty));
                v.push(stress_check("ultimate strength", ult * p / a, ftu));
                let (_, sig) = a_buckling(p_c, wbox);
                if sig > 0.0 {
                    v.push(stress_check("stiffened panel buckling", ult * p_c / a, sig));
                }
                if let (false, Some(s1)) = (is_upper, self.lower_stress_1g_mpa) {
                    v.push(stress_check(
                        "fatigue, 1 g stress",
                        p_t / (n * a),
                        s1 * 1.0e6,
                    ));
                }
            }
            if q_t > 0.0 && a > 0.0 {
                // Torsion shear on the cover as built (`a` already includes any skin added for it).
                let tau_a = self.shear_allowable_fraction * ftu;
                v.push(stress_check("torsion shear", q_t * wbox / a, tau_a));
            }
            if t_min > 0.0 {
                v.push(Check {
                    mode: "minimum gauge",
                    applied_mpa: 0.0,
                    allowable_mpa: 0.0,
                    ms: a / (wbox * t_min) - 1.0,
                });
            }
            v.sort_by(|x, y| x.ms.total_cmp(&y.ms));
            v
        };

        // Wing torque about the elastic axis (nose up positive), tip inward, per unit load factor
        // and for the pitching moment term; cases n_c in {n, 1 (dive), -n_negative}.
        let mut torque = vec![0.0; N_PANELS + 1];
        if self.torsion {
            let k_taper = 2.0 * cr * (1.0 - lam) / b;
            let tan_qc = self.sweep_qc_deg.to_radians().tan();
            let tan_le = tan_qc + 0.25 * k_taper;
            let tan_ea = self
                .elastic_axis_sweep_deg
                .map_or(tan_qc, |d| d.to_radians().tan());
            let cos_ea = 1.0 / (1.0 + tan_ea * tan_ea).sqrt();
            let q_dive = self.dive_speed_eas_ms.map_or(0.0, |v| 0.5 * RHO0 * v * v);
            let mut a_cum = 0.0;
            let mut b_cum = 0.0;
            let mut cases = vec![n, 1.0];
            if let Some(nn) = self.n_negative {
                cases.push(-nn);
            }
            for i in (0..N_PANELS).rev() {
                let y = ym(i);
                let off =
                    0.25 * chord(y) + y * tan_le - self.elastic_axis_fraction * cr - y * tan_ea;
                let lift_unit = schrenk_lift_per_span(w, b, lam, y) * dy;
                a_cum += -lift_unit * off * cos_ea;
                b_cum += self.cm0 * q_dive * chord(y).powi(2) * dy * cos_ea;
                torque[i] = cases
                    .iter()
                    .map(|nc| (nc * a_cum + b_cum).abs())
                    .fold(0.0, f64::max);
            }
        }
        let tau_a = self.shear_allowable_fraction * ftu;

        let mut stations = Vec::new();
        // Cover flexural rigidity per panel, for the tip deflection.
        let mut curvature = vec![0.0; N_PANELS];
        let (mut vol_caps, mut vol_web, mut vol_skin) = (0.0, 0.0, 0.0);
        for i in 0..N_PANELS {
            let y_in = i as f64 * dy;
            let c = chord(y_in);
            let d = self.box_depth_fraction * self.thickness_to_chord * c;
            let p = moment[i].max(0.0) / d;
            // The moment is at the limit factor, so `p` is the limit cap load.
            let (_, yld) = cap_area(p, ult, fty, ftu);
            let (up, lo, bg) = covers(p, self.box_width_fraction * c);
            let c_mid = chord(ym(i));
            let d_mid = self.box_depth_fraction * self.thickness_to_chord * c_mid;
            let w_mid = self.box_width_fraction * c_mid;
            let p_mid = 0.5 * (moment[i] + moment[i + 1]).max(0.0) / d_mid;
            let (up_m, lo_m, _) = covers(p_mid, w_mid);
            vol_caps += (up_m + lo_m) * dy;
            if up_m > 0.0 && lo_m > 0.0 {
                let i_box = up_m * lo_m / (up_m + lo_m) * d_mid * d_mid;
                curvature[i] = p_mid * d_mid / (e_mod * i_box);
            }
            let mut web_t = 0.0;
            let (mut q_t, mut q_w, mut t_skin) = (0.0, 0.0, 0.0);
            if self.torsion {
                let t_mid = 0.5 * (torque[i] + torque[i + 1]);
                let v_mid = 0.5 * (shear[i] + shear[i + 1]).abs();
                q_t = ult * bredt_batho_shear_flow(t_mid, w_mid * d_mid);
                let q_v = ult * v_mid / (2.0 * d_mid);
                q_w = q_t + q_v;
                web_t = (q_w / tau_a).max(t_min);
                if self.buckling {
                    web_t = web_t.max(web_buckling_thickness(
                        q_w,
                        d_mid,
                        self.rib_pitch_m,
                        e_mod,
                        self.poisson_ratio,
                    ));
                }
                vol_web += 2.0 * d_mid * web_t * dy;
                t_skin = q_t / tau_a;
                for a_c in [up_m, lo_m] {
                    vol_skin += w_mid * (t_skin - a_c / w_mid).max(0.0) * dy;
                }
            }
            if i % (N_PANELS / 20) == 0 {
                let t_node = if self.torsion { torque[i] } else { 0.0 };
                // Margins use the panel-centre loads and geometry the volume is built from.
                let a_up = up_m.max(t_skin * w_mid);
                let a_lo = lo_m.max(t_skin * w_mid);
                let mut web = Vec::new();
                if self.torsion && web_t > 0.0 {
                    let tau = q_w / web_t;
                    web.push(stress_check("shear strength", tau, tau_a));
                    if self.buckling {
                        let k = shear_buckling_k(self.rib_pitch_m, d_mid)
                            * std::f64::consts::PI.powi(2)
                            / (12.0 * (1.0 - self.poisson_ratio.powi(2)));
                        let cr = k * e_mod * (web_t / d_mid).powi(2);
                        web.push(stress_check("shear buckling", tau, cr));
                    }
                    if t_min > 0.0 {
                        web.push(Check {
                            mode: "minimum gauge",
                            applied_mpa: 0.0,
                            allowable_mpa: 0.0,
                            ms: web_t / t_min - 1.0,
                        });
                    }
                    web.sort_by(|x, y| x.ms.total_cmp(&y.ms));
                }
                stations.push(WingStation {
                    y: y_in,
                    chord: c,
                    shear_n: shear[i],
                    moment_nm: moment[i],
                    cap_load_ult_n: ult * p,
                    cap_area_m2: up.max(lo),
                    yield_governs: yld,
                    buckling_governs: bg,
                    torque_nm: t_node,
                    web_mm: web_t * 1000.0,
                    box_width_m: w_mid,
                    box_depth_m: d_mid,
                    upper_mm: a_up / w_mid * 1000.0,
                    lower_mm: a_lo / w_mid * 1000.0,
                    zero_fuel_governs: zfw_governs[i],
                    upper: cover_checks(p_mid, w_mid, a_up, q_t, true),
                    lower: cover_checks(p_mid, w_mid, a_lo, q_t, false),
                    web,
                });
            }
        }
        let (mut slope, mut deflection) = (0.0, 0.0);
        for k in curvature {
            deflection += (slope + 0.5 * k * dy) * dy;
            slope += k * dy;
        }
        // two semispans; `vol_caps` already sums the upper and lower cover
        let bending = 2.0 * vol_caps * self.density_kg_m3;
        let web_kg = 2.0 * vol_web * self.density_kg_m3;
        let skin_kg = 2.0 * vol_skin * self.density_kg_m3;
        let root = &stations[0];
        let wing = WingResult {
            span_m: b,
            root_chord_m: cr,
            n_limit: n,
            root_moment_limit_nm: moment[0],
            root_cap_area_m2: root.cap_area_m2,
            bending_material_kg: bending,
            web_kg,
            torsion_skin_kg: skin_kg,
            root_torque_limit_nm: torque[0],
            box_kg: bending * self.wing_non_optimum_factor + web_kg + skin_kg,
            tip_deflection_m: deflection,
            stations,
        };

        let fuselage = match (self.fuselage_length_m, self.fuselage_diameter_m) {
            (Some(l), Some(dia)) => {
                let r = dia / 2.0;
                let n_f = n.max(self.n_negative.unwrap_or(0.0));
                let m = n_f * self.fuselage_load_fraction * w * l / 8.0;
                // Compression-side shell buckling, Raymer Eq. 14.33 (F = 0.3 E t / R):
                // ult M / (pi R^2 t) = 0.3 E t / R.
                let t_buck = |mm: f64| {
                    if self.buckling {
                        (ult * mm / (0.3 * std::f64::consts::PI * e_mod * r)).sqrt()
                    } else {
                        0.0
                    }
                };
                let t_bs = ult * m / (std::f64::consts::PI * r * r * ftu);
                let t_bk = t_buck(m);
                let t_b = t_bs.max(t_bk);
                let t_p = self.pressure_factor * self.cabin_delta_p_pa * r / ftu;
                let (mut t_vt, mut y_v) = (0.0, 0.0);
                if let (Some(sv), Some(arm), Some(h), Some(va)) = (
                    self.vtail_area_m2,
                    self.vtail_arm_m,
                    self.vtail_cp_height_m,
                    self.maneuver_speed_eas_ms,
                ) {
                    y_v = CN_VTAIL * 0.5 * RHO0 * va * va * sv;
                    let ms = y_v * arm;
                    let t_side = (ult * ms / (std::f64::consts::PI * r * r * ftu)).max(t_buck(ms));
                    // Thin circular tube: peak shear flow of the side force plus Bredt-Batho torque.
                    let tau = ult
                        * (y_v / (std::f64::consts::PI * r)
                            + (y_v * h).abs() / (2.0 * std::f64::consts::PI * r * r));
                    t_vt = t_side.max(tau / (self.shear_allowable_fraction * ftu));
                }
                let t_min = self.min_skin_mm / 1000.0;
                let dp = self.cabin_delta_p_pa;
                let t_fat = self
                    .hoop_stress_1p_mpa
                    .map_or(0.0, |s| dp * r / (s * 1.0e6));
                let area_term = std::f64::consts::PI * r * r;
                let t_comb = |mm: f64| {
                    if self.combined_pressure_bending && dp > 0.0 {
                        ult * (mm / area_term + dp * r / 2.0) / ftu
                    } else {
                        0.0
                    }
                };
                let t_c = t_comb(m);
                let t_shell = t_b.max(t_p).max(t_fat).max(t_c);
                let t = t_shell.max(t_vt).max(t_min);
                let governs = if t == t_min {
                    "minimum gauge"
                } else if t_vt >= t_shell {
                    "vertical tail"
                } else if t_c >= t_shell {
                    "bending plus pressure"
                } else if t_fat >= t_shell {
                    "pressure fatigue"
                } else if t_b >= t_p {
                    if t_bk > t_bs {
                        "bending (buckling)"
                    } else {
                        "bending"
                    }
                } else {
                    "pressure"
                };
                let skin = std::f64::consts::PI
                    * dia
                    * l
                    * self.shell_area_factor
                    * t
                    * self.density_kg_m3;

                let mut checks = Vec::new();
                let bend = ult * m / (area_term * t);
                if bend > 0.0 {
                    checks.push(stress_check("shell bending, ultimate", bend, ftu));
                    if self.buckling {
                        checks.push(stress_check("shell buckling", bend, 0.3 * e_mod * t / r));
                    }
                }
                if dp > 0.0 {
                    let hoop = self.pressure_factor * dp * r / t;
                    checks.push(stress_check("hoop, pressure alone", hoop, ftu));
                    if let Some(s) = self.hoop_stress_1p_mpa {
                        checks.push(stress_check("hoop fatigue, 1P", dp * r / t, s * 1.0e6));
                    }
                    if self.combined_pressure_bending {
                        let sum = ult * (m / area_term + dp * r / 2.0) / t;
                        checks.push(stress_check("bending plus pressure", sum, ftu));
                    }
                }
                for (mode, need) in [("vertical tail", t_vt), ("minimum gauge", t_min)] {
                    if need > 0.0 {
                        checks.push(Check {
                            mode,
                            applied_mpa: 0.0,
                            allowable_mpa: 0.0,
                            ms: t / need - 1.0,
                        });
                    }
                }
                checks.sort_by(|a, b| a.ms.total_cmp(&b.ms));

                // Uniform load on a beam held at the wing (mid-length): M = 4 M_max xi^2, with
                // xi the distance from the nearer end over the length.
                let stations = (0..=FUSELAGE_STATIONS)
                    .map(|i| {
                        let f = i as f64 / FUSELAGE_STATIONS as f64;
                        let xi = f.min(1.0 - f);
                        let mx = 4.0 * m * xi * xi;
                        let tb = (ult * mx / (area_term * ftu)).max(t_buck(mx));
                        let req = tb.max(t_p).max(t_fat).max(t_comb(mx)).max(t_min);
                        FuselageStation {
                            x_m: f * l,
                            moment_nm: mx,
                            bending_mm: tb * 1000.0,
                            required_mm: req * 1000.0,
                        }
                    })
                    .collect();
                Some(FuselageResult {
                    moment_limit_nm: m,
                    t_bending_mm: t_b * 1000.0,
                    t_pressure_mm: t_p * 1000.0,
                    t_vtail_mm: t_vt * 1000.0,
                    vtail_load_n: y_v,
                    t_used_mm: t * 1000.0,
                    governs,
                    shell_kg: skin * self.fuselage_non_optimum_factor,
                    t_fatigue_mm: t_fat * 1000.0,
                    t_combined_mm: t_c * 1000.0,
                    checks,
                    stations,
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
        notes.push(format!(
            "buckling {}, torsion and shear webs {}, negative case {}; no concentrated masses",
            if self.buckling { "on" } else { "off" },
            if self.torsion { "on" } else { "off" },
            if self.n_negative.is_some() {
                "on"
            } else {
                "off"
            },
        ));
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
    fn fuselage_margins_and_stations_agree_with_the_gauge() {
        let base = StructuresSpec {
            fuselage_length_m: Some(30.0),
            fuselage_diameter_m: Some(3.5),
            cabin_delta_p_pa: 58_600.0,
            buckling: true,
            ..StructuresSpec::default()
        };
        let size = |s: &StructuresSpec| s.size(60_000.0, 120.0, Some(2.5)).unwrap();
        let plain = size(&base).fuselage.unwrap();
        let both = size(&StructuresSpec {
            hoop_stress_1p_mpa: Some(60.0),
            combined_pressure_bending: true,
            ..base
        })
        .fuselage
        .unwrap();
        // dp R / sigma = 58.6 kPa * 1.75 m / 60 MPa
        assert!(
            (both.t_fatigue_mm - 1.709).abs() < 0.001,
            "{}",
            both.t_fatigue_mm
        );
        assert!(both.t_used_mm >= plain.t_used_mm);
        for f in [&plain, &both] {
            assert!(f.checks[0].ms.abs() < 1e-6, "{:?}", f.checks);
            let mid = &f.stations[f.stations.len() / 2];
            assert!((mid.required_mm - f.t_used_mm).abs() < 1e-9);
            assert_eq!(f.stations[0].moment_nm, 0.0);
        }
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

    /// Torenbeek Eq. 11.71 with kF = 0.85 and Et = 71 GPa: a cover running load of 1000 N/mm over a
    /// 0.75 m rib pitch is a structural index of 1000/750 = 1.333 MPa, so
    /// sigma = 0.85 sqrt(71,000 x 1.333) = 261.5 MPa; a heavy load hits the 420 MPa cap.
    #[test]
    fn cover_stress_follows_farrar_and_caps() {
        let s = cover_stress(1.0e6, 71.0e9, 0.75, 0.85, 420.0e6) / 1.0e6;
        assert!((s - 261.5).abs() < 0.2, "{s}");
        // kF = 1, index 1 MPa: sqrt(71,000) = 266.5 MPa.
        let s = cover_stress(1.0e6, 71.0e9, 1.0, 1.0, 1.0e12) / 1.0e6;
        assert!((s - 71_000.0_f64.sqrt()).abs() < 1e-6, "{s}");
        let s = cover_stress(5.0e6, 71.0e9, 0.75, 0.85, 420.0e6) / 1.0e6;
        assert_eq!(s, 420.0);
    }

    /// Simply supported plate in shear: ks = 9.35 for a square plate, 5.35 for a long one
    /// (Timoshenko and Gere); a 1 mm web 0.2 m deep in an aluminium (E = 71 GPa, nu = 0.3)
    /// bay as long as it is deep carries tau_cr = 9.35 pi^2 E / (12 (1 - nu^2)) (t/b)^2 = 14.9 MPa.
    #[test]
    fn plate_shear_buckling_values() {
        assert!((shear_buckling_k(0.2, 0.2) - 9.35).abs() < 1e-12);
        assert!((shear_buckling_k(1.0e9, 0.2) - 5.35).abs() < 1e-6);
        let t = web_buckling_thickness(14.9e6 * 0.001, 0.2, 0.2, 71.0e9, 0.3);
        assert!((t - 0.001).abs() < 2e-5, "{t}");
    }

    /// Raymer Eq. 14.47: a 100 mm radius, 2 mm tube under 1 kN m: tau = T/(2 A t) = 7.96 MPa.
    #[test]
    fn bredt_batho_tube() {
        let a = std::f64::consts::PI * 0.1 * 0.1;
        let tau = bredt_batho_shear_flow(1000.0, a) / 0.002;
        assert!((tau / 1.0e6 - 7.958).abs() < 0.01, "{tau}");
    }

    fn rect_wing() -> StructuresSpec {
        StructuresSpec {
            taper_ratio: 1.0,
            wing_mass_fraction: 0.0,
            torsion: true,
            ..Default::default()
        }
    }

    /// Straight rectangular wing, aerodynamic center at 0.25 c and elastic axis at 0.40 c: the
    /// lift acts 0.15 c ahead of the axis, so the root torque is 0.15 c (n W / 2) nose up.
    #[test]
    fn wing_torque_from_lift_offset() {
        let r = rect_wing().size(1000.0, 16.0, Some(3.8)).unwrap().wing;
        let expect = 0.15 * r.root_chord_m * 3.8 * 1000.0 * G0 / 2.0;
        assert!(
            (r.root_torque_limit_nm - expect).abs() / expect < 0.005,
            "{} vs {expect}",
            r.root_torque_limit_nm
        );
    }

    /// With the elastic axis on the aerodynamic center the lift carries no torque, leaving
    /// the section moment `Cm0 q c^2` per span: T = |Cm0| q c^2 b / 2 at the root.
    #[test]
    fn wing_torque_from_cm0() {
        let s = StructuresSpec {
            elastic_axis_fraction: 0.25,
            cm0: -0.05,
            dive_speed_eas_ms: Some(150.0),
            ..rect_wing()
        };
        let r = s.size(1000.0, 16.0, Some(3.8)).unwrap().wing;
        let q = 0.5 * 1.225 * 150.0 * 150.0;
        let expect = 0.05 * q * r.root_chord_m.powi(2) * r.span_m / 2.0;
        assert!(
            (r.root_torque_limit_nm - expect).abs() / expect < 0.005,
            "{} vs {expect}",
            r.root_torque_limit_nm
        );
    }

    /// Sweeping the elastic axis aft relative to the quarter-chord line moves the lift
    /// forward of the axis outboard, raising the torque of a straight wing.
    #[test]
    fn elastic_axis_sweep_changes_torque() {
        let a = rect_wing().size(1000.0, 16.0, Some(3.8)).unwrap().wing;
        let s = StructuresSpec {
            elastic_axis_sweep_deg: Some(10.0),
            ..rect_wing()
        };
        let b = s.size(1000.0, 16.0, Some(3.8)).unwrap().wing;
        assert!(b.root_torque_limit_nm > 1.2 * a.root_torque_limit_nm);
    }

    /// A cover sized by bending keeps a spare margin in torsion shear; it does not read as critical.
    #[test]
    fn torsion_margin_uses_the_cover_as_built() {
        let spec = StructuresSpec {
            torsion: true,
            ..StructuresSpec::default()
        };
        let r = spec.size(1200.0, 16.0, Some(3.8)).expect("size");
        let root = &r.wing.stations[0];
        let t = root
            .upper
            .iter()
            .find(|c| c.mode == "torsion shear")
            .expect("torsion check");
        assert!(t.ms > 0.1, "torsion margin {}", t.ms);
        assert_ne!(root.upper[0].mode, "torsion shear");
    }

    #[test]
    fn torsion_adds_web_and_skin_material_only_when_on() {
        let off = StructuresSpec::default()
            .size(1000.0, 16.0, Some(3.8))
            .unwrap();
        assert_eq!(off.wing.web_kg, 0.0);
        let on = StructuresSpec {
            torsion: true,
            cm0: -0.05,
            dive_speed_eas_ms: Some(150.0),
            ..Default::default()
        }
        .size(1000.0, 16.0, Some(3.8))
        .unwrap();
        assert!(on.wing.web_kg > 0.0);
        assert_eq!(on.wing.bending_material_kg, off.wing.bending_material_kg);
        assert!(on.wing.box_kg > off.wing.box_kg);
    }

    #[test]
    fn buckling_and_negative_case_only_add_weight() {
        let base = StructuresSpec::default()
            .size(1000.0, 16.0, Some(3.8))
            .unwrap();
        let buck = StructuresSpec {
            buckling: true,
            ..Default::default()
        }
        .size(1000.0, 16.0, Some(3.8))
        .unwrap();
        assert!(buck.wing.bending_material_kg > base.wing.bending_material_kg);
        // A negative case no larger than the positive one cannot raise bare tension-only caps.
        let neg = StructuresSpec {
            n_negative: Some(1.5),
            ..Default::default()
        }
        .size(1000.0, 16.0, Some(3.8))
        .unwrap();
        assert_eq!(neg.wing.bending_material_kg, base.wing.bending_material_kg);
        // With buckling the upper cover is compression sized, so the negative case (tension
        // sized) matters only if it exceeds it; the weight cannot fall.
        let both = StructuresSpec {
            buckling: true,
            n_negative: Some(3.8),
            ..Default::default()
        }
        .size(1000.0, 16.0, Some(3.8))
        .unwrap();
        assert!(both.wing.bending_material_kg >= buck.wing.bending_material_kg);
    }

    /// Raymer Ch. 14: vertical tail Cn = 0.45 at maneuver speed. S = 10 m2 at 100 m/s EAS:
    /// Y = 0.45 x 0.5 x 1.225 x 100^2 x 10 = 27,562 N.
    #[test]
    fn vertical_tail_load_and_shell() {
        let s = StructuresSpec {
            fuselage_length_m: Some(10.0),
            fuselage_diameter_m: Some(1.5),
            min_skin_mm: 0.1,
            vtail_area_m2: Some(10.0),
            vtail_arm_m: Some(6.0),
            vtail_cp_height_m: Some(1.5),
            maneuver_speed_eas_ms: Some(100.0),
            ..Default::default()
        };
        let f = s.size(2000.0, 16.0, Some(3.8)).unwrap().fuselage.unwrap();
        assert!(
            (f.vtail_load_n - 27_562.5).abs() < 0.1,
            "{}",
            f.vtail_load_n
        );
        assert!(f.t_vtail_mm > 0.0);
        assert!(f.t_used_mm >= f.t_vtail_mm);
    }

    /// Raymer Eq. 14.33: F = 0.3 E t / R. With the bending stress equal to it,
    /// t = sqrt(ult M / (0.3 pi E R)); a 3 m, 1 mm shell in aluminium crips at 0.3 x 71e9 x 0.001 / 1.5 = 14.2 MPa.
    #[test]
    fn fuselage_crippling_governs_a_big_light_shell() {
        let mk = |buckling| StructuresSpec {
            fuselage_length_m: Some(30.0),
            fuselage_diameter_m: Some(3.0),
            min_skin_mm: 0.1,
            buckling,
            ..Default::default()
        };
        let a = mk(false)
            .size(20_000.0, 60.0, Some(2.5))
            .unwrap()
            .fuselage
            .unwrap();
        let b = mk(true)
            .size(20_000.0, 60.0, Some(2.5))
            .unwrap()
            .fuselage
            .unwrap();
        assert!(b.t_used_mm > a.t_used_mm);
        let r = 1.5;
        let t = b.t_bending_mm / 1000.0;
        let stress = 1.5 * b.moment_limit_nm / (std::f64::consts::PI * r * r * t);
        assert!((stress / (0.3 * 71.0e9 * t / r) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn needs_a_load_factor() {
        assert!(StructuresSpec::default().size(1000.0, 16.0, None).is_err());
    }

    fn sizing_spec(extra: &str) -> StructuresSpec {
        toml::from_str(&format!(
            "n_limit = 2.5\nwing_fuel_kg = 10000\nbuckling = true\ntorsion = true\n{extra}"
        ))
        .expect("spec")
    }

    /// Every station is sized by its tightest mode, so the smallest margin there is zero.
    #[test]
    fn governing_margin_is_zero_and_none_is_negative() {
        let r = sizing_spec("lower_stress_1g_mpa = 110")
            .size(70_000.0, 125.0, None)
            .expect("size");
        for st in &r.wing.stations {
            for part in [&st.upper, &st.lower, &st.web] {
                assert!(part[0].ms.abs() < 1e-9, "{:?}", part[0]);
                assert!(part.iter().all(|c| c.ms > -1e-9));
            }
        }
        assert!(r.wing.tip_deflection_m > 0.0);
    }

    /// Torenbeek 11.7.1: a 1 g stress limit below the static allowable adds lower-cover material,
    /// and at the root it governs.
    #[test]
    fn fatigue_limit_thickens_the_lower_cover() {
        let base = sizing_spec("").size(70_000.0, 125.0, None).expect("size");
        let fat = sizing_spec("lower_stress_1g_mpa = 75")
            .size(70_000.0, 125.0, None)
            .expect("size");
        assert!(fat.wing.stations[0].lower_mm > base.wing.stations[0].lower_mm);
        assert_eq!(fat.wing.stations[0].lower[0].mode, "fatigue, 1 g stress");
    }

    #[test]
    fn minimum_gauge_floors_the_covers() {
        let r = sizing_spec("wing_min_gauge_mm = 1.0")
            .size(70_000.0, 125.0, None)
            .expect("size");
        let tip = r.wing.stations.last().expect("stations");
        assert!(tip.upper_mm >= 1.0 - 1e-9 && tip.lower_mm >= 1.0 - 1e-9 && tip.web_mm >= 1.0);
    }

    /// With fuel in the wing, emptying the tanks removes relief but also lift; the envelope can
    /// only keep or raise each station's moment.
    #[test]
    fn zero_fuel_case_never_lowers_the_moment() {
        let a = sizing_spec("").size(70_000.0, 125.0, None).expect("size");
        let b = sizing_spec("zero_fuel_case = true")
            .size(70_000.0, 125.0, None)
            .expect("size");
        for (x, y) in a.wing.stations.iter().zip(&b.wing.stations) {
            assert!(y.moment_nm >= x.moment_nm - 1e-6);
        }
    }
}
