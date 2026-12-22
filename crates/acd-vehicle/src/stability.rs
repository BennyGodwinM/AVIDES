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
//! - control surfaces (Raymer Sec. 6.6 / Table 6.5, Roskam Part II Table 8.3b, design level only):
//!   chord ratios and areas of the aileron, elevator and rudder, a strip-integral aileron
//!   rolling-moment effectiveness `Cl_da` and roll damping `Cl_p` (Raymer Eq. 16.63/16.64) giving
//!   the wing helix angle `p b / 2 V`, and the rudder deflection to hold the Raymer Ch. 16.5
//!   crosswind sideslip (11.5 deg). No flight simulation and no trim solution.
//! - dihedral: strip theory for a tapered wing, `Cl_beta = -CLa Gamma (1 + 2 taper) /
//!   (6 (1 + taper))`; sweep, wing height and fuselage interference are not included, so
//!   AVL (or VSPAERO) should be preferred for Cl_beta.

use serde::{Deserialize, Serialize};

/// Failed engine for the engine-out rudder check.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EngineOutType {
    FixedPitchProp,
    #[default]
    VariablePitchProp,
    JetLowBypass,
    JetHighBypass,
}

impl EngineOutType {
    /// Drag-induced yawing moment as a fraction of the critical engine-out thrust moment:
    /// Roskam, Airplane Design Part II, Sec. 11.3, Eq. 11.13 to 11.16 (0.25 fixed-pitch propeller,
    /// 0.10 variable-pitch, 0.15 low bypass jet, 0.25 high bypass jet).
    pub fn drag_moment_fraction(self) -> f64 {
        match self {
            EngineOutType::FixedPitchProp | EngineOutType::JetHighBypass => 0.25,
            EngineOutType::VariablePitchProp => 0.10,
            EngineOutType::JetLowBypass => 0.15,
        }
    }
}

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

/// Tail arrangement, which changes the volume coefficients the tail is sized to and the dynamic
/// pressure it sees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TailType {
    #[default]
    Conventional,
    TTail,
    VTail,
    Cruciform,
    /// Twin fins on the horizontal tail (H-tail) or on booms.
    #[serde(alias = "h_tail")]
    TwinFin,
}

impl TailType {
    /// Multipliers on the class's typical (horizontal, vertical) tail volume coefficients.
    /// Raymer 6th ed. Sec. 6.4 (p. 160): a T-tail's vertical-tail volume coefficient "can be
    /// reduced by approximately 5%" and its horizontal about 5% as well (end-plate and clean
    /// airflow); an H-tail's horizontal coefficient is reduced about 5%. Other arrangements keep
    /// the class value. (A V-tail is sized as a conventional pair and given the sum of both areas,
    /// Raymer Sec. 6.4, so its projected areas equal the conventional ones.)
    pub fn volume_factors(self) -> (f64, f64) {
        match self {
            TailType::TTail => (0.95, 0.95),
            TailType::TwinFin => (0.95, 1.0),
            _ => (1.0, 1.0),
        }
    }

    /// Dynamic pressure ratio at the horizontal tail when the project leaves it at the default
    /// 0.9: a T-tail sits out of the wing wake and "can be considered to be 1" (Sadraey,
    /// Aircraft Design: A Systems Engineering Approach, Eq. 6.28, p. 276; conventional 0.85 to 0.95).
    pub fn default_tail_efficiency(self) -> f64 {
        if self == TailType::TTail {
            1.0
        } else {
            0.9
        }
    }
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

    /// Raymer Table 6.5 control surface guidelines: (elevator Ce/C, rudder Cr/C) chord ratios.
    /// Classes the table does not list map to the nearest one (homebuilt and agricultural to GA
    /// single; twin turboprop and flying boat to GA twin; military cargo to jet transport).
    pub fn typical_tail_control_chords(self) -> (f64, f64) {
        match self {
            TailClass::JetFighter => (0.30, 0.30),
            TailClass::JetTransport | TailClass::MilitaryCargo => (0.25, 0.32),
            TailClass::JetTrainer => (0.35, 0.35),
            TailClass::GaSingle | TailClass::Homebuilt | TailClass::Agricultural => (0.45, 0.40),
            TailClass::GaTwin | TailClass::TwinTurboprop | TailClass::FlyingBoat => (0.36, 0.46),
            TailClass::Sailplane => (0.43, 0.40),
        }
    }

    /// Typical aileron chord over wing chord. Raymer Sec. 6.6: 15 to 25 %; Roskam Part II
    /// Sec. 6.8 (twin propeller airplanes, Table 8.3b): 22 to 30 %. Mid values.
    pub fn typical_aileron_chord(self) -> f64 {
        match self {
            TailClass::GaTwin | TailClass::TwinTurboprop => 0.25,
            _ => 0.20,
        }
    }

