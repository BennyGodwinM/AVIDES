//! Propulsion integration, first look: installed thrust losses, inlet and nozzle sizing, and
//! rubber-engine scaling. Report-only: nothing here changes the constraint diagram or the sizing.
//!
//! Sources (equation numbers checked against the text of the books in the project library):
//! * Raymer, *Aircraft Design: A Conceptual Approach*, 6th ed., Ch. 13 "Thrust Installation
//!   Corrections": inlet ram recovery loss Eq. (13.6) with `Cram` 1.35 subsonic and
//!   `1.35 - 0.15 (M - 1)` supersonic, Eq. (13.7); MIL-E-5008B reference recovery Eq. (13.5);
//!   internal duct recovery 0.96 straight, 0.94 S duct, 0.98 short podded; bleed loss Eq. (13.8)
//!   with `Cbleed` about 2.0 and bleed 1 to 5 percent; power extraction "slightly less than the
//!   percent of power extracted"; SFC is converted to fuel flow before dividing by installed thrust.
//! * Raymer Ch. 10: inlet capture area, Eqs. (10.16) to (10.19) and Table 10.2 (secondary air),
//!   engine mass flow +3 percent for tolerances, nozzle exit area 0.5 to 0.7 (subsonic) or 1.2 to 1.6
//!   (supersonic afterburning) times capture area, mass flow about 127 kg/s per m2 of front face;
//!   engine scaling Eqs. (10.1) to (10.3): `L ~ SF^0.4`, `D ~ SF^0.5`, `W ~ SF^1.1`.
//! * Mattingly, Heiser and Pratt, *Aircraft Engine Design* 2nd ed., Eqs. (4.12a) to (4.12d): the
//!   same MIL-E-5008B recovery (also given for M > 5).
//!
//! Limits: the inlet and nozzle models are statistical first looks. Spillage (additive) drag,
//! bypass drag, distortion and throttle-dependent trim drag are not modelled; the nozzle drag is a
//! user-supplied coefficient. Jet engines only (propeller projects are rejected).

use crate::atmosphere::isa;
use crate::project::Project;
use crate::solve::Solution;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

const GAMMA: f64 = 1.4;
const R_AIR: f64 = 287.05;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Installation {
    /// Engines on the aircraft (the sized thrust is split between them).
    #[serde(default = "one_engine")]
    pub engines: f64,
    #[serde(default)]
    pub inlet: Inlet,
    /// Engine bleed air as a fraction of engine mass flow (Raymer: 0.01 to 0.05).
    #[serde(default)]
    pub bleed_fraction: f64,
    /// Bleed correction factor (Raymer: about 2.0 if the manufacturer gives none).
    #[serde(default = "d_cbleed")]
    pub c_bleed: f64,
    /// Extracted shaft power as a fraction of engine power. The thrust loss is taken equal to it,
    /// which slightly overstates the loss (Raymer), so this is the conservative side.
    #[serde(default)]
    pub power_extraction_fraction: f64,
    #[serde(default)]
    pub nozzle: Nozzle,
    /// Reference engine to scale (rubber engine). Optional.
    #[serde(default)]
    pub engine: Option<RubberEngine>,
    /// Flight conditions to evaluate. Default: sea-level static and Mach 0.8 at 11 km.
    #[serde(default)]
    pub conditions: Vec<Condition>,
}

impl Default for Installation {
    fn default() -> Self {
        Installation {
            engines: 1.0,
            inlet: Inlet::default(),
            bleed_fraction: 0.0,
            c_bleed: d_cbleed(),
            power_extraction_fraction: 0.0,
            nozzle: Nozzle::default(),
            engine: None,
            conditions: Vec::new(),
        }
    }
}

