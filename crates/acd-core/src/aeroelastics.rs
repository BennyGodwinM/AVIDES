//! Aeroelastics first look: wing divergence and flutter speed margins against VD from
//! frequency estimates, with no aeroelastic solver. Report-only; it never affects sizing.
//!
//! Two closed forms, both checked against public sources:
//!
//! * **Divergence** of the typical section (a rigid chord on a torsional spring about an elastic
//!   axis `e` behind the aerodynamic centre): `q_D = K_theta / (e S a)` with `a` the
//!   lift-curve slope. Source: Georgia Tech aeroelasticity resource, "Divergence" worked example
//!   (`k = 50 lb in/rad`, NACA 0006, `a = 6.30`, 2 ft by 4 in, pivot `c/4` behind the
//!   aerodynamic centre gives `q_D = 11.9 lb/ft2`); the same expression is the standard
//!   typical-section result of Bisplinghoff, Ashley and Halfman and of Wright and Cooper. Here
//!   the section is taken per unit span, `K_theta = m' (r c)^2 w_a^2`, which reduces to
//!   `q_D = m' r^2 w_a^2 / ((e/c) a)` (`m'` mass per span, `r` radius of gyration in chords,
//!   `w_a` first torsion frequency). That mass-and-frequency reduction is the arithmetic
//!   `K = I w^2`; its use for a whole wing is an engineering approximation.
//! * **Flutter** by the flutter speed index of the AGARD 445.6 wing report (Yates 1987, NASA
//!   TM 100492) as defined in the open literature: `FSI = V_f / (b_s w_a sqrt(mu))`, `b_s` the
//!   root semi-chord, `w_a` the first torsion frequency, and `mu = m / (rho V_cone)` with `V_cone`
//!   the conical frustum whose end diameters are the root and tip chords and whose height is the
//!   semispan (for AGARD 445.6: `b_s = 0.2794 m`, root chord 0.5587 m, tip 0.3682 m, semispan
//!   0.762 m). Because `V_f sqrt(rho)` is constant at fixed `FSI`, the equivalent-airspeed
//!   flutter speed is `FSI b_s w_a sqrt(m / (rho0 V_cone))`, independent of altitude.
//!   The index itself is not tabulated here: AGARD 445.6 gives it only as a curve against Mach
//!   number, so the report states the index a design needs (`FSI_required`) and, when the user
//!   supplies an index from a test or a flutter solution, the margin.
//!
//! Requirement: 14 CFR 25.629(b)(1) enlarges the `VD/MD` envelope by 15 % in equivalent airspeed
//! for the stability margin, so the default `margin_factor` is 1.15 on VD. MIL-A-8870 was not
//! verified and is not cited.
//!
//! Not modelled: sweep, compressibility, control-surface or store flutter, fuselage and tail
//! flutter, and bending-torsion coupling. The torsion frequency drives everything, so use
//! a ground vibration estimate or the MYSTRAN/CalculiX hooks for it. `acd aeroelastics --aswing`
//! can fold in flutter and divergence speeds from an ASWING run (partly verified deck, see
//! `acd-tools`); [`AeroelasticsResult::with_external`] compares them with the same requirement.

use serde::{Deserialize, Serialize};

const RHO0: f64 = 1.225;