    /// Required helix angle `p b / 2 V` (rad): 0.07, 0.09 for fighters (NACA 715 via Raymer
    /// Sec. 16.6.2).
    pub fn min_helix_angle(self) -> f64 {
        if self == TailClass::JetFighter {
            0.09
        } else {
            0.07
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
    /// Tail arrangement; unset takes the `[oml]` tail (else conventional). Scales the typical tail
    /// volumes and, for a T-tail, the default tail efficiency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail_type: Option<TailType>,
    /// Fuselage length (m); zero: 0.75 of the wing span.
    pub fuselage_length_m: f64,
    /// Fuselage equivalent diameter (m); zero: 0.12 of the fuselage length.
    pub fuselage_diameter_m: f64,
    /// Tail arm (wing quarter-MAC to tail quarter-chord) over fuselage length.
    /// Raymer: 0.6 front propeller, 0.5 to 0.55 wing engines, 0.45 to 0.5 aft engines.
    pub tail_arm_fuselage_frac: f64,
    /// Wing aerodynamic centre, fraction of MAC.
    pub wing_ac_mac: f64,
    /// Use the lattice (acd-vlm) aerodynamic centre of the isolated wing instead of `wing_ac_mac`
    /// in the handbook neutral point. Better for swept, low-aspect-ratio wings.
    pub wing_ac_from_vlm: bool,
    /// CG of the aircraft as a fraction of the MAC (from the MAC leading edge).
    pub cg_mac: f64,
    /// Aileron chord over local wing chord; zero takes the class value.
    pub aileron_chord_ratio: f64,
    /// Inboard end of the aileron as a fraction of the semispan (Raymer: about 0.5).
    pub aileron_span_inner: f64,
    /// Outboard end of the aileron as a fraction of the semispan (Raymer: about 0.9).
    pub aileron_span_outer: f64,
    /// Aileron deflection (deg, each side, opposite senses) for the helix angle check.
    /// PLACEHOLDER: 20 deg is a common maximum; take the value of the control system.
    pub aileron_deflection_deg: f64,
    /// Elevator chord over tail chord; zero takes Raymer Table 6.5.
    pub elevator_chord_ratio: f64,
    /// Rudder chord over fin chord; zero takes Raymer Table 6.5.
    pub rudder_chord_ratio: f64,
    /// Elevator and rudder span as a fraction of the tail span (Raymer: to about 0.9).
    pub tail_control_span: f64,
    /// Taper ratio of the horizontal and vertical tails (control surface areas).
    pub tail_taper: f64,
    /// Engine-out rudder check (Raymer Sec. 16.5): thrust of the failed engine (N); 0 skips the check.
    pub engine_out_thrust_n: f64,
    /// Lateral distance of the failed engine from the centreline (m).
    pub engine_out_arm_m: f64,
    /// Failed-engine type, which sets the yawing moment of its windmilling or stopped drag.
    pub engine_out_type: EngineOutType,
    /// Speed of the check (m/s, true airspeed at sea level); Raymer: 1.1 times the stall speed.
    pub engine_out_speed_ms: f64,
}

impl StabilityInputs {
    /// The class's typical tail volumes scaled for the tail arrangement.
    pub fn typical_volumes(&self) -> (f64, f64) {
        let (h, v) = self.class.typical_volumes();
        let (fh, fv) = self.tail_type.unwrap_or_default().volume_factors();
        (h * fh, v * fv)
    }

    /// Tail efficiency used: the input, except that the untouched default 0.9 becomes 1.0 for a T-tail.
    pub fn effective_tail_efficiency(&self) -> f64 {
        if (self.tail_efficiency - 0.9).abs() < 1e-12 {
            self.tail_type.unwrap_or_default().default_tail_efficiency()
        } else {
            self.tail_efficiency
        }
    }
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
            tail_type: None,
            fuselage_length_m: 0.0,
            fuselage_diameter_m: 0.0,
            tail_arm_fuselage_frac: 0.6,
            wing_ac_mac: 0.25,
            wing_ac_from_vlm: false,
            cg_mac: 0.25,
            aileron_chord_ratio: 0.0,
            aileron_span_inner: 0.5,
            aileron_span_outer: 0.9,
            aileron_deflection_deg: 20.0,
            elevator_chord_ratio: 0.0,
            rudder_chord_ratio: 0.0,
            tail_control_span: 0.9,
            tail_taper: 0.5,
            engine_out_thrust_n: 0.0,
            engine_out_arm_m: 0.0,
            engine_out_type: EngineOutType::VariablePitchProp,
            engine_out_speed_ms: 0.0,
        }
    }
}

impl StabilityInputs {
    pub fn check(&self) -> Result<(), String> {
        let ok = self.aspect_ratio > 1.0
            && self.aspect_ratio <= 100.0
            && self.sweep_quarter_deg.abs() < 80.0
            && self.tail_sweep_quarter_deg.abs() < 80.0
            && self.dihedral_deg.abs() < 45.0
            && (-1.0..=2.0).contains(&self.cg_mac)
            && (-1.0..=2.0).contains(&self.wing_ac_mac)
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
            && self.fuselage_diameter_m >= 0.0
            && (0.0..0.6).contains(&self.aileron_chord_ratio)
            && (0.0..0.6).contains(&self.elevator_chord_ratio)
            && (0.0..0.6).contains(&self.rudder_chord_ratio)
            && self.aileron_span_inner >= 0.0
            && self.aileron_span_inner < self.aileron_span_outer
            && self.aileron_span_outer <= 1.0
            && self.aileron_deflection_deg > 0.0
            && self.aileron_deflection_deg <= 45.0
            && self.tail_control_span > 0.0
            && self.tail_control_span <= 1.0
            && self.tail_taper > 0.0
            && self.tail_taper <= 1.0
            && self.engine_out_thrust_n >= 0.0
            && self.engine_out_arm_m >= 0.0
            && self.engine_out_speed_ms >= 0.0
            && (self.engine_out_thrust_n == 0.0
                || (self.engine_out_arm_m > 0.0 && self.engine_out_speed_ms > 0.0));
        if ok {
            Ok(())
        } else {
            Err("[stability] has a value out of range (aspect ratios, taper, sweep, dihedral, CG, efficiency, arm fraction, Mach, control surface ratios)".into())
        }
    }
}

impl TailClass {
    /// (lower, upper) static margin the check "Static margin at this CG" accepts: the class band
    /// with the lower end raised to 5 % (a relaxed-stability margin is a warning, not a pass).
    pub fn static_margin_limits(self) -> (f64, f64) {
        let (lo, hi) = self.static_margin_band();
        (lo.max(0.05).min(hi), hi)
    }
}

/// (lower, upper) accepted tail volume coefficient for a typical value: +/- 30 % (Raymer Table 6.4).
pub fn tail_volume_band(typical: f64) -> (f64, f64) {
    (0.7 * typical, 1.3 * typical)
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
    pub aileron_chord_ratio: f64,
    /// Both ailerons together (m2).
    pub aileron_area: f64,
    pub elevator_chord_ratio: f64,
    pub elevator_area: f64,
    pub rudder_chord_ratio: f64,
    pub rudder_area: f64,
    /// Aileron rolling-moment derivative, per rad of aileron deflection (positive: right roll).
    pub cl_delta_a: f64,
    /// Roll damping derivative per `p b / 2 V` (negative).
    pub cl_p: f64,
    /// Steady roll helix angle `p b / 2 V` at the given aileron deflection (rad).
    pub helix_angle: f64,
    /// Rudder deflection (deg) that balances `Cn_beta` at the 11.5 deg crosswind sideslip.
    pub rudder_crosswind_deg: f64,
    /// Rudder deflection (deg) that holds zero sideslip with one engine out (Raymer Sec. 16.5);
    /// `None` when the engine-out inputs are not given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rudder_engine_out_deg: Option<f64>,
    /// Vortex-lattice cross-check of the lifting surfaces (no fuselage), when the geometry allows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vlm: Option<VlmCheck>,
    pub checks: Vec<Check>,
    pub notes: Vec<String>,
}