fn one_engine() -> f64 {
    1.0
}
fn d_cbleed() -> f64 {
    2.0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Inlet {
    /// Internal duct total-pressure recovery (Raymer: 0.98 short podded, 0.96 straight, 0.94 S duct).
    #[serde(default = "d_duct")]
    pub duct_recovery: f64,
    /// Shock-system recovery of the installed inlet. Absent: the MIL-E-5008B reference value
    /// (so there is no shock-system penalty relative to the engine data).
    #[serde(default)]
    pub shock_recovery: Option<f64>,
    /// Design Mach number for sizing (Raymer: 0.1 to 0.2 above the maximum speed).
    #[serde(default = "d_mach")]
    pub design_mach: f64,
    #[serde(default = "d_alt")]
    pub design_altitude_m: f64,
    /// Mach number at the engine face (about 0.4 for turbofans).
    #[serde(default = "d_face")]
    pub face_mach: f64,
    /// Engine air mass flow at the design condition (kg/s, total for one engine). Absent: scaled
    /// from the sea-level static flow of the rubber engine (or 127 kg/s per m2 of 80 percent of
    /// the maximum diameter) by the corrected-flow ratio.
    #[serde(default)]
    pub mass_flow_kg_s: Option<f64>,
    /// Manufacturing tolerance on mass flow (Raymer: 3 percent).
    #[serde(default = "d_margin")]
    pub mass_flow_margin: f64,
    /// Secondary air as a fraction of engine flow (Raymer Table 10.2: 0.03 transport, 0.20 fighter).
    #[serde(default = "d_secondary")]
    pub secondary_flow_fraction: f64,
    /// Extra capture area for boundary-layer bleed, as a fraction (Raymer Fig. 10.19; 0 for subsonic).
    #[serde(default)]
    pub bleed_area_fraction: f64,
}

fn d_duct() -> f64 {
    0.98
}
fn d_mach() -> f64 {
    0.85
}
fn d_alt() -> f64 {
    11_000.0
}
fn d_face() -> f64 {
    0.4
}
fn d_margin() -> f64 {
    0.03
}
fn d_secondary() -> f64 {
    0.03
}

impl Default for Inlet {
    fn default() -> Self {
        Inlet {
            duct_recovery: d_duct(),
            shock_recovery: None,
            design_mach: d_mach(),
            design_altitude_m: d_alt(),
            face_mach: d_face(),
            mass_flow_kg_s: None,
            mass_flow_margin: d_margin(),
            secondary_flow_fraction: d_secondary(),
            bleed_area_fraction: 0.0,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Nozzle {
    /// Thrust lost to nozzle efficiency relative to the manufacturer's nozzle (fraction, 0 if the
    /// manufacturer's nozzle is used).
    #[serde(default)]
    pub thrust_loss_fraction: f64,
    /// Exit area over inlet capture area. Absent: 0.6 subsonic design, 1.4 supersonic (Raymer Ch. 10).
    #[serde(default)]
    pub area_ratio: Option<f64>,
    /// Nozzle (boat-tail) drag coefficient on `drag_ref_area_m2` (Raymer Table 13.1 gives typical
    /// subsonic values against the maximum fuselage cross-section). Default 0 (podded nacelle).
    #[serde(default)]
    pub drag_cd: f64,
    #[serde(default)]
    pub drag_ref_area_m2: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RubberEngine {
    pub name: String,
    /// Sea-level static thrust of the reference engine (kN).
    pub thrust_kn: f64,
    pub mass_kg: f64,
    pub length_m: f64,
    pub diameter_m: f64,
    /// Thrust specific fuel consumption (kg/(N h) is not used: mg/(N s) as in Raymer's SI forms).
    pub sfc_mg_per_ns: f64,
    /// Sea-level static air mass flow (kg/s). Absent: 127 (0.8 D)^2.
    #[serde(default)]
    pub mass_flow_kg_s: Option<f64>,
    /// Technology factor on weight and length (Raymer suggests 0.8 for a next-generation engine).
    #[serde(default = "d_one")]
    pub weight_factor: f64,
    /// Technology factor on SFC (Raymer suggests 0.8 for a next-generation engine).
    #[serde(default = "d_one")]
    pub sfc_factor: f64,
}

fn d_one() -> f64 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub name: String,
    pub altitude_m: f64,
    pub mach: f64,
}

// ---------------------------------------------------------------------------------------------
// Gas-dynamics helpers
// ---------------------------------------------------------------------------------------------

/// Isentropic `A/A*` for Mach `m`, Raymer Eq. (10.17).
pub fn area_ratio(m: f64) -> f64 {
    (1.0 / m) * ((1.0 + 0.2 * m * m) / 1.2).powi(3)
}

/// Total-pressure ratio across a normal shock at upstream Mach `m` (>= 1), gamma = 1.4.
pub fn normal_shock_recovery(m: f64) -> f64 {
    if m <= 1.0 {
        return 1.0;
    }
    let g = GAMMA;
    let a = ((g + 1.0) * m * m / ((g - 1.0) * m * m + 2.0)).powf(g / (g - 1.0));
    let b = ((g + 1.0) / (2.0 * g * m * m - (g - 1.0))).powf(1.0 / (g - 1.0));
    a * b
}

/// MIL-E-5008B reference ram recovery: Raymer Eq. (13.5), Mattingly Eqs. (4.12b) to (4.12d).
pub fn mil_e_5008b(m: f64) -> f64 {
    if m <= 1.0 {
        1.0
    } else if m < 5.0 {
        1.0 - 0.075 * (m - 1.0).powf(1.35)
    } else {
        800.0 / (m.powi(4) + 935.0)
    }
}

/// Raymer's `Cram`: 1.35 subsonic, `1.35 - 0.15 (M - 1)` supersonic, Eq. (13.7).
pub fn c_ram(m: f64) -> f64 {
    if m <= 1.0 {
        1.35
    } else {
        1.35 - 0.15 * (m - 1.0)
    }
}

/// Mass flow per unit area (kg/s/m2) at Mach `m` for total pressure `pt` (Pa) and temperature `tt` (K).
fn flow_per_area(m: f64, pt: f64, tt: f64) -> f64 {
    pt / tt.sqrt() * (GAMMA / R_AIR).sqrt() * m * (1.0 + 0.2 * m * m).powi(-3)
}

impl Installation {
    pub fn check(&self) -> Result<(), String> {
        let frac = |name: &str, v: f64, hi: f64| -> Result<(), String> {
            if v.is_finite() && (0.0..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("installation: {name} must be between 0 and {hi}"))
            }
        };
        if !(self.engines >= 1.0 && self.engines.is_finite()) {
            return Err("installation: engines must be at least 1".into());
        }
        frac("bleed_fraction", self.bleed_fraction, 0.2)?;
        frac(
            "power_extraction_fraction",
            self.power_extraction_fraction,
            0.5,
        )?;
        frac(
            "nozzle.thrust_loss_fraction",
            self.nozzle.thrust_loss_fraction,
            0.3,
        )?;
        frac("inlet.mass_flow_margin", self.inlet.mass_flow_margin, 0.5)?;
        frac(
            "inlet.secondary_flow_fraction",
            self.inlet.secondary_flow_fraction,
            1.0,
        )?;
        frac(
            "inlet.bleed_area_fraction",
            self.inlet.bleed_area_fraction,
            1.0,
        )?;
        if !(self.inlet.duct_recovery > 0.5 && self.inlet.duct_recovery <= 1.0) {
            return Err("installation: inlet.duct_recovery must be in (0.5, 1]".into());
        }
        if let Some(r) = self.inlet.shock_recovery {
            if !(r > 0.3 && r <= 1.0) {
                return Err("installation: inlet.shock_recovery must be in (0.3, 1]".into());
            }
        }
        if !(self.inlet.face_mach > 0.1 && self.inlet.face_mach < 0.9) {
            return Err("installation: inlet.face_mach must be in (0.1, 0.9)".into());
        }
        if !(self.inlet.design_mach > 0.1 && self.inlet.design_mach < 5.0) {
            return Err("installation: inlet.design_mach must be in (0.1, 5)".into());
        }
        if self.c_bleed < 0.0 || self.nozzle.drag_cd < 0.0 || self.nozzle.drag_ref_area_m2 < 0.0 {
            return Err("installation: c_bleed, nozzle.drag_cd and nozzle.drag_ref_area_m2 must not be negative".into());
        }
        if let Some(e) = &self.engine {
            let pos = [
                e.thrust_kn,
                e.mass_kg,
                e.length_m,
                e.diameter_m,
                e.sfc_mg_per_ns,
                e.weight_factor,
                e.sfc_factor,
            ];
            if pos.iter().any(|v| !(*v > 0.0 && v.is_finite())) {
                return Err("installation.engine: all values must be positive".into());
            }
        }
        for c in &self.conditions {
            if !(c.mach >= 0.0 && c.mach < 5.0 && c.altitude_m.is_finite()) {
                return Err(format!(
                    "installation.conditions `{}`: bad Mach or altitude",
                    c.name
                ));
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// Results
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
pub struct ConditionResult {
    pub name: String,
    pub altitude_m: f64,
    pub mach: f64,
    /// Inlet total-pressure recovery used (shock system times duct).
    pub recovery: f64,
    /// Reference recovery assumed in the engine data (1 subsonic, MIL-E-5008B supersonic).
    pub reference_recovery: f64,
    pub ram_loss_pct: f64,
    pub bleed_loss_pct: f64,
    pub power_extraction_loss_pct: f64,
    pub nozzle_loss_pct: f64,
    /// Installed thrust over uninstalled thrust.
    pub installed_fraction: f64,
    pub uninstalled_thrust_n: f64,
    pub installed_thrust_n: f64,
    pub nozzle_drag_n: f64,
    pub net_propulsive_force_n: f64,
    /// Installed SFC over uninstalled SFC: the fuel flow stays the same while the net force falls.
    pub sfc_ratio: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct InletSizing {
    pub design_mach: f64,
    pub design_altitude_m: f64,
    pub engine_mass_flow_kg_s: f64,
    pub total_mass_flow_kg_s: f64,
    pub face_area_m2: f64,
    pub capture_area_m2: f64,
    /// Throat-to-face area ratio (subsonic design only).
    pub throat_to_face: Option<f64>,
    pub capture_diameter_m: f64,
    pub nozzle_exit_area_m2: f64,
    pub nozzle_exit_diameter_m: f64,
    pub nozzle_area_ratio: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct RubberResult {
    pub name: String,
    pub scale_factor: f64,
    pub thrust_kn: f64,
    pub mass_kg: f64,
    pub length_m: f64,
    pub diameter_m: f64,
    pub sfc_mg_per_ns: f64,
    pub mass_flow_kg_s: f64,
    pub thrust_to_weight: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub name: String,
    pub engines: f64,
    /// Sea-level static uninstalled thrust per engine from the sizing (N).
    pub thrust_per_engine_n: f64,
    pub conditions: Vec<ConditionResult>,
    pub rubber: Option<RubberResult>,
    pub inlet: Option<InletSizing>,
    pub notes: Vec<String>,
}

/// Rubber-engine scaling of a reference engine to `thrust_n` (per engine), Raymer Eqs. (10.1) to (10.3).
pub fn scale_engine(e: &RubberEngine, thrust_n: f64) -> RubberResult {
    let sf = thrust_n / (e.thrust_kn * 1000.0);
    let mass = e.mass_kg * sf.powf(1.1) * e.weight_factor;
    let flow0 = e
        .mass_flow_kg_s
        .unwrap_or_else(|| 127.0 * (0.8 * e.diameter_m).powi(2));
    RubberResult {
        name: e.name.clone(),
        scale_factor: sf,
        thrust_kn: thrust_n / 1000.0,
        mass_kg: mass,
        length_m: e.length_m * sf.powf(0.4) * e.weight_factor,
        diameter_m: e.diameter_m * sf.powf(0.5),
        sfc_mg_per_ns: e.sfc_mg_per_ns * e.sfc_factor,
        // Thrust is roughly proportional to mass flow (Raymer, Sec. 10.4).
        mass_flow_kg_s: flow0 * sf,
        thrust_to_weight: thrust_n / (mass * 9.80665),
    }
}

/// Installed-thrust losses at one flight condition. `t_unins` is the uninstalled thrust (N, all engines).
pub fn evaluate_condition(inst: &Installation, c: &Condition, t_unins: f64) -> ConditionResult {
    let m = c.mach;
    let reference = mil_e_5008b(m);
    let shock = inst.inlet.shock_recovery.unwrap_or(reference);
    let recovery = shock * inst.inlet.duct_recovery;
    // Eq. (13.6): the engine data already carry the reference recovery.
    let ram = (c_ram(m) * (reference - recovery) * 100.0).max(0.0);
    let bleed = inst.c_bleed * inst.bleed_fraction * 100.0;
    let pwr = inst.power_extraction_fraction * 100.0;
    let noz = inst.nozzle.thrust_loss_fraction * 100.0;
    let fraction = (1.0 - (ram + bleed + pwr + noz) / 100.0).max(0.0);
    let q = 0.5 * isa(c.altitude_m).density * (m * isa(c.altitude_m).sound_speed).powi(2);
    let drag = inst.nozzle.drag_cd * inst.nozzle.drag_ref_area_m2 * q;
    let installed = t_unins * fraction;
    let net = installed - drag;
    ConditionResult {
        name: c.name.clone(),
        altitude_m: c.altitude_m,
        mach: m,
        recovery,
        reference_recovery: reference,
        ram_loss_pct: ram,
        bleed_loss_pct: bleed,
        power_extraction_loss_pct: pwr,
        nozzle_loss_pct: noz,
        installed_fraction: fraction,
        uninstalled_thrust_n: t_unins,
        installed_thrust_n: installed,
        nozzle_drag_n: drag,
        net_propulsive_force_n: net,
        sfc_ratio: if net > 0.0 {
            t_unins / net
        } else {
            f64::INFINITY
        },
    }
}

/// Inlet capture area and nozzle exit area from the engine mass flow at the design condition.
/// Subsonic: Raymer Eqs. (10.16) and (10.17) with the inlet-face Mach midway between the freestream
/// and engine-face Mach. Supersonic (shock on cowl): Eq. (10.18), `A = mdot / (rho V)`.
pub fn size_inlet(i: &Inlet, nozzle: &Nozzle, mass_flow_design: f64) -> InletSizing {
    let a = isa(i.design_altitude_m);
    let m0 = i.design_mach;
    let me = mass_flow_design * (1.0 + i.mass_flow_margin);
    let total = me * (1.0 + i.secondary_flow_fraction);
    let tt = a.temperature * (1.0 + 0.2 * m0 * m0);
    let pt = a.pressure * (1.0 + 0.2 * m0 * m0).powf(3.5);
    let rec = i.shock_recovery.unwrap_or_else(|| mil_e_5008b(m0)) * i.duct_recovery;
    let face_area = total / flow_per_area(i.face_mach, pt * rec, tt);
    let (capture, throat_to_face) = if m0 <= 1.0 {
        let mt = 0.5 * (m0 + i.face_mach);
        let r = area_ratio(mt) / area_ratio(i.face_mach);
        // The engine face is not the same station as the capture streamtube: Eq. (10.16) scales the
        // face area by the throat/face ratio to get the inlet-face (capture) area at Mach `mt`.
        (face_area * r, Some(r))
    } else {
        (total / (a.density * m0 * a.sound_speed), None)
    };
    let capture = capture * (1.0 + i.bleed_area_fraction);
    let ratio = nozzle
        .area_ratio
        .unwrap_or(if m0 > 1.0 { 1.4 } else { 0.6 });
    let exit = ratio * capture;
    let dia = |area: f64| (4.0 * area / std::f64::consts::PI).sqrt();
    InletSizing {
        design_mach: m0,
        design_altitude_m: i.design_altitude_m,
        engine_mass_flow_kg_s: me,
        total_mass_flow_kg_s: total,
        face_area_m2: face_area,
        capture_area_m2: capture,
        throat_to_face,
        capture_diameter_m: dia(capture),
        nozzle_exit_area_m2: exit,
        nozzle_exit_diameter_m: dia(exit),
        nozzle_area_ratio: ratio,
    }
}

/// Build the report for a solved project. `spec` is the project's `[installation]` table (defaults if absent).
pub fn analyze(p: &Project, sol: &Solution) -> Result<Report, String> {
    if p.propulsion.is_propeller() {
        return Err(
            "acd install covers jet engines; the propeller project has no inlet or nozzle model"
                .into(),
        );
    }
    let default = Installation::default();
    let spec = p.installation.as_ref().unwrap_or(&default);
    spec.check()?;
    let d = sol
        .design
        .as_ref()
        .ok_or("the project has no feasible design point to install an engine for")?;
    let t_total = d.installed;
    let t_each = t_total / spec.engines;
    let mut notes = vec![
        "First-look statistical model (Raymer Ch. 10 and 13); spillage, bypass and trim drag are not modelled.".to_string(),
    ];
    if p.installation.is_none() {
        notes.push("No [installation] table: defaults used (podded nacelle, 0.98 duct recovery, no bleed or power extraction).".into());
    }
    let conds: Vec<Condition> = if spec.conditions.is_empty() {
        vec![
            Condition {
                name: "Sea-level static".into(),
                altitude_m: 0.0,
                mach: 0.0,
            },
            Condition {
                name: "Cruise".into(),
                altitude_m: 11_000.0,
                mach: 0.8,
            },
        ]
    } else {
        spec.conditions.clone()
    };
    let conditions = conds
        .iter()
        .map(|c| {
            let alpha = p.propulsion.alpha(c.altitude_m, c.mach);
            evaluate_condition(spec, c, alpha * t_total)
        })
        .collect();
    let rubber = spec.engine.as_ref().map(|e| scale_engine(e, t_each));
    // Engine flow at the design condition: given, or the static flow carried by the corrected-flow ratio.
    let flow = match (spec.inlet.mass_flow_kg_s, &rubber) {
        (Some(f), _) => Some(f),
        (None, Some(r)) => {
            let i = &spec.inlet;
            let a = isa(i.design_altitude_m);
            let ram = 1.0 + 0.2 * i.design_mach * i.design_mach;
            let rec = i
                .shock_recovery
                .unwrap_or_else(|| mil_e_5008b(i.design_mach))
                * i.duct_recovery;
            notes.push("Design-point engine mass flow taken from the scaled static flow by the corrected-flow ratio (an approximation: real engines unchoke and throttle with Mach).".into());
            Some(r.mass_flow_kg_s * a.delta * ram.powf(3.5) * rec / (a.theta * ram).sqrt())
        }
        (None, None) => None,
    };
    let inlet = flow.map(|f| size_inlet(&spec.inlet, &spec.nozzle, f));
    if inlet.is_none() {
        notes.push("Inlet and nozzle sizing skipped: give [installation.inlet] mass_flow_kg_s or a reference [installation.engine].".into());
    }
    Ok(Report {
        name: p.name.clone(),
        engines: spec.engines,
        thrust_per_engine_n: t_each,
        conditions,
        rubber,
        inlet,
        notes,
    })
}

impl Report {
    pub fn render(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "Propulsion installation: {}", self.name);
        let _ = writeln!(
            s,
            "  {} engine(s), sized sea-level static thrust {:.1} kN each",
            self.engines,
            self.thrust_per_engine_n / 1000.0
        );
        let _ = writeln!(s, "\nInstalled thrust (Raymer Ch. 13)");
        for c in &self.conditions {
            let _ = writeln!(
                s,
                "  {}: M {:.2}, {:.0} m\n    recovery {:.3} (reference {:.3}); losses: ram {:.1}%, bleed {:.1}%, power {:.1}%, nozzle {:.1}%\n    installed/uninstalled {:.3}: {:.1} kN of {:.1} kN; nozzle drag {:.0} N; net force {:.1} kN; installed SFC x{:.3}",
                c.name, c.mach, c.altitude_m, c.recovery, c.reference_recovery, c.ram_loss_pct,
                c.bleed_loss_pct, c.power_extraction_loss_pct, c.nozzle_loss_pct, c.installed_fraction,
                c.installed_thrust_n / 1000.0, c.uninstalled_thrust_n / 1000.0, c.nozzle_drag_n,
                c.net_propulsive_force_n / 1000.0, c.sfc_ratio
            );
        }
        if let Some(r) = &self.rubber {
            let _ = writeln!(
                s,
                "\nRubber engine from {} (scale factor {:.3})\n  thrust {:.1} kN, mass {:.0} kg (T/W {:.2}), length {:.2} m, diameter {:.2} m, SFC {:.1} mg/(N s), static mass flow {:.1} kg/s",
                r.name, r.scale_factor, r.thrust_kn, r.mass_kg, r.thrust_to_weight, r.length_m,
                r.diameter_m, r.sfc_mg_per_ns, r.mass_flow_kg_s
            );
        }
        if let Some(i) = &self.inlet {
            let _ = writeln!(
                s,
                "\nInlet and nozzle at M {:.2}, {:.0} m (per engine)\n  engine flow {:.1} kg/s (with margin), total {:.1} kg/s; face area {:.3} m2\n  capture area {:.3} m2 (diameter {:.2} m){}\n  nozzle exit area {:.3} m2 (diameter {:.2} m), area ratio {:.2}",
                i.design_mach, i.design_altitude_m, i.engine_mass_flow_kg_s,
                i.total_mass_flow_kg_s, i.face_area_m2, i.capture_area_m2, i.capture_diameter_m,
                i.throat_to_face.map(|r| format!(", throat/face {r:.3}")).unwrap_or_default(),
                i.nozzle_exit_area_m2, i.nozzle_exit_diameter_m, i.nozzle_area_ratio
            );
        }
        for n in &self.notes {
            let _ = writeln!(s, "note: {n}");
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raymer_subsonic_inlet_example() {
        // Raymer Sec. 10.4: cruise M0.8, engine face M0.4, inlet face halfway at M0.6:
        // A/A* = 1.188 and 1.59, ratio "0.75", diameter ratio about 0.88.
        assert!((area_ratio(0.6) - 1.188).abs() < 1e-3);
        assert!((area_ratio(0.4) - 1.590).abs() < 1e-3);
        let i = Inlet {
            design_mach: 0.8,
            shock_recovery: Some(1.0),
            duct_recovery: 1.0,
            secondary_flow_fraction: 0.0,
            mass_flow_margin: 0.0,
            ..Inlet::default()
        };
        let s = size_inlet(&i, &Nozzle::default(), 100.0);
        let r = s.throat_to_face.unwrap();
        assert!((r - 0.75).abs() < 0.005, "{r}");
        // Raymer quotes about 0.88 for the diameter ratio; sqrt(0.747) is 0.864 (book rounding).
        assert!((r.sqrt() - 0.88).abs() < 0.02);
        assert!((s.capture_area_m2 - s.face_area_m2 * r).abs() < 1e-12);
        assert!((s.nozzle_area_ratio - 0.6).abs() < 1e-12);
    }

    #[test]
    fn raymer_mach2_pressure_recovery_example() {
        // Raymer Sec. 10.3: a normal shock at Mach 2 recovers 72 percent; a 10 degree wedge shock
        // (98.6) followed by the normal shock at M1.66 (87.2) gives 86 percent.
        assert!((normal_shock_recovery(2.0) - 0.7209).abs() < 1e-3);
        assert!((normal_shock_recovery(1.66) - 0.872).abs() < 2e-3);
        assert!((0.986_f64 * 0.872 - 0.86).abs() < 1e-3);
        // MIL-E-5008B at Mach 2: 1 - 0.075 (1)^1.35 = 0.925; Mattingly (4.12d) at M5 = 800/(625+935).
        assert!((mil_e_5008b(2.0) - 0.925).abs() < 1e-12);
        assert!((mil_e_5008b(0.8) - 1.0).abs() < 1e-12);
        assert!((mil_e_5008b(5.0) - 800.0 / 1560.0).abs() < 1e-12);
    }

    #[test]
    fn thrust_loss_equations_13_6_to_13_8() {
        let inst = Installation {
            bleed_fraction: 0.03,
            power_extraction_fraction: 0.01,
            ..Installation::default()
        };
        // Subsonic: reference 1.0, installed 0.98 (podded duct): 1.35 * 0.02 * 100 = 2.7 %.
        let c = evaluate_condition(
            &inst,
            &Condition {
                name: "c".into(),
                altitude_m: 11000.0,
                mach: 0.8,
            },
            100_000.0,
        );
        assert!((c.ram_loss_pct - 2.7).abs() < 1e-9);
        assert!((c.bleed_loss_pct - 6.0).abs() < 1e-9); // 2.0 * 3 %
        assert!((c.installed_fraction - (1.0 - 0.027 - 0.06 - 0.01)).abs() < 1e-9);
        assert!((c.sfc_ratio - 1.0 / c.installed_fraction).abs() < 1e-9);
        // Supersonic M2: Cram = 1.35 - 0.15 = 1.2; installed = 0.925 (reference) * 0.98.
        let c = evaluate_condition(
            &Installation::default(),
            &Condition {
                name: "s".into(),
                altitude_m: 11000.0,
                mach: 2.0,
            },
            1.0,
        );
        assert!((c.ram_loss_pct - 1.2 * 0.925 * 0.02 * 100.0).abs() < 1e-9);
    }

    #[test]
    fn nozzle_drag_reduces_net_force() {
        let mut inst = Installation::default();
        inst.nozzle.drag_cd = 0.01;
        inst.nozzle.drag_ref_area_m2 = 2.0;
        let c = evaluate_condition(
            &inst,
            &Condition {
                name: "c".into(),
                altitude_m: 0.0,
                mach: 0.0,
            },
            50_000.0,
        );
        assert_eq!(c.nozzle_drag_n, 0.0); // no dynamic pressure at rest
        let c = evaluate_condition(
            &inst,
            &Condition {
                name: "c".into(),
                altitude_m: 0.0,
                mach: 0.5,
            },
            50_000.0,
        );
        assert!(c.nozzle_drag_n > 0.0 && c.net_propulsive_force_n < c.installed_thrust_n);
    }

    #[test]
    fn rubber_scaling_eqs_10_1_to_10_3() {
        let e = RubberEngine {
            name: "ref".into(),
            thrust_kn: 100.0,
            mass_kg: 1000.0,
            length_m: 4.0,
            diameter_m: 1.0,
            sfc_mg_per_ns: 20.0,
            mass_flow_kg_s: Some(150.0),
            weight_factor: 1.0,
            sfc_factor: 1.0,
        };
        let r = scale_engine(&e, 200_000.0);
        assert!((r.scale_factor - 2.0).abs() < 1e-12);
        assert!((r.mass_kg - 1000.0 * 2f64.powf(1.1)).abs() < 1e-9);
        assert!((r.length_m - 4.0 * 2f64.powf(0.4)).abs() < 1e-9);
        assert!((r.diameter_m - 2f64.sqrt()).abs() < 1e-12);
        assert!((r.mass_flow_kg_s - 300.0).abs() < 1e-9);
        assert!((r.sfc_mg_per_ns - 20.0).abs() < 1e-12);
        // Raymer: mass flow about 127 kg/s per m2 of front face (80 percent of max diameter).
        let e2 = RubberEngine {
            mass_flow_kg_s: None,
            ..e
        };
        assert!((scale_engine(&e2, 100_000.0).mass_flow_kg_s - 127.0 * 0.64).abs() < 1e-9);
    }

    #[test]
    fn supersonic_capture_is_freestream_tube() {
        let i = Inlet {
            design_mach: 2.0,
            secondary_flow_fraction: 0.0,
            mass_flow_margin: 0.0,
            ..Inlet::default()
        };
        let s = size_inlet(&i, &Nozzle::default(), 80.0);
        let a = isa(11000.0);
        assert!((s.capture_area_m2 - 80.0 / (a.density * 2.0 * a.sound_speed)).abs() < 1e-9);
        assert!((s.nozzle_area_ratio - 1.4).abs() < 1e-12);
    }
}
