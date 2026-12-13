//! Design-level static stability and tail sizing (no time simulation).
//!
//! Report-only, like the component weight buildup: it never changes the constraint diagram or
//! the optimizer. From the sized wing area and the `[stability]` geometry it gives the tail
//! areas that meet the volume coefficients (Raymer Table 6.4), the neutral point and static
//! margin, Cm_alpha, and the main lateral-directional derivatives, then checks them against
//! textbook ranges. The AVL tool (`acd tools run avl`) gives the vortex-lattice values for the
//! same geometry to compare against.
//!
//! Method (all subsonic, power off, rigid):
//! - lift slopes: Helmbold/DATCOM form as in Raymer Eq. 12.6 (`lift_slope`);
//! - downwash gradient: `d eps / d alpha = 2 CLa_w / (pi AR)` (Nicolai Ch. 21 / Raymer Ch. 16);
//! - neutral point: Raymer Eq. 16.9 without propeller/inlet terms, plus the Munk apparent-mass
//!   fuselage term (Nelson, Flight Stability and Automatic Control, Ch. 2) that moves it
//!   forward;
//! - fin: `Cn_beta_v = eta_v CLa_v (S_v l_v / S b)` and the fuselage term
//!   `Cn_beta_wf = -1.3 Vol_f / (S b) (D_f / W_f)` (Nelson Ch. 3);
//! - dihedral: strip theory for a tapered wing, `Cl_beta = -CLa Gamma (1 + 2 taper) /
//!   (6 (1 + taper))`; sweep, wing height and fuselage interference are not included, so
//!   AVL (or VSPAERO) should be preferred for Cl_beta.

use serde::{Deserialize, Serialize};

/// Aircraft class for typical tail volume coefficients and static margin bands.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TailClass {
    Sailplane,
    Homebuilt,
    #[default]
    GaSingle,
    GaTwin,
    Agricultural,
    TwinTurboprop,
    FlyingBoat,
    JetTrainer,
    JetFighter,
    MilitaryCargo,
    JetTransport,
}

impl TailClass {
    /// Raymer Table 6.4: (horizontal, vertical) tail volume coefficients.
    pub fn typical_volumes(self) -> (f64, f64) {
        match self {
            TailClass::Sailplane => (0.50, 0.02),
            TailClass::Homebuilt => (0.50, 0.04),
            TailClass::GaSingle => (0.70, 0.04),
            TailClass::GaTwin => (0.80, 0.07),
            TailClass::Agricultural => (0.50, 0.04),
            TailClass::TwinTurboprop => (0.90, 0.08),
            TailClass::FlyingBoat => (0.70, 0.06),
            TailClass::JetTrainer => (0.70, 0.06),
            TailClass::JetFighter => (0.40, 0.09),
            TailClass::MilitaryCargo => (1.00, 0.08),
            TailClass::JetTransport => (1.00, 0.09),
        }
    }