/// Native vortex-lattice (`acd-vlm`) result for the same wing, horizontal tail and fin that the
/// handbook estimate sized, with the matching handbook numbers left out of the fuselage terms so
/// the two are comparable. See docs/vlm.md.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct VlmCheck {
    pub cl_alpha: f64,
    /// Neutral point, fraction of the MAC from its leading edge.
    pub neutral_point_mac: f64,
    /// Static margin at the report CG, fraction of the MAC.
    pub static_margin: f64,
    pub cm_alpha: f64,
    pub cy_beta: f64,
    pub cl_beta: f64,
    pub cn_beta: f64,
    pub span_efficiency: f64,
    /// Aerodynamic centre of the isolated wing from the lattice (fraction of the MAC).
    #[serde(default)]
    pub wing_ac_mac: f64,
    /// Wing aerodynamic centre the handbook neutral point used (input or the lattice value).
    #[serde(default)]
    pub wing_ac_used_mac: f64,
    /// Handbook neutral point without the Munk fuselage term (fraction of the MAC).
    pub handbook_np_surfaces_mac: f64,
    /// Handbook Cn_beta of the fin alone.
    pub handbook_cn_beta_fin: f64,
}

/// Plain dimensions of the lattice model of a sized design (metres and degrees, x aft from the
/// wing root leading edge, every surface in the plane z = 0). Used to build the lattice, to
/// fill the vortex-lattice window and to print the geometry.
#[derive(Clone, Debug, PartialEq)]
pub struct VlmDims {
    pub wing_area: f64,
    pub span: f64,
    pub root_chord: f64,
    pub taper: f64,
    pub sweep_le_deg: f64,
    pub dihedral_deg: f64,
    pub mac: f64,
    /// Leading-edge x of the MAC.
    pub x_le_mac: f64,
    /// Moment reference: the CG at `cg_mac`.
    pub x_cg: f64,
    pub tail_span: f64,
    pub tail_root_chord: f64,
    pub tail_taper: f64,
    pub tail_sweep_le_deg: f64,
    /// Root leading-edge x of the horizontal tail and of the fin.
    pub tail_x: f64,
    pub fin_height: f64,
    pub fin_root_chord: f64,
    pub fin_taper: f64,
    pub fin_sweep_le_deg: f64,
    pub fin_x: f64,
}

/// Lattice dimensions for a stability section and a wing area (the sized wing).
pub fn vlm_dims(inp: &StabilityInputs, wing_area: f64) -> Result<VlmDims, String> {
    let r = analyse(inp, wing_area)?;
    let cr = 2.0 * r.wing_area / (r.span * (1.0 + inp.taper));
    Ok(vlm_dims_from(
        inp,
        r.span,
        cr,
        r.mac,
        r.tail_arm,
        r.htail_area,
        r.vtail_area,
    ))
}

fn vlm_dims_from(
    inp: &StabilityInputs,
    b: f64,
    cr: f64,
    mac: f64,
    arm: f64,
    sh: f64,
    sv: f64,
) -> VlmDims {
    // leading-edge sweep from the quarter-chord sweep: x_le(tip) = half tan(L/4) + (cr - ct)/4
    let le_sweep = |quarter_deg: f64, root: f64, tip: f64, half: f64| -> f64 {
        ((half * quarter_deg.to_radians().tan() + 0.25 * (root - tip)) / half)
            .atan()
            .to_degrees()
    };
    let lam = inp.taper;
    let sweep_w = le_sweep(inp.sweep_quarter_deg, cr, lam * cr, 0.5 * b);
    let y_mac = b / 6.0 * (1.0 + 2.0 * lam) / (1.0 + lam);
    let x_le_mac = y_mac * sweep_w.to_radians().tan();
    let x_q = x_le_mac + 0.25 * mac + arm;
    let lt = inp.tail_taper;
    let bh = (inp.htail_aspect_ratio * sh).sqrt();
    let ch = 2.0 * sh / (bh * (1.0 + lt));
    let hv = (inp.vtail_aspect_ratio * sv).sqrt();
    let cv = 2.0 * sv / (hv * (1.0 + lt));
    VlmDims {
        wing_area: 0.5 * b * cr * (1.0 + lam),
        span: b,
        root_chord: cr,
        taper: lam,
        sweep_le_deg: sweep_w,
        dihedral_deg: inp.dihedral_deg,
        mac,
        x_le_mac,
        x_cg: x_le_mac + inp.cg_mac * mac,
        tail_span: bh,
        tail_root_chord: ch,
        tail_taper: lt,
        tail_sweep_le_deg: le_sweep(inp.tail_sweep_quarter_deg, ch, lt * ch, 0.5 * bh),
        tail_x: x_q - 0.25 * ch,
        fin_height: hv,
        fin_root_chord: cv,
        fin_taper: lt,
        fin_sweep_le_deg: le_sweep(inp.tail_sweep_quarter_deg, cv, lt * cv, hv),
        fin_x: x_q - 0.25 * cv,
    }
}

/// Wing, horizontal tail and fin of the sized design as lattice surfaces, plus the x of the
/// MAC leading edge (from the wing root leading edge).
struct VlmGeometry {
    surfs: [acd_vlm::Surface; 3],
    x_le_mac: f64,
}

/// Build the wing, tail and fin from the sized geometry: the tail and fin quarter chords sit
/// one tail arm behind the wing quarter-MAC, all surfaces in the plane z = 0.
#[allow(clippy::too_many_arguments)]
fn vlm_geometry(
    inp: &StabilityInputs,
    b: f64,
    cr: f64,
    mac: f64,
    arm: f64,
    sh: f64,
    sv: f64,
) -> VlmGeometry {
    use acd_vlm::Surface;
    let d = vlm_dims_from(inp, b, cr, mac, arm, sh, sv);
    let mut wing = Surface::trapezoid(
        "wing",
        d.span,
        d.root_chord,
        d.taper * d.root_chord,
        d.sweep_le_deg,
        d.dihedral_deg,
        0.0,
        0.0,
        0.0,
    );
    wing.n_chord = 6;
    wing.n_span = 20;
    let mut tail = Surface::trapezoid(
        "htail",
        d.tail_span,
        d.tail_root_chord,
        d.tail_taper * d.tail_root_chord,
        d.tail_sweep_le_deg,
        0.0,
        0.0,
        d.tail_x,
        0.0,
    );
    tail.n_chord = 4;
    tail.n_span = 10;
    let fin = Surface::fin(
        "fin",
        d.fin_height,
        d.fin_root_chord,
        d.fin_taper * d.fin_root_chord,
        d.fin_sweep_le_deg,
        d.fin_x,
        0.0,
    );
    VlmGeometry {
        surfs: [wing, tail, fin],
        x_le_mac: d.x_le_mac,
    }
}