/// `[aeroelastics]` project section.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AeroelasticsSpec {
    /// First wing torsion frequency (Hz). Required.
    pub torsion_frequency_hz: f64,
    /// First wing bending frequency (Hz); only reported as the frequency ratio.
    #[serde(default)]
    pub bending_frequency_hz: Option<f64>,
    #[serde(default = "d_ar")]
    pub aspect_ratio: f64,
    #[serde(default = "d_taper")]
    pub taper_ratio: f64,
    /// Total wing structural mass (kg, both sides). Alternative: `wing_mass_fraction`.
    #[serde(default)]
    pub wing_mass_kg: Option<f64>,
    /// Wing mass as a fraction of the sized takeoff mass.
    #[serde(default)]
    pub wing_mass_fraction: Option<f64>,
    /// Elastic axis behind the aerodynamic centre, in chords (`e/c`). Needed for divergence.
    #[serde(default)]
    pub ea_offset_chords: Option<f64>,
    /// Section radius of gyration about the elastic axis in chords. Needed for divergence.
    #[serde(default)]
    pub radius_of_gyration_chords: Option<f64>,
    /// Wing lift-curve slope per radian (default 5.0, the `[loads]` default).
    #[serde(default = "d_a")]
    pub cl_alpha_per_rad: f64,
    /// Flutter speed index from a test or solver (AGARD 445.6 style), for the flutter margin.
    #[serde(default)]
    pub flutter_speed_index: Option<f64>,
    /// Dive speed VD (m/s EAS). Default: from `[loads]`.
    #[serde(default)]
    pub vd_eas_ms: Option<f64>,
    /// Required factor on VD (default 1.15, 14 CFR 25.629(b)(1)).
    #[serde(default = "d_margin")]
    pub margin_factor: f64,
}

fn d_ar() -> f64 {
    8.0
}
fn d_taper() -> f64 {
    0.4
}
fn d_a() -> f64 {
    5.0
}
fn d_margin() -> f64 {
    1.15
}