    /// Static margin band (fraction of MAC) the textbooks regard as normal, aft-most CG.
    /// Raymer Ch. 16: transports 5 to 10 %, Cessna 172 about 19 %, early fighters about 5 %,
    /// relaxed-stability fighters 0 to -15 % with a flight control system.
    pub fn static_margin_band(self) -> (f64, f64) {
        match self {
            TailClass::JetFighter => (-0.15, 0.10),
            TailClass::JetTransport | TailClass::MilitaryCargo | TailClass::TwinTurboprop => {
                (0.05, 0.15)
            }
            _ => (0.05, 0.25),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct StabilityInputs {
    pub class: TailClass,
    pub aspect_ratio: f64,
    pub taper: f64,
    /// Quarter-chord sweep (deg).
    pub sweep_quarter_deg: f64,
    pub dihedral_deg: f64,
    /// Cruise Mach number for the lift slopes.
    pub mach: f64,
    /// Horizontal tail volume coefficient; zero takes the class typical value.
    pub htail_volume: f64,
    /// Vertical tail volume coefficient; zero takes the class typical value.
    pub vtail_volume: f64,
    pub htail_aspect_ratio: f64,
    pub vtail_aspect_ratio: f64,
    pub tail_sweep_quarter_deg: f64,
    /// Dynamic pressure ratio at the horizontal tail.
    pub tail_efficiency: f64,
    /// Fuselage length (m); zero: 0.75 of the wing span.
    pub fuselage_length_m: f64,
    /// Fuselage equivalent diameter (m); zero: 0.12 of the fuselage length.
    pub fuselage_diameter_m: f64,
    /// Tail arm (wing quarter-MAC to tail quarter-chord) over fuselage length.
    /// Raymer: 0.6 front propeller, 0.5 to 0.55 wing engines, 0.45 to 0.5 aft engines.
    pub tail_arm_fuselage_frac: f64,
    /// Wing aerodynamic centre, fraction of MAC.
    pub wing_ac_mac: f64,
    /// CG of the aircraft as a fraction of the MAC (from the MAC leading edge).
    pub cg_mac: f64,
}

impl Default for StabilityInputs {
    fn default() -> Self {
        StabilityInputs {
            class: TailClass::GaSingle,
            aspect_ratio: 8.0,
            taper: 0.45,
            sweep_quarter_deg: 0.0,
            dihedral_deg: 3.0,
            mach: 0.2,
            htail_volume: 0.0,
            vtail_volume: 0.0,
            htail_aspect_ratio: 4.0,
            vtail_aspect_ratio: 1.5,
            tail_sweep_quarter_deg: 10.0,
            tail_efficiency: 0.9,
            fuselage_length_m: 0.0,
            fuselage_diameter_m: 0.0,
            tail_arm_fuselage_frac: 0.6,
            wing_ac_mac: 0.25,
            cg_mac: 0.25,
        }
    }
}

impl StabilityInputs {
    pub fn check(&self) -> Result<(), String> {
        let ok = self.aspect_ratio > 1.0
            && self.taper > 0.0
            && self.taper <= 1.5
            && self.htail_aspect_ratio > 0.5
            && self.vtail_aspect_ratio > 0.3
            && self.tail_efficiency > 0.0
            && self.tail_efficiency <= 1.2
            && self.tail_arm_fuselage_frac > 0.1
            && self.tail_arm_fuselage_frac < 1.0
            && (0.0..1.0).contains(&self.mach)
            && self.htail_volume >= 0.0
            && self.vtail_volume >= 0.0
            && self.fuselage_length_m >= 0.0
            && self.fuselage_diameter_m >= 0.0;
        if ok {
            Ok(())
        } else {
            Err("[stability] has a value out of range (aspect ratios, taper, efficiency, arm fraction, Mach)".into())
        }
    }
}

/// Lift-curve slope (per rad) of a finite wing, Raymer Eq. 12.6 with section efficiency 0.95.
pub fn lift_slope(aspect_ratio: f64, sweep_deg: f64, mach: f64) -> f64 {
    let t = sweep_deg.to_radians().tan();
    let eta = 0.95;
    2.0 * std::f64::consts::PI * aspect_ratio
        / (2.0 + (4.0 + aspect_ratio.powi(2) * (1.0 - mach * mach + t * t) / (eta * eta)).sqrt())
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Warn,
    Fail,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Check {
    pub name: String,
    pub value: f64,
    pub lo: Option<f64>,
    pub hi: Option<f64>,
    pub status: Status,
    pub note: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct StabilityReport {
    pub wing_area: f64,
    pub span: f64,
    pub mac: f64,
    pub tail_arm: f64,
    pub htail_area: f64,
    pub vtail_area: f64,
    pub htail_volume: f64,
    pub vtail_volume: f64,
    pub cl_alpha_wing: f64,
    pub cl_alpha_tail: f64,
    pub downwash_gradient: f64,
    pub cl_alpha_total: f64,
    /// Neutral point as a fraction of the MAC from its leading edge.
    pub neutral_point_mac: f64,
    pub cg_mac: f64,
    /// (x_np - x_cg) / MAC.
    pub static_margin: f64,
    pub cm_alpha: f64,
    /// Most aft CG (fraction of MAC) that keeps the class minimum margin.
    pub aft_cg_limit_mac: f64,
    pub cn_beta: f64,
    pub cl_beta: f64,
    pub checks: Vec<Check>,
    pub notes: Vec<String>,
}

impl StabilityReport {
    /// (label, value text) rows for tables in every report format.
    pub fn rows(&self) -> Vec<(String, String)> {
        let pc = |x: f64| format!("{:.1} % MAC", 100.0 * x);
        vec![
            (
                "Horizontal tail area".into(),
                format!("{:.2} m2 (Vh {:.2})", self.htail_area, self.htail_volume),
            ),
            (
                "Vertical tail area".into(),
                format!("{:.2} m2 (Vv {:.3})", self.vtail_area, self.vtail_volume),
            ),
            ("Tail arm".into(), format!("{:.2} m", self.tail_arm)),
            ("Neutral point".into(), pc(self.neutral_point_mac)),
            ("CG".into(), pc(self.cg_mac)),
            ("Static margin".into(), pc(self.static_margin)),
            (
                "Aft CG limit (minimum margin)".into(),
                pc(self.aft_cg_limit_mac),
            ),
            (
                "CL_alpha (aircraft)".into(),
                format!("{:.2} per rad", self.cl_alpha_total),
            ),
            ("Cm_alpha".into(), format!("{:.3} per rad", self.cm_alpha)),
            ("Cn_beta".into(), format!("{:.3} per rad", self.cn_beta)),
            (
                "Cl_beta (dihedral only)".into(),
                format!("{:.3} per rad", self.cl_beta),
            ),
        ]
    }
}

impl Check {
    pub fn range_text(&self) -> String {
        match (self.lo, self.hi) {
            (Some(l), Some(u)) => format!("{l:.3} to {u:.3}"),
            (Some(l), None) => format!(">= {l:.3}"),
            (None, Some(u)) => format!("<= {u:.3}"),
            _ => "-".into(),
        }
    }
    pub fn status_text(&self) -> &'static str {
        match self.status {
            Status::Ok => "ok",
            Status::Warn => "outside typical range",
            Status::Fail => "FAIL",
        }
    }
}

fn band(name: &str, v: f64, lo: Option<f64>, hi: Option<f64>, note: &str) -> Check {
    let below = lo.is_some_and(|l| v < l);
    let above = hi.is_some_and(|h| v > h);
    Check {
        name: name.to_string(),
        value: v,
        lo,
        hi,
        status: if below || above {
            Status::Warn
        } else {
            Status::Ok
        },
        note: note.to_string(),
    }
}

/// Analyse the stability of the sized aircraft; `wing_area` is in m2.
pub fn analyse(inp: &StabilityInputs, wing_area: f64) -> Result<StabilityReport, String> {
    inp.check()?;
    if wing_area <= 0.0 || wing_area.is_nan() {
        return Err("wing area must be positive".into());
    }
    let pi = std::f64::consts::PI;
    let s = wing_area;
    let ar = inp.aspect_ratio;
    let b = (ar * s).sqrt();
    let cr = 2.0 * s / (b * (1.0 + inp.taper));
    let mac = 2.0 / 3.0 * cr * (1.0 + inp.taper + inp.taper * inp.taper) / (1.0 + inp.taper);
    let (ch0, cv0) = inp.class.typical_volumes();
    let ch = if inp.htail_volume > 0.0 {
        inp.htail_volume
    } else {
        ch0
    };
    let cv = if inp.vtail_volume > 0.0 {
        inp.vtail_volume
    } else {
        cv0
    };
    let lf = if inp.fuselage_length_m > 0.0 {
        inp.fuselage_length_m
    } else {
        0.75 * b
    };
    let df = if inp.fuselage_diameter_m > 0.0 {
        inp.fuselage_diameter_m
    } else {
        0.12 * lf
    };
    let arm = inp.tail_arm_fuselage_frac * lf;
    let sh = ch * s * mac / arm;
    let sv = cv * s * b / arm;

    let a_w = lift_slope(ar, inp.sweep_quarter_deg, inp.mach);
    let a_h = lift_slope(inp.htail_aspect_ratio, inp.tail_sweep_quarter_deg, inp.mach);
    let a_v = lift_slope(inp.vtail_aspect_ratio, inp.tail_sweep_quarter_deg, inp.mach);
    let deps = 2.0 * a_w / (pi * ar);
    let eta = inp.tail_efficiency;
    let tail_term = eta * (sh / s) * a_h * (1.0 - deps);
    let a_total = a_w + tail_term;

    // Munk fuselage term: dCm/dalpha = 2 k V / (S c), k = 0.9 of the apparent-mass factor
    // for a slender body; volume of a fusiform body is about 0.6 of its enclosing cylinder.
    let v_fus = 0.6 * pi / 4.0 * df * df * lf;
    let cm_a_fus = 2.0 * 0.9 * v_fus / (s * mac);
    let x_ac_h = 0.25 + arm / mac;
    let x_np = (a_w * inp.wing_ac_mac + tail_term * x_ac_h - cm_a_fus) / a_total;
    let sm = x_np - inp.cg_mac;
    let cm_alpha = -a_total * sm;
    let (sm_lo, sm_hi) = inp.class.static_margin_band();
    let aft_limit = x_np - sm_lo.max(0.05);

    // Lateral-directional.
    let v_wf = v_fus;
    let cn_v = eta.min(1.0) * a_v * (sv * arm) / (s * b);
    let cn_wf = -1.3 * v_wf / (s * b);
    let cn_beta = cn_v + cn_wf;
    let cl_beta =
        -a_w * inp.dihedral_deg.to_radians() * (1.0 + 2.0 * inp.taper) / (6.0 * (1.0 + inp.taper));

    let mut checks = vec![];
    checks.push(band(
        "Horizontal tail volume coefficient",
        ch,
        Some(0.7 * ch0),
        Some(1.3 * ch0),
        "Raymer Table 6.4 typical value for the class, +/- 30 %",
    ));
    checks.push(band(
        "Vertical tail volume coefficient",
        cv,
        Some(0.7 * cv0),
        Some(1.3 * cv0),
        "Raymer Table 6.4 typical value for the class, +/- 30 %",
    ));
    let mut sm_check = band(
        "Static margin at this CG",
        sm,
        Some(sm_lo.max(0.05).min(sm_hi)),
        Some(sm_hi),
        "Raymer Ch. 16: transports 5 to 10 %, GA up to about 19 %, relaxed-stability fighters 0 to -15 % with a flight control system",
    );
    if sm_check.status == Status::Warn && sm < 0.0 {
        sm_check.status = if inp.class == TailClass::JetFighter && sm >= -0.15 {
            Status::Warn
        } else {
            Status::Fail
        };
        sm_check
            .note
            .push_str(". Negative: statically unstable without artificial stability");
    }
    checks.push(sm_check);
    let mut c = band(
        "Cn_beta (per rad)",
        cn_beta,
        Some(0.06),
        Some(0.30),
        "Must be > 0 (MIL-HDBK-1797, FAR 23/25). Nicolai Ch. 21/23: 0.08 to 0.17 for transports, up to 0.28 for fighters",
    );
    if cn_beta <= 0.0 {
        c.status = Status::Fail;
    }
    checks.push(c);
    let mut c = band(
        "Cl_beta (per rad)",
        cl_beta,
        Some(-0.20),
        Some(-0.03),
        "Nicolai Ch. 23 example aircraft: -0.075 to -0.13. Dihedral term only, so compare with AVL",
    );
    if cl_beta >= 0.0 {
        c.status = Status::Fail;
    }
    checks.push(c);
    checks.push(band(
        "Cm_alpha (per rad)",
        cm_alpha,
        Some(-1.6),
        Some(-0.16),
        "Nicolai Ch. 23 example aircraft: -0.16 to -1.5 per rad",
    ));

    let notes = vec![
        "Power-off, rigid, subsonic estimate. Propeller and inlet normal forces, flaps, ground effect and fuselage shape corrections are not included; apply a static margin allowance (Raymer: about 1 to 3 % for jets, 2 % per MAC of propeller ahead of the CG)."
            .to_string(),
        "Dihedral-only Cl_beta and a Munk fuselage term are estimates; run the AVL tool for a vortex-lattice check of the same geometry.".to_string(),
    ];
    Ok(StabilityReport {
        wing_area: s,
        span: b,
        mac,
        tail_arm: arm,
        htail_area: sh,
        vtail_area: sv,
        htail_volume: ch,
        vtail_volume: cv,
        cl_alpha_wing: a_w,
        cl_alpha_tail: a_h,
        downwash_gradient: deps,
        cl_alpha_total: a_total,
        neutral_point_mac: x_np,
        cg_mac: inp.cg_mac,
        static_margin: sm,
        cm_alpha,
        aft_cg_limit_mac: aft_limit,
        cn_beta,
        cl_beta,
        checks,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lift_slope_matches_known_values() {
        // straight wing AR 8 at M 0.2: about 4.7 per rad (Helmbold)
        let a = lift_slope(8.0, 0.0, 0.2);
        assert!((a - 4.7).abs() < 0.15, "{a}");
        // sweep lowers the slope
        assert!(lift_slope(8.0, 30.0, 0.2) < a);
        // AR 2 is roughly pi AR/2 / (1 + ...) well under 3
        assert!(lift_slope(2.0, 0.0, 0.0) < 3.0);
    }

    #[test]
    fn tail_areas_meet_the_volume_coefficients() {
        let r = analyse(&StabilityInputs::default(), 16.0).unwrap();
        assert!((r.htail_area * r.tail_arm / (16.0 * r.mac) - 0.7).abs() < 1e-9);
        assert!((r.vtail_area * r.tail_arm / (16.0 * r.span) - 0.04).abs() < 1e-9);
    }

    #[test]
    fn conventional_light_aircraft_is_stable() {
        let r = analyse(&StabilityInputs::default(), 16.0).unwrap();
        assert!(r.cm_alpha < 0.0 && r.static_margin > 0.05, "{r:?}");
        assert!(r.cn_beta > 0.0 && r.cl_beta < 0.0, "{r:?}");
        // neutral point behind the wing quarter chord, ahead of the tail
        assert!(r.neutral_point_mac > 0.25 && r.neutral_point_mac < 3.0);
    }

    #[test]
    fn moving_the_cg_aft_loses_margin_and_flags_it() {
        let mut i = StabilityInputs {
            cg_mac: 0.55,
            ..Default::default()
        };
        let r = analyse(&i, 16.0).unwrap();
        assert!(
            r.static_margin
                < analyse(&StabilityInputs::default(), 16.0)
                    .unwrap()
                    .static_margin
        );
        i.cg_mac = r.neutral_point_mac + 0.1;
        let r = analyse(&i, 16.0).unwrap();
        assert!(r.cm_alpha > 0.0);
        let sm = r
            .checks
            .iter()
            .find(|c| c.name.starts_with("Static"))
            .unwrap();
        assert_eq!(sm.status, Status::Fail);
    }

    #[test]
    fn bigger_tail_moves_the_neutral_point_aft() {
        let a = analyse(&StabilityInputs::default(), 16.0).unwrap();
        let b = analyse(
            &StabilityInputs {
                htail_volume: 1.2,
                ..Default::default()
            },
            16.0,
        )
        .unwrap();
        assert!(b.neutral_point_mac > a.neutral_point_mac);
        assert!(b.checks[0].status == Status::Warn);
    }

    #[test]
    fn rejects_bad_inputs() {
        assert!(analyse(
            &StabilityInputs {
                taper: 0.0,
                ..Default::default()
            },
            16.0
        )
        .is_err());
        assert!(analyse(&StabilityInputs::default(), 0.0).is_err());
        assert!(toml::from_str::<StabilityInputs>("bogus = 1").is_err());
    }
}