/// Aerodynamic centre of the wing alone from the lattice, fraction of the MAC from its leading
/// edge (the neutral point of the isolated wing). Raymer Sec. 16.4: the 25 % MAC default holds
/// for high-aspect-ratio wings, and the centre moves aft with sweep and low aspect ratio.
fn vlm_wing_ac(g: &VlmGeometry, s: f64, b: f64, mac: f64) -> Option<f64> {
    use acd_vlm::{stability as vlm_stab, Condition};
    let cond = Condition {
        alpha_deg: 2.0,
        sref: s,
        cref: mac,
        bref: b,
        xref: [g.x_le_mac + 0.25 * mac, 0.0, 0.0],
    };
    let st = vlm_stab(&g.surfs[..1], &cond).ok()?;
    let ac = (st.x_np - g.x_le_mac) / mac;
    ac.is_finite().then_some(ac)
}

/// Run the lattice on the geometry. `None` if the solver rejects it.
#[allow(clippy::too_many_arguments)]
fn vlm_check(
    inp: &StabilityInputs,
    g: &VlmGeometry,
    s: f64,
    b: f64,
    mac: f64,
    wing_ac: Option<f64>,
    wing_ac_used: f64,
    np_surfaces: f64,
    cn_v: f64,
) -> Option<VlmCheck> {
    use acd_vlm::{lateral, solve, stability as vlm_stab, Condition};
    let x_cg = g.x_le_mac + inp.cg_mac * mac;
    let cond = Condition {
        alpha_deg: 2.0,
        sref: s,
        cref: mac,
        bref: b,
        xref: [x_cg, 0.0, 0.0],
    };
    let st = vlm_stab(&g.surfs, &cond).ok()?;
    let la = lateral(&g.surfs, &cond).ok()?;
    let r = solve(&g.surfs, &cond).ok()?;
    let v = VlmCheck {
        cl_alpha: st.cl_alpha,
        neutral_point_mac: (st.x_np - g.x_le_mac) / mac,
        static_margin: st.static_margin,
        cm_alpha: st.cm_alpha,
        cy_beta: la.cy_beta,
        cl_beta: la.cl_beta,
        cn_beta: la.cn_beta,
        span_efficiency: r.span_efficiency,
        wing_ac_mac: wing_ac?,
        wing_ac_used_mac: wing_ac_used,
        handbook_np_surfaces_mac: np_surfaces,
        handbook_cn_beta_fin: cn_v,
    };
    [v.cl_alpha, v.neutral_point_mac, v.cn_beta, v.cl_beta]
        .iter()
        .all(|x| x.is_finite())
        .then_some(v)
}