#[derive(Clone, Debug, Serialize)]
pub struct DivergenceResult {
    pub q_divergence_pa: f64,
    pub v_divergence_eas_ms: f64,
    pub ratio_to_vd: f64,
    pub meets_requirement: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct FlutterResult {
    pub root_semichord_m: f64,
    pub mass_ratio_at_sea_level: f64,
    /// Index a design must reach for `margin_factor * VD`.
    pub fsi_required: f64,
    pub fsi_given: Option<f64>,
    pub v_flutter_eas_ms: Option<f64>,
    pub ratio_to_vd: Option<f64>,
    pub meets_requirement: Option<bool>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AeroelasticsResult {
    pub span_m: f64,
    pub root_chord_m: f64,
    pub tip_chord_m: f64,
    pub vd_eas_ms: f64,
    pub required_eas_ms: f64,
    pub frequency_ratio_bending_to_torsion: Option<f64>,
    pub divergence: Option<DivergenceResult>,
    pub flutter: Option<FlutterResult>,
    /// Flutter/divergence speeds from an external solver (ASWING), when supplied.
    pub external: Option<ExternalResult>,
    pub notes: Vec<String>,
}

/// Flutter and divergence speeds computed by an external aeroelastic solver, in m/s EAS,
/// compared with the required `margin_factor * VD`.
#[derive(Clone, Debug, Serialize)]
pub struct ExternalResult {
    pub source: String,
    pub v_flutter_eas_ms: Option<f64>,
    pub flutter_ratio_to_vd: Option<f64>,
    pub flutter_meets_requirement: Option<bool>,
    pub v_divergence_eas_ms: Option<f64>,
    pub divergence_ratio_to_vd: Option<f64>,
    pub divergence_meets_requirement: Option<bool>,
}

impl AeroelasticsResult {
    /// Fold in solver speeds (m/s EAS). The closed-form results stay for comparison.
    pub fn with_external(
        mut self,
        source: &str,
        v_flutter: Option<f64>,
        v_divergence: Option<f64>,
    ) -> Self {
        let req = self.required_eas_ms;
        let vd = self.vd_eas_ms;
        self.external = Some(ExternalResult {
            source: source.to_string(),
            v_flutter_eas_ms: v_flutter,
            flutter_ratio_to_vd: v_flutter.map(|v| v / vd),
            flutter_meets_requirement: v_flutter.map(|v| v >= req),
            v_divergence_eas_ms: v_divergence,
            divergence_ratio_to_vd: v_divergence.map(|v| v / vd),
            divergence_meets_requirement: v_divergence.map(|v| v >= req),
        });
        self
    }
}

/// Typical-section divergence dynamic pressure `q_D = K_theta / (e S a)` (any consistent units).
pub fn divergence_q(k_theta: f64, e: f64, s: f64, a: f64) -> f64 {
    k_theta / (e * s * a)
}

/// Volume of the conical frustum with end diameters `d1`, `d2` and height `h`.
pub fn frustum_volume(d1: f64, d2: f64, h: f64) -> f64 {
    std::f64::consts::PI * h / 12.0 * (d1 * d1 + d1 * d2 + d2 * d2)
}

impl AeroelasticsSpec {
    pub fn check(&self) -> Result<(), String> {
        let pos = |n: &str, v: f64| {
            if v.is_nan() || v <= 0.0 {
                Err(format!("[aeroelastics] {n} must be positive"))
            } else {
                Ok(())
            }
        };
        pos("torsion_frequency_hz", self.torsion_frequency_hz)?;
        pos("aspect_ratio", self.aspect_ratio)?;
        pos("cl_alpha_per_rad", self.cl_alpha_per_rad)?;
        pos("margin_factor", self.margin_factor)?;
        for (n, v) in [
            ("bending_frequency_hz", self.bending_frequency_hz),
            ("wing_mass_kg", self.wing_mass_kg),
            ("wing_mass_fraction", self.wing_mass_fraction),
            ("ea_offset_chords", self.ea_offset_chords),
            ("radius_of_gyration_chords", self.radius_of_gyration_chords),
            ("flutter_speed_index", self.flutter_speed_index),
            ("vd_eas_ms", self.vd_eas_ms),
        ] {
            if let Some(x) = v {
                pos(n, x)?;
            }
        }
        if !(self.taper_ratio > 0.0 && self.taper_ratio <= 1.0) {
            return Err("[aeroelastics] taper_ratio must be in (0, 1]".into());
        }
        if self.wing_mass_kg.is_some() && self.wing_mass_fraction.is_some() {
            return Err("[aeroelastics] give wing_mass_kg or wing_mass_fraction, not both".into());
        }
        Ok(())
    }

    /// Evaluate at takeoff mass `w0_kg`, wing area `s` (m2) and dive speed `vd` (m/s EAS, from
    /// `[loads]`; `vd_eas_ms` in the table overrides it).
    pub fn evaluate(
        &self,
        w0_kg: f64,
        s: f64,
        vd_loads: Option<f64>,
    ) -> Result<AeroelasticsResult, String> {
        self.check()?;
        let vd = self
            .vd_eas_ms
            .or(vd_loads)
            .ok_or("[aeroelastics] needs VD: add a [loads] table (vc_eas_ms) or set vd_eas_ms")?;
        let w_a = 2.0 * std::f64::consts::PI * self.torsion_frequency_hz;
        let b = (self.aspect_ratio * s).sqrt();
        let c_root = 2.0 * s / (b * (1.0 + self.taper_ratio));
        let c_tip = self.taper_ratio * c_root;
        let v_req = self.margin_factor * vd;
        let mut notes = vec![
            "preliminary first look: unswept, incompressible, wing only; not a flutter clearance"
                .to_string(),
        ];
        let wing_mass = self
            .wing_mass_kg
            .or(self.wing_mass_fraction.map(|f| f * w0_kg));

        let divergence = match (
            wing_mass,
            self.ea_offset_chords,
            self.radius_of_gyration_chords,
        ) {
            (Some(m), Some(e), Some(r)) => {
                let m_span = m / b;
                let q = m_span * r * r * w_a * w_a / (e * self.cl_alpha_per_rad);
                let v = (2.0 * q / RHO0).sqrt();
                Some(DivergenceResult {
                    q_divergence_pa: q,
                    v_divergence_eas_ms: v,
                    ratio_to_vd: v / vd,
                    meets_requirement: v >= v_req,
                })
            }
            _ => {
                notes.push("divergence skipped: needs a wing mass, ea_offset_chords and radius_of_gyration_chords".into());
                None
            }
        };

        let flutter = match wing_mass {
            Some(m) => {
                let panel = m / 2.0;
                let vol = frustum_volume(c_root, c_tip, b / 2.0);
                let b_s = 0.5 * c_root;
                let mu_sl = panel / (RHO0 * vol);
                let scale = b_s * w_a * (panel / (RHO0 * vol)).sqrt();
                // Equivalent airspeed at flutter is FSI * b_s w_a sqrt(m / (rho0 V)).
                let v_f = self.flutter_speed_index.map(|f| f * scale);
                Some(FlutterResult {
                    root_semichord_m: b_s,
                    mass_ratio_at_sea_level: mu_sl,
                    fsi_required: v_req / scale,
                    fsi_given: self.flutter_speed_index,
                    v_flutter_eas_ms: v_f,
                    ratio_to_vd: v_f.map(|v| v / vd),
                    meets_requirement: v_f.map(|v| v >= v_req),
                })
            }
            None => {
                notes.push("flutter skipped: needs wing_mass_kg or wing_mass_fraction".into());
                None
            }
        };
        if flutter.as_ref().is_some_and(|f| f.fsi_given.is_none()) {
            notes.push("no flutter_speed_index given: FSI_required is the index the wing must exceed; AGARD 445.6 (Yates 1987) plots it against Mach number".into());
        }
        Ok(AeroelasticsResult {
            span_m: b,
            root_chord_m: c_root,
            tip_chord_m: c_tip,
            vd_eas_ms: vd,
            required_eas_ms: v_req,
            frequency_ratio_bending_to_torsion: self
                .bending_frequency_hz
                .map(|f| f / self.torsion_frequency_hz),
            divergence,
            flutter,
            external: None,
            notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Georgia Tech aeroelasticity resource, Divergence example: k = 50 lb in/rad, a = 6.30,
    /// 2 ft x 4 in planform, pivot c/4 aft of the aerodynamic centre -> q_D = 11.9 lb/ft2.
    #[test]
    fn divergence_matches_published_example() {
        let s = 24.0 * 4.0; // in2
        let q_psi = divergence_q(50.0, 1.0, s, 6.30);
        assert!((q_psi * 144.0 - 11.9).abs() < 0.05, "{}", q_psi * 144.0);
    }

    /// AGARD 445.6: root chord 0.5587 m, tip 0.3682 m, semispan 0.762 m, so b_s = 0.2794 m.
    #[test]
    fn agard_445_6_semichord_and_frustum() {
        assert!((0.5587_f64 / 2.0 - 0.2794).abs() < 1e-4);
        let v = frustum_volume(0.5587, 0.3682, 0.762);
        assert!((v - 0.1303).abs() < 1e-3, "{v}");
    }

    fn spec() -> AeroelasticsSpec {
        toml::from_str(
            "torsion_frequency_hz = 12.0\nwing_mass_fraction = 0.1\nea_offset_chords = 0.1\nradius_of_gyration_chords = 0.3\nflutter_speed_index = 0.45\nvd_eas_ms = 100.0\n",
        )
        .unwrap()
    }

    #[test]
    fn flutter_index_round_trips() {
        let r = spec().evaluate(1000.0, 16.0, None).unwrap();
        let f = r.flutter.unwrap();
        let vf = f.v_flutter_eas_ms.unwrap();
        // FSI needed for VF itself is the given index.
        assert!(
            (f.fsi_required * f.v_flutter_eas_ms.unwrap() / r.required_eas_ms - 0.45).abs() < 1e-9
        );
        assert!((r.required_eas_ms - 115.0).abs() < 1e-9);
        assert!(vf > 0.0 && r.divergence.is_some());
    }

    #[test]
    fn external_speeds_use_the_same_margin() {
        let r = spec().evaluate(1000.0, 16.0, None).unwrap().with_external(
            "ASWING",
            Some(120.0),
            Some(110.0),
        );
        let x = r.external.unwrap();
        assert_eq!(x.flutter_meets_requirement, Some(true)); // 120 >= 1.15 x 100
        assert_eq!(x.divergence_meets_requirement, Some(false));
        assert!((x.flutter_ratio_to_vd.unwrap() - 1.2).abs() < 1e-12);
    }

    #[test]
    fn needs_vd_and_rejects_both_masses() {
        let mut s = spec();
        s.vd_eas_ms = None;
        assert!(s.evaluate(1000.0, 16.0, None).is_err());
        s.wing_mass_kg = Some(50.0);
        assert!(s.check().is_err());
    }
}