impl StabilityReport {
    /// (label, value text) rows for tables in every report format.
    pub fn rows(&self) -> Vec<(String, String)> {
        let pc = |x: f64| format!("{:.1} % MAC", 100.0 * x);
        let mut rows = vec![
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
            (
                "Aileron (both)".into(),
                format!(
                    "{:.3} m2, chord ratio {:.2}",
                    self.aileron_area, self.aileron_chord_ratio
                ),
            ),
            (
                "Elevator".into(),
                format!(
                    "{:.3} m2, chord ratio {:.2}",
                    self.elevator_area, self.elevator_chord_ratio
                ),
            ),
            (
                "Rudder".into(),
                format!(
                    "{:.3} m2, chord ratio {:.2}",
                    self.rudder_area, self.rudder_chord_ratio
                ),
            ),
            (
                "Cl_delta_a / Cl_p".into(),
                format!("{:.3} / {:.3} per rad", self.cl_delta_a, self.cl_p),
            ),
            (
                "Helix angle p b / 2V".into(),
                format!("{:.3} rad", self.helix_angle),
            ),
            (
                "Rudder for 11.5 deg sideslip".into(),
                format!("{:.1} deg", self.rudder_crosswind_deg),
            ),
        ];
        if let Some(d) = self.rudder_engine_out_deg {
            rows.push(("Rudder for engine out".into(), format!("{:.1} deg", d)));
        }
        if let Some(v) = &self.vlm {
            rows.push((
                "VLM neutral point (surfaces only)".into(),
                format!(
                    "{} (handbook {})",
                    pc(v.neutral_point_mac),
                    pc(v.handbook_np_surfaces_mac)
                ),
            ));
            rows.push((
                "VLM wing aerodynamic centre".into(),
                format!(
                    "{} (handbook uses {})",
                    pc(v.wing_ac_mac),
                    pc(v.wing_ac_used_mac)
                ),
            ));
            rows.push((
                "VLM static margin".into(),
                format!("{} at the report CG", pc(v.static_margin)),
            ));
            rows.push((
                "VLM CL_alpha / Cm_alpha".into(),
                format!("{:.2} / {:.3} per rad", v.cl_alpha, v.cm_alpha),
            ));
            rows.push((
                "VLM Cn_beta (fin) / Cl_beta / CY_beta".into(),
                format!(
                    "{:.3} (handbook fin {:.3}) / {:.3} / {:.3} per rad",
                    v.cn_beta, v.handbook_cn_beta_fin, v.cl_beta, v.cy_beta
                ),
            ));
        }
        rows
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

/// Aileron span fraction band of Raymer Fig. 6.3 ("Historical guidelines") against the aileron
/// chord ratio: (chord ratio, lower, upper) read off the figure at 220 dpi, about +/- 0.02.
const AILERON_BAND: [(f64, f64, f64); 6] = [
    (0.12, 0.67, 0.89),
    (0.15, 0.53, 0.70),
    (0.20, 0.40, 0.48),
    (0.25, 0.34, 0.40),
    (0.30, 0.31, 0.37),
    (0.33, 0.30, 0.35),
];

/// (lower, upper) aileron span over wing span for a chord ratio, clamped to the figure range.
pub fn aileron_span_band(chord_ratio: f64) -> (f64, f64) {
    let x = chord_ratio.clamp(AILERON_BAND[0].0, AILERON_BAND[5].0);
    for w in AILERON_BAND.windows(2) {
        let (a, b) = (w[0], w[1]);
        if x <= b.0 {
            let t = (x - a.0) / (b.0 - a.0);
            return (a.1 + t * (b.1 - a.1), a.2 + t * (b.2 - a.2));
        }
    }
    (AILERON_BAND[5].1, AILERON_BAND[5].2)
}

/// Lift effectiveness `tau` of a plain flap of chord ratio `cf`: thin-airfoil (Glauert) value
/// `1 - (theta - sin theta)/pi`, `theta = acos(2 cf - 1)`, times 0.8 for viscous losses.
/// The 0.8 is a PLACEHOLDER typical reduction, not a book value.
pub fn flap_effectiveness(cf: f64) -> f64 {
    let th = (2.0 * cf.clamp(0.0, 1.0) - 1.0).acos();
    0.8 * (1.0 - (th - th.sin()) / std::f64::consts::PI)
}

/// Fraction of the planform area (both halves of a tapered surface, taper `lambda`) that lies
/// between the semispan fractions `e1` and `e2`.
fn planform_fraction(lambda: f64, e1: f64, e2: f64) -> f64 {
    let part = |e: f64| e - (1.0 - lambda) * e * e / 2.0;
    (part(e2) - part(e1)) / ((1.0 + lambda) / 2.0)
}

/// Aileron rolling moment derivative per rad of deflection (each aileron, opposite senses),
/// strip integral `2 CLa tau cr / (S b) * int_y1^y2 (1 - (1 - lambda) 2 y / b) y dy`
/// (Nelson, Flight Stability and Automatic Control, Ch. 5; Roskam Part VI). Returns the value
/// for the lift slope `cl_a`, root chord `cr`, area `s`, span `b`.
#[allow(clippy::too_many_arguments)]
pub fn aileron_roll_power(
    cl_a: f64,
    tau: f64,
    cr: f64,
    s: f64,
    b: f64,
    lambda: f64,
    e1: f64,
    e2: f64,
) -> f64 {
    let f = |y: f64| y * y / 2.0 - 2.0 * (1.0 - lambda) * y.powi(3) / (3.0 * b);
    2.0 * cl_a * tau * cr / (s * b) * (f(e2 * b / 2.0) - f(e1 * b / 2.0))
}

/// Roll damping derivative per `p b / 2 V`: `-4 CLa / (S b^2) int_0^(b/2) c y^2 dy`; for a
/// straight taper this is `-CLa (1 + 3 lambda) / (12 (1 + lambda))` (Nelson Ch. 5).
pub fn roll_damping(cl_a: f64, lambda: f64) -> f64 {
    -cl_a * (1.0 + 3.0 * lambda) / (12.0 * (1.0 + lambda))
}

/// Analyse the stability of the sized aircraft, including the vortex-lattice cross-check
/// (`vlm`); `wing_area` is in m2. The cross-check costs tens of milliseconds, so the result is
/// memoised per (inputs, wing area); live solves use [`analyse_live`] and complete the report
/// later.
pub fn analyse(inp: &StabilityInputs, wing_area: f64) -> Result<StabilityReport, String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static MEMO: OnceLock<Mutex<HashMap<String, StabilityReport>>> = OnceLock::new();
    let key = format!("{inp:?}|{:x}", wing_area.to_bits());
    let memo = MEMO.get_or_init(Default::default);
    if let Some(r) = memo.lock().ok().and_then(|m| m.get(&key).cloned()) {
        return Ok(r);
    }
    let r = analyse_opts(inp, wing_area, true)?;
    if let Ok(mut m) = memo.lock() {
        if m.len() >= 64 {
            m.clear();
        }
        m.insert(key, r.clone());
    }
    Ok(r)
}

/// [`analyse`] without the vortex-lattice cross-check (`vlm` is `None`): the handbook numbers
/// only, in microseconds. The lattice still runs when `wing_ac_from_vlm` asks for its wing
/// aerodynamic centre, since that changes the neutral point itself.
pub fn analyse_live(inp: &StabilityInputs, wing_area: f64) -> Result<StabilityReport, String> {
    analyse_opts(inp, wing_area, false)
}

fn analyse_opts(
    inp: &StabilityInputs,
    wing_area: f64,
    with_vlm: bool,
) -> Result<StabilityReport, String> {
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
    let (ch0, cv0) = inp.typical_volumes();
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
    let eta = inp.effective_tail_efficiency();
    let tail_term = eta * (sh / s) * a_h * (1.0 - deps);
    let a_total = a_w + tail_term;

    // Munk fuselage term: dCm/dalpha = 2 k V / (S c), k = 0.9 of the apparent-mass factor
    // for a slender body; volume of a fusiform body is about 0.6 of its enclosing cylinder.
    let v_fus = 0.6 * pi / 4.0 * df * df * lf;
    let cm_a_fus = 2.0 * 0.9 * v_fus / (s * mac);
    let x_ac_h = 0.25 + arm / mac;
    let geo = vlm_geometry(inp, b, cr, mac, arm, sh, sv);
    let wing_ac_vlm = (with_vlm || inp.wing_ac_from_vlm)
        .then(|| vlm_wing_ac(&geo, s, b, mac))
        .flatten();
    let x_ac_w = match (inp.wing_ac_from_vlm, wing_ac_vlm) {
        (true, Some(ac)) => ac,
        _ => inp.wing_ac_mac,
    };
    let x_np = (a_w * x_ac_w + tail_term * x_ac_h - cm_a_fus) / a_total;
    let np_surfaces = (a_w * x_ac_w + tail_term * x_ac_h) / a_total;
    let sm = x_np - inp.cg_mac;
    let cm_alpha = -a_total * sm;
    let (sm_lo, sm_hi) = inp.class.static_margin_limits();
    let aft_limit = x_np - sm_lo;

    // Lateral-directional.
    let v_wf = v_fus;
    let cn_v = eta.min(1.0) * a_v * (sv * arm) / (s * b);
    let cn_wf = -1.3 * v_wf / (s * b);
    let cn_beta = cn_v + cn_wf;
    let cl_beta =
        -a_w * inp.dihedral_deg.to_radians() * (1.0 + 2.0 * inp.taper) / (6.0 * (1.0 + inp.taper));

    // Control surfaces (design level, Raymer Sec. 6.6; no simulation).
    let (el0, ru0) = inp.class.typical_tail_control_chords();
    let ca = if inp.aileron_chord_ratio > 0.0 {
        inp.aileron_chord_ratio
    } else {
        inp.class.typical_aileron_chord()
    };
    let ce = if inp.elevator_chord_ratio > 0.0 {
        inp.elevator_chord_ratio
    } else {
        el0
    };
    let cr_ratio = if inp.rudder_chord_ratio > 0.0 {
        inp.rudder_chord_ratio
    } else {
        ru0
    };
    let (e1, e2) = (inp.aileron_span_inner, inp.aileron_span_outer);
    let aileron_area = ca * s * planform_fraction(inp.taper, e1, e2);
    // Elevator and rudder start at the fuselage side and end at tail_control_span of the span.
    let tail_frac = planform_fraction(inp.tail_taper, 0.0, inp.tail_control_span);
    let elevator_area = ce * sh * tail_frac;
    let rudder_area = cr_ratio * sv * tail_frac;
    let tau_a = flap_effectiveness(ca);
    let cl_da = aileron_roll_power(a_w, tau_a, cr, s, b, inp.taper, e1, e2);
    let cl_p = roll_damping(a_w, inp.taper);
    let helix = cl_da * inp.aileron_deflection_deg.to_radians() / cl_p.abs();
    // Rudder: Cn_dr = Cn_beta_v tau_r (span fraction), Raymer Eq. 16.38 balance at 11.5 deg.
    let cn_dr = cn_v * flap_effectiveness(cr_ratio) * inp.tail_control_span;
    let rudder_cw = (cn_beta * 11.5_f64.to_radians() / cn_dr).to_degrees();

    // Engine out at zero sideslip: rudder yaw moment balances (T + D_windmill) y_e, with
    // N = Cn_dr delta_r q S b (Raymer Sec. 16.5, Eq. 16.35/16.38 at beta = 0). Sea-level density.
    let rudder_eo = if inp.engine_out_thrust_n > 0.0 {
        let q = 0.5 * 1.225 * inp.engine_out_speed_ms * inp.engine_out_speed_ms;
        let n = inp.engine_out_thrust_n
            * (1.0 + inp.engine_out_type.drag_moment_fraction())
            * inp.engine_out_arm_m;
        Some((n / (q * s * b * cn_dr)).to_degrees())
    } else {
        None
    };

    let mut checks = vec![];
    checks.push(band(
        "Horizontal tail volume coefficient",
        ch,
        Some(tail_volume_band(ch0).0),
        Some(tail_volume_band(ch0).1),
        "Raymer Table 6.4 typical value for the class, +/- 30 %",
    ));
    checks.push(band(
        "Vertical tail volume coefficient",
        cv,
        Some(tail_volume_band(cv0).0),
        Some(tail_volume_band(cv0).1),
        "Raymer Table 6.4 typical value for the class, +/- 30 %",
    ));
    let mut sm_check = band(
        "Static margin at this CG",
        sm,
        Some(sm_lo),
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
    checks.push(band(
        "Aileron chord ratio",
        ca,
        Some(0.15),
        Some(0.30),
        "Raymer Sec. 6.6: 15 to 25 % of the wing chord; Roskam Part II Sec. 6.8: 0.22 to 0.30",
    ));
    let (sp_lo, sp_hi) = aileron_span_band(ca);
    checks.push(band(
        "Aileron span ratio",
        e2 - e1,
        Some(sp_lo),
        Some(sp_hi),
        "Raymer Fig. 6.3 historical band for this chord ratio (approximate read-off); Roskam: 0.60 to 1.00 for twins",
    ));
    checks.push(band(
        "Elevator chord ratio",
        ce,
        Some(0.25),
        Some(0.50),
        "Raymer Sec. 6.6: elevators and rudders typically 25 to 50 % of the tail chord (Table 6.5 class values 0.25 to 0.45)",
    ));
    checks.push(band(
        "Rudder chord ratio",
        cr_ratio,
        Some(0.25),
        Some(0.50),
        "Raymer Sec. 6.6: elevators and rudders typically 25 to 50 % of the tail chord (Table 6.5 class values 0.30 to 0.46)",
    ));
    let mut c = band(
        "Helix angle p b / 2V (rad)",
        helix,
        Some(inp.class.min_helix_angle()),
        None,
        "Raymer Sec. 16.6.2 (NACA 715): at least 0.07, 0.09 for fighters. Strip theory, rigid wing, no aileron reversal or adverse yaw; the military roll-time tables (Raymer Table 16.2) are not evaluated",
    );
    if helix <= 0.0 {
        c.status = Status::Fail;
    }
    checks.push(c);
    let mut c = band(
        "Rudder for 11.5 deg sideslip (deg)",
        rudder_cw,
        None,
        Some(20.0),
        "Raymer Sec. 16.5: crosswind equal to 20 % of takeoff speed is about 11.5 deg of sideslip; no more than 20 deg of rudder. Cn_dr is an estimate (placeholder effectiveness factor 0.8)",
    );
    if !rudder_cw.is_finite() || rudder_cw < 0.0 {
        c.status = Status::Fail;
    }
    checks.push(c);

    if let Some(d) = rudder_eo {
        let mut c = band(
            "Rudder for engine out (deg)",
            d,
            None,
            Some(20.0),
            "Raymer Sec. 16.5: zero sideslip at 1.1 stall speed with one engine out at the aft CG, no more than 20 deg of rudder. Drag moment fraction from Roskam Part II Eq. 11.13 to 11.16; the Cn_dr effectiveness is a placeholder; propwash is ignored",
        );
        if !d.is_finite() || d < 0.0 {
            c.status = Status::Fail;
        }
        checks.push(c);
    }

    let notes = vec![
        "Power-off, rigid, subsonic estimate. Propeller and inlet normal forces, flaps, ground effect and fuselage shape corrections are not included; apply a static margin allowance (Raymer: about 1 to 3 % for jets, 2 % per MAC of propeller ahead of the CG)."
            .to_string(),
        "Control surfaces are sized from handbook ratios and a strip-integral aileron effectiveness (rigid, no sweep, adverse yaw or reversal). Rotation elevator and the military roll-time requirements are not evaluated (engine-out rudder only when `engine_out_*` is given); final sizing needs dynamic analysis (Raymer Sec. 6.6).".to_string(),
        "Dihedral-only Cl_beta and a Munk fuselage term are estimates; run the AVL tool for a vortex-lattice check of the same geometry.".to_string(),
    ];
    let vlm = if with_vlm {
        vlm_check(inp, &geo, s, b, mac, wing_ac_vlm, x_ac_w, np_surfaces, cn_v)
    } else {
        None
    };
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
        aileron_chord_ratio: ca,
        aileron_area,
        elevator_chord_ratio: ce,
        elevator_area,
        rudder_chord_ratio: cr_ratio,
        rudder_area,
        cl_delta_a: cl_da,
        cl_p,
        helix_angle: helix,
        rudder_crosswind_deg: rudder_cw,
        rudder_engine_out_deg: rudder_eo,
        vlm,
        checks,
        notes,
    })
}

/// Names of the checks that can be optimizer constraints (`[mdo.check_constraints]`, section
/// `stability`). Each is a two-sided band in the report, so it gives two constraint rows.
pub const CHECK_NAMES: [&str; 3] = [
    "Static margin at this CG",
    "Horizontal tail volume coefficient",
    "Vertical tail volume coefficient",
];

/// Row labels of the selected checks in the order [`check_margins`] returns them: for each name
/// a lower-bound row and an upper-bound row.
pub fn check_row_labels(selected: &[String]) -> Vec<String> {
    selected
        .iter()
        .flat_map(|n| [format!("{n} (lower bound)"), format!("{n} (upper bound)")])
        .collect()
}

/// Masses and lift coefficient the balance analysis needs from the sized design.
pub struct SizedMasses {
    pub empty_kg: f64,
    pub payload_kg: f64,
    pub fuel_kg: f64,
    pub fuel_reserve_factor: f64,
    pub cl_max_landing: f64,
}

/// Normalised margins `value / upper - 1` and `1 - value / lower` (both `<= 0` when the check
/// passes, the form of the wing-loading constraints) for the selected stability checks, from
/// the same [`analyse`] as the report. The static margin is that of the most aft CG of
/// `[balance]` (every loading state, `balance::analyse`) when the project has one, otherwise the
/// one at `[stability] cg_mac`. The tail volumes are inputs of the analysis: they respond to no
/// design variable and only keep a bad input from being optimised against.
pub fn check_margins(
    inp: &StabilityInputs,
    balance: Option<&crate::balance::BalanceInputs>,
    m: &SizedMasses,
    wing_area: f64,
    selected: &[String],
) -> Result<Vec<f64>, String> {
    let r = analyse(inp, wing_area)?;
    let sm = match balance {
        Some(b) => {
            let ctx = crate::balance::BalanceContext {
                empty_kg: m.empty_kg,
                payload_kg: m.payload_kg,
                fuel_kg: m.fuel_kg,
                fuel_reserve_factor: m.fuel_reserve_factor,
                cl_max_landing: m.cl_max_landing,
                wing_area,
                stability: Some((inp, &r)),
            };
            crate::balance::analyse(b, &ctx)?
                .static_margin_aft
                .unwrap_or(r.static_margin)
        }
        None => r.static_margin,
    };
    let (ch0, cv0) = inp.typical_volumes();
    let mut out = vec![];
    for n in selected {
        let (v, (lo, hi)) = match n.as_str() {
            "Static margin at this CG" => (sm, inp.class.static_margin_limits()),
            "Horizontal tail volume coefficient" => (r.htail_volume, tail_volume_band(ch0)),
            "Vertical tail volume coefficient" => (r.vtail_volume, tail_volume_band(cv0)),
            _ => return Err(format!("unknown stability check '{n}'")),
        };
        out.push(1.0 - v / lo);
        out.push(v / hi - 1.0);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vlm_cross_check_is_present_stable_signed_and_near_the_handbook() {
        for class in [
            TailClass::JetTrainer,
            TailClass::GaSingle,
            TailClass::TwinTurboprop,
        ] {
            let inp = StabilityInputs {
                class,
                cg_mac: 0.30,
                ..Default::default()
            };
            let rep = analyse(&inp, 20.0).unwrap();
            let v = rep.vlm.as_ref().expect("vlm cross-check");
            assert!(v.cl_alpha > 0.0 && v.cm_alpha.is_finite());
            // fin gives a weathercock moment and a negative side force
            assert!(v.cn_beta > 0.0 && v.cy_beta < 0.0, "{class:?} {v:?}");
            // lifting-surface neutral point agrees with the handbook one to within 0.15 MAC
            assert!(
                (v.neutral_point_mac - v.handbook_np_surfaces_mac).abs() < 0.15,
                "{class:?}: vlm {} vs handbook {}",
                v.neutral_point_mac,
                v.handbook_np_surfaces_mac
            );
            assert!(rep
                .rows()
                .iter()
                .any(|(k, _)| k.starts_with("VLM neutral point")));
        }
    }

    #[test]
    fn lattice_wing_centre_moves_aft_for_swept_low_aspect_ratio_and_closes_the_gap() {
        let base = StabilityInputs {
            class: TailClass::JetFighter,
            aspect_ratio: 3.2,
            taper: 0.25,
            sweep_quarter_deg: 40.0,
            cg_mac: 0.29,
            ..Default::default()
        };
        let a = analyse(&base, 12.4).unwrap();
        let v = a.vlm.as_ref().unwrap();
        // Raymer Sec. 16.4: aerodynamic centre aft of 25 % MAC for swept, low-AR wings
        assert!(
            v.wing_ac_mac > 0.28 && v.wing_ac_mac < 0.40,
            "{}",
            v.wing_ac_mac
        );
        assert!((v.wing_ac_used_mac - 0.25).abs() < 1e-12);
        let b = analyse(
            &StabilityInputs {
                wing_ac_from_vlm: true,
                ..base
            },
            12.4,
        )
        .unwrap();
        let w = b.vlm.as_ref().unwrap();
        assert!((w.wing_ac_used_mac - v.wing_ac_mac).abs() < 1e-9);
        let gap = |r: &VlmCheck| (r.neutral_point_mac - r.handbook_np_surfaces_mac).abs();
        assert!(gap(w) < gap(v) * 0.5, "gap {} -> {}", gap(v), gap(w));
    }

    #[test]
    fn check_margins_are_the_report_checks_in_ratio_form() {
        let inp = StabilityInputs {
            class: TailClass::JetTrainer,
            cg_mac: 0.30,
            ..Default::default()
        };
        let rep = analyse(&inp, 20.0).unwrap();
        let sel: Vec<String> = CHECK_NAMES.iter().map(|n| n.to_string()).collect();
        let m = SizedMasses {
            empty_kg: 1000.0,
            payload_kg: 100.0,
            fuel_kg: 200.0,
            fuel_reserve_factor: 1.1,
            cl_max_landing: 2.0,
        };
        let g = check_margins(&inp, None, &m, 20.0, &sel).unwrap();
        assert_eq!(g.len(), check_row_labels(&sel).len());
        let (lo, hi) = inp.class.static_margin_limits();
        assert!((1.0 - rep.static_margin / lo - g[0]).abs() < 1e-12);
        assert!((rep.static_margin / hi - 1.0 - g[1]).abs() < 1e-12);
        // Passes the report check exactly where both margins are <= 0.
        let pass = rep
            .checks
            .iter()
            .find(|c| c.name == CHECK_NAMES[0])
            .unwrap();
        assert_eq!(pass.status == Status::Ok, g[0] <= 0.0 && g[1] <= 0.0);
        // Wing area and aspect ratio move the static margin.
        let bigger = check_margins(&inp, None, &m, 30.0, &sel).unwrap();
        assert!((bigger[1] - g[1]).abs() > 1e-6 || inp.fuselage_length_m == 0.0);
        let slender = StabilityInputs {
            aspect_ratio: 10.0,
            ..inp.clone()
        };
        let g2 = check_margins(&slender, None, &m, 20.0, &sel).unwrap();
        assert!((g2[1] - g[1]).abs() > 1e-3);
    }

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

    #[test]
    fn roll_damping_matches_rectangular_and_tapered_wing() {
        // Rectangular wing: -CLa/6.
        assert!((roll_damping(5.0, 1.0) + 5.0 / 6.0).abs() < 1e-12);
        // Numerical strip integral at taper 0.5 agrees with the closed form.
        let (s, b, lam, a) = (16.0, 11.0_f64, 0.5, 4.7);
        let cr = 2.0 * s / (b * (1.0 + lam));
        let n = 20000;
        let mut i = 0.0;
        for k in 0..n {
            let y = (k as f64 + 0.5) / n as f64 * b / 2.0;
            i += cr * (1.0 - (1.0 - lam) * 2.0 * y / b) * y * y * (b / 2.0 / n as f64);
        }
        assert!((-4.0 * a / (s * b * b) * i - roll_damping(a, lam)).abs() < 1e-6);
    }

    #[test]
    fn aileron_power_matches_numerical_strip_integral() {
        let (s, b, lam, a, tau) = (16.0, 11.0_f64, 0.45, 4.7, 0.5);
        let cr = 2.0 * s / (b * (1.0 + lam));
        let (e1, e2) = (0.5, 0.9);
        let n = 20000;
        let (y1, y2) = (e1 * b / 2.0, e2 * b / 2.0);
        let mut i = 0.0;
        for k in 0..n {
            let y = y1 + (k as f64 + 0.5) / n as f64 * (y2 - y1);
            i += cr * (1.0 - (1.0 - lam) * 2.0 * y / b) * y * ((y2 - y1) / n as f64);
        }
        let exact = 2.0 * a * tau / (s * b) * i;
        assert!((aileron_roll_power(a, tau, cr, s, b, lam, e1, e2) - exact).abs() < 1e-6);
    }

    #[test]
    fn control_surface_ratios_follow_raymer_table_6_5() {
        let r = analyse(&StabilityInputs::default(), 16.0).unwrap();
        assert!((r.elevator_chord_ratio - 0.45).abs() < 1e-12);
        assert!((r.rudder_chord_ratio - 0.40).abs() < 1e-12);
        assert!((r.aileron_chord_ratio - 0.20).abs() < 1e-12);
        // Areas are a fraction of the surface they sit on.
        assert!(r.elevator_area < 0.45 * r.htail_area && r.elevator_area > 0.3 * r.htail_area);
        assert!(r.rudder_area < 0.40 * r.vtail_area && r.rudder_area > 0.25 * r.vtail_area);
        assert!(r.aileron_area < 0.20 * 16.0 * 0.5);
        let fighter = analyse(
            &StabilityInputs {
                class: TailClass::JetFighter,
                ..Default::default()
            },
            16.0,
        )
        .unwrap();
        assert!((fighter.elevator_chord_ratio - 0.30).abs() < 1e-12);
    }

    #[test]
    fn engine_out_rudder_scales_with_thrust_and_arm() {
        let base = StabilityInputs {
            engine_out_thrust_n: 2000.0,
            engine_out_arm_m: 1.8,
            engine_out_speed_ms: 40.0,
            ..StabilityInputs::default()
        };
        let a = analyse(&base, 16.0).unwrap().rudder_engine_out_deg.unwrap();
        let b = analyse(
            &StabilityInputs {
                engine_out_thrust_n: 4000.0,
                ..base.clone()
            },
            16.0,
        )
        .unwrap()
        .rudder_engine_out_deg
        .unwrap();
        assert!(a > 0.0 && (b / a - 2.0).abs() < 1e-9, "{a} {b}");
        assert!(analyse(&StabilityInputs::default(), 16.0)
            .unwrap()
            .rudder_engine_out_deg
            .is_none());
        assert!(analyse(
            &StabilityInputs {
                engine_out_thrust_n: 100.0,
                ..StabilityInputs::default()
            },
            16.0
        )
        .is_err());
    }

    #[test]
    fn light_aircraft_roll_and_rudder_are_plausible() {
        let r = analyse(&StabilityInputs::default(), 16.0).unwrap();
        assert!(r.cl_delta_a > 0.1 && r.cl_delta_a < 0.5, "{r:?}");
        assert!(r.cl_p < -0.3 && r.cl_p > -0.8, "{r:?}");
        assert!(r.helix_angle > 0.07, "{r:?}");
        assert!(
            r.rudder_crosswind_deg > 0.0 && r.rudder_crosswind_deg < 20.0,
            "{r:?}"
        );
        let tiny = analyse(
            &StabilityInputs {
                aileron_span_inner: 0.8,
                aileron_span_outer: 0.9,
                ..Default::default()
            },
            16.0,
        )
        .unwrap();
        let h = tiny
            .checks
            .iter()
            .find(|c| c.name.starts_with("Helix"))
            .unwrap();
        assert_eq!(h.status, Status::Warn);
    }

    #[test]
    fn aileron_band_interpolates_and_clamps() {
        assert_eq!(aileron_span_band(0.20), (0.40, 0.48));
        assert_eq!(aileron_span_band(0.05), (0.67, 0.89));
        let (lo, hi) = aileron_span_band(0.175);
        assert!(lo > 0.40 && lo < 0.53 && hi > 0.48 && hi < 0.70);
    }

    #[test]
    fn rejects_bad_control_inputs() {
        for bad in [
            StabilityInputs {
                aileron_span_inner: 0.95,
                ..Default::default()
            },
            StabilityInputs {
                aileron_span_outer: 1.2,
                ..Default::default()
            },
            StabilityInputs {
                elevator_chord_ratio: 0.8,
                ..Default::default()
            },
        ] {
            assert!(analyse(&bad, 16.0).is_err());
        }
    }
}
