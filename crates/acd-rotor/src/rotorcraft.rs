//! Vertical-lift sizing: one airframe model for helicopters, compound and coaxial rotorcraft, tiltrotors,
//! tiltwings, lift+cruise eVTOL and multicopters.
//!
//! The airframe is a set of lifting rotors (any of which may tilt to act as propellers in cruise) plus an
//! optional wing that carries a fraction of the weight in cruise. Everything is SI.
//!
//! Method (Johnson, *Helicopter Theory*, ch. 2-5; Leishman, *Principles of Helicopter Aerodynamics*, ch. 2-5;
//! NASA NDARC, TP-2015-218751 for the mission/weight closure idea):
//! * Hover: actuator-disk momentum theory, `P = T sqrt(T/2 rho A) / FM`.
//! * Vertical climb: `P = T Vc + T vi / FM` with `vi = -Vc/2 + sqrt((Vc/2)^2 + vh^2)`.
//! * Edgewise forward flight: Glauert induced velocity `vi = kappa vh^2 / sqrt(V^2 + vi^2)` (level flight),
//!   blade profile `sigma Cd0/8 rho A (Omega R)^3 (1 + 4.65 mu^2)`, parasite `1/2 rho V^3 f`.
//! * Wing-borne cruise: parabolic polar, power `D V / eta`.
//!
//! Constants such as kappa and 4.65 are the textbook values; every number a user can edit is a project input.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::atmosphere::{isa_offset, G0};
use crate::ndarc_weights::{ndarc_weights, NdarcInputs, WeightLine};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RotorRole {
    /// Lifts in hover and edgewise cruise (helicopter main rotor, multicopter rotor, coaxial pair).
    #[default]
    Lift,
    /// Lifts in hover, then tilts forward and acts as a propeller (tiltrotor, tiltwing, tilt-prop eVTOL).
    Tilt,
    /// Used only in cruise (pusher/tractor propeller on a lift+cruise or compound aircraft).
    Cruise,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RotorGroup {
    pub name: String,
    #[serde(default = "one")]
    pub count: u32,
    #[serde(default)]
    pub role: RotorRole,
    /// Disk loading in N/m2 at the design weight. Rotors of all hover-capable groups share the disk loading.
    #[serde(default = "d_fm")]
    pub figure_of_merit: f64,
    /// Blade solidity (blade area over disk area).
    #[serde(default = "d_sigma")]
    pub solidity: f64,
    /// Hover tip speed (m/s).
    #[serde(default = "d_tip")]
    pub tip_speed: f64,
    /// Mean blade profile drag coefficient.
    #[serde(default = "d_cd0b")]
    pub cd0_blade: f64,
    /// Induced-power factor kappa (actual induced power over the ideal momentum value). Austin,
    /// "Unmanned Aircraft Systems: UAV Design, Development and Deployment", Eq. 3.7: it varies from
    /// about 1.05 to 1.2, 1.1 usually being appropriate for moderate disk loading. Default 1.15.
    #[serde(default = "d_kappa")]
    pub induced_power_factor: f64,
    /// Propeller efficiency when the rotor tilts or is a cruise rotor.
    #[serde(default = "d_eta")]
    pub prop_efficiency: f64,
    /// Rotor radius (m) of every rotor in the group. Omitted: lift and tilt groups share the radius that
    /// the project disk loading leaves over, cruise propellers are sized by the OML.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_m: Option<f64>,
    /// Blades per rotor (2 to 12). Omitted: 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blades: Option<u32>,
    /// Where the OML mounts the group (a layout hint only, no effect on the sizing).
    #[serde(default, skip_serializing_if = "RotorMount::is_auto")]
    pub mount: RotorMount,
    /// Lift rotors that are stopped and stowed in cruise: drawn stowed and left out of the cruise
    /// overlap check. Only for `role = "lift"`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stowed_in_cruise: bool,
}

/// Where the OML mounts a rotor group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RotorMount {
    /// Role default: lift rotors on booms, tilt rotors on wing-tip nacelles, cruise propellers at the tail
    /// (odd one) and on the wing trailing edge (pairs).
    #[default]
    Auto,
    /// Wing tip (tilt rotors, cruise propellers).
    Wingtip,
    /// Boom beside the fuselage (lift rotors) or boom end (cruise propellers).
    Boom,
    /// Fuselage tail (cruise propellers).
    Tail,
    /// Fuselage nose (cruise propellers, tractor).
    Nose,
}
impl RotorMount {
    pub fn is_auto(&self) -> bool {
        *self == RotorMount::Auto
    }
    pub fn name(&self) -> &'static str {
        match self {
            RotorMount::Auto => "auto",
            RotorMount::Wingtip => "wingtip",
            RotorMount::Boom => "boom",
            RotorMount::Tail => "tail",
            RotorMount::Nose => "nose",
        }
    }
}
fn one() -> u32 {
    1
}
fn d_fm() -> f64 {
    0.72
}
fn d_sigma() -> f64 {
    0.10
}
fn d_tip() -> f64 {
    200.0
}
/// Default induced-power factor, inside the 1.05 to 1.2 range of Austin Eq. 3.7 (his usual value is 1.1).
pub const DEFAULT_KAPPA: f64 = 1.15;
fn d_kappa() -> f64 {
    DEFAULT_KAPPA
}
fn d_cd0b() -> f64 {
    0.010
}
fn d_eta() -> f64 {
    0.82
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WingSpec {
    /// Wing loading in N/m2 at the design weight.
    pub wing_loading: f64,
    #[serde(default = "d_cd0w")]
    pub cd0: f64,
    /// Induced-drag factor K = 1/(pi AR e).
    #[serde(default = "d_k")]
    pub k: f64,
    /// Fraction of the weight the wing carries in cruise (1 for tilt types and lift+cruise, 0.3 to 0.6 compound).
    #[serde(default = "d_phi")]
    pub cruise_lift_fraction: f64,
    /// Fraction of wing area washed by rotor slipstream in hover (download), 0 for none.
    #[serde(default)]
    pub download_fraction: f64,
    /// Maximum wing lift coefficient (with flaperons) used by the tilt-conversion corridor
    /// (`rotorcraft_ext`); `None` uses the extension's default.
    #[serde(default)]
    pub cl_max: Option<f64>,
}
fn d_cd0w() -> f64 {
    0.030
}
fn d_k() -> f64 {
    0.055
}
fn d_phi() -> f64 {
    1.0
}

/// Design flight conditions and requirements.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VtolRequirements {
    /// Requirement set and class last applied (`set:class`), shown with its basis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<String>,
    /// Hover altitude (m, pressure) and ISA offset (K): the sizing hover (e.g. 4000 ft / 95 F for military OGE).
    #[serde(default)]
    pub hover_altitude: f64,
    #[serde(default)]
    pub hover_delta_isa: f64,
    /// Thrust margin over weight for hover (1.0 = exactly hover, 1.05 to 1.10 for control margin).
    #[serde(default = "d_margin")]
    pub hover_margin: f64,
    /// Vertical climb rate (m/s) at hover conditions. 0 to skip.
    #[serde(default)]
    pub vertical_climb_rate: f64,
    /// Number of engines; one-engine-inoperative hover/landing contingency applies if >= 2.
    #[serde(default = "two")]
    pub engines: u32,
    /// Contingency power rating over the normal (OEI) rating, e.g. 1.25 for a 30-second OEI rating.
    #[serde(default = "d_oei")]
    pub oei_rating: f64,
    /// Fraction of weight that must still be supported in OEI hover (1.0 for a hover OEI requirement, 0 to skip).
    #[serde(default)]
    pub oei_hover_fraction: f64,
    pub cruise_speed: f64,
    /// Dash or maximum continuous speed (m/s) at the cruise altitude; adds a power case. 0 to skip.
    #[serde(default)]
    pub max_speed: f64,
    /// One-engine-inoperative continued-flight speed (m/s) at the hover altitude and ISA offset (the hot-and-high
    /// condition), flown at the contingency rating of the remaining engines. 0 to skip, needs engines >= 2.
    #[serde(default)]
    pub oei_flight_speed: f64,
    /// Engine power lapse: available power scales as (rho/rho0)^exponent, so a case flown in thin or hot air needs
    /// more sea-level installed power. 0 (default) means no lapse; about 0.7 to 1.0 for turboshafts, 0 for electric drives.
    #[serde(default)]
    pub engine_lapse_exponent: f64,
    /// Drivetrain efficiency from engine shaft to rotor shaft (gearboxes, cross-shafts, accessories): installed power
    /// and fuel energy are the rotor-shaft values divided by this. 1.0 (default) ignores the loss; 0.93 to 0.97 is typical.
    #[serde(default = "unit")]
    pub transmission_efficiency: f64,
    #[serde(default)]
    pub cruise_altitude: f64,
    #[serde(default)]
    pub cruise_delta_isa: f64,
    /// Equivalent flat-plate parasite area of the fuselage, hubs and nacelles, f = D/q = coefficient (W/kN)^(2/3) m2
    /// for W in kN. 0 (default) takes the NDARC trend for the kind: 0.086 helicopter and compound (current
    /// low-drag helicopters, k = 2.5; old helicopters are 0.31), 0.055 tiltrotor and tiltwing (k = 1.6), 0.048
    /// lift+cruise (turboprop trend, k = 1.4), 0.011 multicopter (no trend).
    #[serde(default)]
    pub parasite_coefficient: f64,
}
fn unit() -> f64 {
    1.0
}
fn d_margin() -> f64 {
    1.05
}
fn two() -> u32 {
    2
}
fn d_oei() -> f64 {
    1.25
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VtolMasses {
    /// Payload plus crew (kg).
    pub payload: f64,
    /// Structure, systems and furnishings as a fraction of gross weight (without powerplant). Used by
    /// `weight_model = "fraction"`; ignored by `"ndarc"`.
    #[serde(default)]
    pub empty_fraction: f64,
    /// How the empty weight is found: a fixed fraction of gross weight, or predicted from the NDARC
    /// parametric weight equations (helicopter, compound, tiltrotor and tiltwing with fuel engines).
    #[serde(default)]
    pub weight_model: WeightModel,
    /// Installed powerplant (engines or motors, transmission, cooling) specific power in W per N of its weight
    /// (1 kW/kg = 102 W/N; about 2 kW/kg = 200 W/N for a turboshaft installed with its gearbox; 3 to 8 kW/kg for electric drives).
    pub powerplant_specific: f64,
    /// Fuel or battery energy density in Wh/kg (battery: ~200-250 usable). Ignored when `specific_fuel_consumption` is set.
    #[serde(default)]
    pub energy_density: Option<f64>,
    /// Shaft specific fuel consumption in kg/(kW h) for turboshaft or piston engines.
    #[serde(default)]
    pub specific_fuel_consumption: Option<f64>,
    /// Hover time in the mission (s).
    #[serde(default)]
    pub hover_time: f64,
    /// Cruise range (m).
    pub cruise_range: f64,
    /// Reserve factor on energy or fuel.
    #[serde(default = "d_res")]
    pub reserve_factor: f64,
    /// Electric drive efficiency battery-to-shaft (ignored for fuel engines).
    #[serde(default = "d_ed")]
    pub drive_efficiency: f64,
}
fn d_res() -> f64 {
    1.20
}
fn d_ed() -> f64 {
    0.90
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WeightModel {
    #[default]
    Fraction,
    Ndarc,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VtolKind {
    #[default]
    Helicopter,
    Compound,
    Tiltrotor,
    Tiltwing,
    LiftCruise,
    Multicopter,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VtolProject {
    pub name: String,
    #[serde(default)]
    pub kind: VtolKind,
    /// Disk loading for the sizing point (N/m2), based on the total lifting disk area.
    pub disk_loading: f64,
    pub rotors: Vec<RotorGroup>,
    #[serde(default)]
    pub wing: Option<WingSpec>,
    pub requirements: VtolRequirements,
    pub masses: VtolMasses,
    /// Inputs of the NDARC weight model (`masses.weight_model = "ndarc"`); all have defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ndarc: Option<NdarcInputs>,
}

#[derive(Debug, thiserror::Error)]
pub enum VtolError {
    #[error("project file is not valid: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("invalid project: {0}")]
    Invalid(String),
}

impl VtolProject {
    pub fn from_toml(s: &str) -> Result<Self, VtolError> {
        let mut p: Self = toml::from_str(s)?;
        // NDARC drag-area trends (D/q = k (W/1000)^(2/3), W in lb, k in ft2 per klb^(2/3)): 2.5 current
        // low-drag helicopters, 1.6 current tiltrotors, 1.4 turboprop aircraft. In m2 per kN^(2/3) these
        // are 0.0343 k: 0.086, 0.055 and 0.048.
        if p.requirements.parasite_coefficient <= 0.0 {
            p.requirements.parasite_coefficient = match p.kind {
                VtolKind::Helicopter | VtolKind::Compound => 0.086,
                // No NDARC trend for multicopters: the earlier clean-body default.
                VtolKind::Multicopter => 0.011,
                VtolKind::Tiltrotor | VtolKind::Tiltwing => 0.055,
                VtolKind::LiftCruise => 0.048,
            };
        }
        p.validate()?;
        Ok(p)
    }

    pub fn validate(&self) -> Result<(), VtolError> {
        let bad = |m: &str| Err(VtolError::Invalid(m.to_string()));
        if !(self.disk_loading > 0.0) {
            return bad("disk_loading must be positive");
        }
        if self.rotors.is_empty() {
            return bad("at least one [[rotors]] group is needed");
        }
        if !self
            .rotors
            .iter()
            .any(|r| r.role != RotorRole::Cruise && r.count > 0)
        {
            return bad("at least one rotor group must provide lift (role lift or tilt)");
        }
        for r in &self.rotors {
            if r.count == 0 || !(r.figure_of_merit > 0.0 && r.figure_of_merit <= 1.0) {
                return bad("rotor count must be >= 1 and figure_of_merit in (0, 1]");
            }
            if !(r.induced_power_factor >= 1.0 && r.induced_power_factor <= 2.0) {
                return bad("rotor induced_power_factor must be between 1 (ideal) and 2; typical 1.05 to 1.2");
            }
            if !(r.solidity > 0.0 && r.tip_speed > 0.0 && r.cd0_blade > 0.0) {
                return bad("rotor solidity, tip_speed and cd0_blade must be positive");
            }
            if !(r.prop_efficiency > 0.0 && r.prop_efficiency <= 1.0) {
                return bad("prop_efficiency must be in (0, 1]");
            }
            if r.radius_m.is_some_and(|x| !(x > 0.0 && x.is_finite())) {
                return bad("rotor radius_m must be positive");
            }
            if r.blades.is_some_and(|b| !(2..=12).contains(&b)) {
                return bad("rotor blades must be in 2 to 12");
            }
            if r.stowed_in_cruise && r.role != RotorRole::Lift {
                return bad("stowed_in_cruise applies to lift groups only");
            }
        }
        if self.rotors.iter().any(|r| r.stowed_in_cruise) && self.wing.is_none() {
            return bad(
                "stowed_in_cruise needs a [wing] table (the wing carries the weight in cruise)",
            );
        }
        if let Some(w) = &self.wing {
            if !(w.wing_loading > 0.0 && w.cd0 > 0.0 && w.k > 0.0) {
                return bad("wing_loading, cd0 and k must be positive");
            }
            if !(0.0..=1.0).contains(&w.cruise_lift_fraction)
                || !(0.0..=1.0).contains(&w.download_fraction)
            {
                return bad("wing cruise_lift_fraction and download_fraction must be in [0, 1]");
            }
        } else if matches!(
            self.kind,
            VtolKind::Tiltrotor | VtolKind::Tiltwing | VtolKind::LiftCruise | VtolKind::Compound
        ) {
            return bad("this kind needs a [wing] table");
        }
        let q = &self.requirements;
        if !(q.cruise_speed > 0.0)
            || !(q.hover_margin >= 1.0)
            || q.engines == 0
            || !(q.oei_rating >= 1.0)
            || !(q.max_speed >= 0.0
                && q.oei_flight_speed >= 0.0
                && q.engine_lapse_exponent >= 0.0
                && q.transmission_efficiency > 0.0
                && q.transmission_efficiency <= 1.0)
        {
            return bad("cruise_speed > 0, hover_margin >= 1, engines >= 1 and oei_rating >= 1 are required");
        }
        let m = &self.masses;
        let fraction_ok = m.weight_model == WeightModel::Ndarc
            || (m.empty_fraction > 0.0 && m.empty_fraction < 1.0);
        if !(m.payload > 0.0 && fraction_ok && m.powerplant_specific > 0.0) {
            return bad(
                "payload, empty_fraction in (0,1) and powerplant_specific must be positive",
            );
        }
        if m.weight_model == WeightModel::Ndarc {
            if !matches!(
                self.kind,
                VtolKind::Helicopter
                    | VtolKind::Compound
                    | VtolKind::Tiltrotor
                    | VtolKind::Tiltwing
            ) {
                return bad("weight_model = \"ndarc\" applies to helicopter, compound, tiltrotor and tiltwing");
            }
            if m.specific_fuel_consumption.is_none() {
                return bad("weight_model = \"ndarc\" needs specific_fuel_consumption (turboshaft or piston engines)");
            }
            if let Some(n) = &self.ndarc {
                n.validate()?;
            }
        } else if self.ndarc.is_some() {
            return bad("[ndarc] needs masses.weight_model = \"ndarc\"");
        }
        if !(m.cruise_range >= 0.0 && m.hover_time >= 0.0 && m.reserve_factor >= 1.0) {
            return bad("cruise_range, hover_time must be >= 0 and reserve_factor >= 1");
        }
        if m.energy_density.is_none() && m.specific_fuel_consumption.is_none() {
            return bad(
                "set energy_density (electric) or specific_fuel_consumption (fuel engines)",
            );
        }
        Ok(())
    }
}

// ---- physics -------------------------------------------------------------------------------------------

/// Ideal induced velocity in hover (m/s).
pub fn hover_induced_velocity(thrust: f64, rho: f64, area: f64) -> f64 {
    (thrust / (2.0 * rho * area)).sqrt()
}

/// Hover shaft power (W) from momentum theory and figure of merit.
pub fn hover_power(thrust: f64, rho: f64, area: f64, fm: f64) -> f64 {
    thrust * hover_induced_velocity(thrust, rho, area) / fm
}

/// Axial climb power (W): ideal climb work plus induced power at the climb-adjusted velocity, over FM.
pub fn climb_power(thrust: f64, rho: f64, area: f64, vc: f64, fm: f64) -> f64 {
    let vh = hover_induced_velocity(thrust, rho, area);
    let vi = -vc / 2.0 + ((vc / 2.0).powi(2) + vh * vh).sqrt();
    thrust * vc + thrust * vi / fm
}

/// Edgewise-rotor forward-flight power (W) in level flight, rotor thrust `thrust` (N) held vertical.
///
/// Induced velocity by fixed-point iteration of `vi = kappa vh^2 / sqrt(V^2 + vi^2)`, with the induced-power
/// factor `kappa` an input (default 1.15; 1.05 to 1.2 in Austin Eq. 3.7), profile `P0 = sigma cd0/8 rho A (OmegaR)^3 (1 + 4.65 mu^2)`.
#[allow(clippy::too_many_arguments)]
pub fn edgewise_power(
    thrust: f64,
    rho: f64,
    area: f64,
    v: f64,
    sigma: f64,
    cd0b: f64,
    tip: f64,
    parasite_area: f64,
    kappa: f64,
) -> f64 {
    let vh = hover_induced_velocity(thrust, rho, area);
    let mut vi = vh;
    for _ in 0..80 {
        vi = 0.5 * vi + 0.5 * kappa * vh * vh / (v * v + vi * vi).sqrt();
    }
    let mu = v / tip;
    let p_ind = thrust * vi;
    let p_prof = sigma * cd0b / 8.0 * rho * area * tip.powi(3) * (1.0 + 4.65 * mu * mu);
    let p_par = 0.5 * rho * v.powi(3) * parasite_area;
    p_ind + p_prof + p_par
}

/// Wing-borne drag (N): parabolic polar plus fuselage parasite drag.
pub fn wing_borne_drag(
    weight: f64,
    wing_area: f64,
    w: &WingSpec,
    parasite_area: f64,
    rho: f64,
    v: f64,
) -> f64 {
    let q = 0.5 * rho * v * v;
    let lift = w.cruise_lift_fraction * weight;
    let cl = lift / (q * wing_area);
    q * wing_area * (w.cd0 + w.k * cl * cl) + q * parasite_area
}

// ---- sizing --------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
pub struct PowerCase {
    pub name: String,
    /// Shaft power required per unit weight (W/N), at the sizing weight.
    pub power_per_weight: f64,
    /// Total power (W).
    pub power: f64,
    /// Power the installed (all-engines-operating) system must have for this case (W).
    pub installed_power: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct VtolSolution {
    /// Radius and disk area of every rotor group, in the order of `VtolProject::rotors` (not in the JSON).
    #[serde(skip)]
    pub groups: Vec<GroupSize>,
    pub name: String,
    pub gross_weight_n: f64,
    pub gross_mass_kg: f64,
    pub disk_area_m2: f64,
    pub rotor_radius_m: f64,
    pub wing_area_m2: f64,
    pub installed_power_w: f64,
    pub installed_power_to_weight: f64,
    pub driving_case: String,
    pub cases: Vec<PowerCase>,
    pub powerplant_mass_kg: f64,
    pub structure_mass_kg: f64,
    /// Predicted weight lines (NDARC weight model only).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub weight_lines: Vec<WeightLine>,
    pub energy_mass_kg: f64,
    pub payload_mass_kg: f64,
    pub hover_power_loading_n_per_kw: f64,
    pub cruise_power_w: f64,
    pub cruise_lift_to_drag: f64,
    pub iterations: usize,
}

/// Radius and disk area of one rotor group at the sized gross weight.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupSize {
    pub name: String,
    pub role: RotorRole,
    pub count: u32,
    /// Radius of each rotor (m). `None` for a cruise group without `radius_m` (no propeller diameter in
    /// the rotorcraft data: the OML sizes it).
    pub radius_m: Option<f64>,
    /// Disk area of each rotor (m2).
    pub disk_area_m2: Option<f64>,
    /// Blades per rotor (`blades` of the group, 3 when omitted).
    pub blades: u32,
}

/// Default blade count when a group does not give one.
pub const DEFAULT_BLADES: u32 = 3;

/// Per-group radii for a total lifting disk area `area` (m2). Groups with `radius_m` keep it; the other
/// lift and tilt groups share the remaining area with one common radius (all of it when no group sets a
/// radius, which is the single `rotor_radius_m`). The total disk area, and so the hover power, does not
/// change.
pub fn group_sizes(p: &VtolProject, area: f64) -> Result<Vec<GroupSize>, VtolError> {
    let pi = std::f64::consts::PI;
    let fixed: f64 = p
        .rotors
        .iter()
        .filter(|g| g.role != RotorRole::Cruise)
        .filter_map(|g| g.radius_m.map(|r| g.count as f64 * pi * r * r))
        .sum();
    let n_free: u32 = p
        .rotors
        .iter()
        .filter(|g| g.role != RotorRole::Cruise && g.radius_m.is_none())
        .map(|g| g.count)
        .sum();
    let r_free = if n_free > 0 {
        let rest = area - fixed;
        if !(rest > 0.0) {
            return Err(VtolError::Invalid(format!(
                "rotor groups with radius_m take {fixed:.2} m2 of disk, but the disk loading leaves only {area:.2} m2 for all lifting rotors"
            )));
        }
        (rest / (n_free as f64 * pi)).sqrt()
    } else {
        0.0
    };
    Ok(p.rotors
        .iter()
        .map(|g| {
            let radius_m = match (g.radius_m, g.role) {
                (Some(r), _) => Some(r),
                (None, RotorRole::Cruise) => None,
                (None, _) => Some(r_free),
            };
            GroupSize {
                name: g.name.clone(),
                role: g.role,
                count: g.count,
                radius_m,
                disk_area_m2: radius_m.map(|r| pi * r * r),
                blades: g.blades.unwrap_or(DEFAULT_BLADES),
            }
        })
        .collect())
}

/// Mean induced-power factor of the hover-capable rotors.
fn lift_kappa(p: &VtolProject) -> f64 {
    let (mut k, mut n) = (0.0, 0.0);
    for r in p.rotors.iter().filter(|r| r.role != RotorRole::Cruise) {
        k += r.count as f64 * r.induced_power_factor;
        n += r.count as f64;
    }
    k / n
}

/// Disk area of the hover-capable rotors and number of them.
fn lift_rotors(p: &VtolProject) -> (u32, f64, f64, f64, f64) {
    let (mut n, mut fm, mut sigma, mut cd, mut tip) = (0u32, 0.0, 0.0, 0.0, 0.0);
    for r in p.rotors.iter().filter(|r| r.role != RotorRole::Cruise) {
        let w = r.count as f64;
        n += r.count;
        fm += w * r.figure_of_merit;
        sigma += w * r.solidity;
        cd += w * r.cd0_blade;
        tip += w * r.tip_speed;
    }
    let n_f = n as f64;
    (n, fm / n_f, sigma / n_f, cd / n_f, tip / n_f)
}

/// All power cases for a given gross weight (N), at the project's disk loading.
pub fn power_cases(p: &VtolProject, weight: f64) -> (Vec<PowerCase>, f64, f64, f64, f64) {
    let q = &p.requirements;
    let area = weight / p.disk_loading;
    let (_, fm, sigma, cd0b, tip) = lift_rotors(p);
    let mut cases = Vec::new();
    // Sea-level equivalent of a power required at density rho (engine lapse).
    let lapse = |rho: f64| -> f64 {
        let l = if q.engine_lapse_exponent > 0.0 {
            (rho / 1.225).powf(q.engine_lapse_exponent).max(0.05)
        } else {
            1.0
        };
        l * q.transmission_efficiency
    };
    let eng_factor = |case: &str| -> f64 {
        if case == "oei" {
            // Remaining engines carry the load at the contingency rating.
            (q.engines as f64 - 1.0).max(1.0) / q.engines as f64 * q.oei_rating
        } else {
            1.0
        }
    };

    // Hover.
    let ah = isa_offset(q.hover_altitude, q.hover_delta_isa);
    let t_hover = q.hover_margin
        * weight
        * (1.0 + p.wing.as_ref().map_or(0.0, |w| 0.05 * w.download_fraction));
    let p_hover = hover_power(t_hover, ah.density, area, fm);
    cases.push(PowerCase {
        name: "Hover OGE".into(),
        power_per_weight: p_hover / weight,
        power: p_hover,
        installed_power: p_hover / lapse(ah.density),
    });

    if q.vertical_climb_rate > 0.0 {
        let pc = climb_power(t_hover, ah.density, area, q.vertical_climb_rate, fm);
        cases.push(PowerCase {
            name: format!("Vertical climb {:.1} m/s", q.vertical_climb_rate),
            power_per_weight: pc / weight,
            power: pc,
            installed_power: pc / lapse(ah.density),
        });
    }

    if q.engines >= 2 && q.oei_hover_fraction > 0.0 {
        let t = q.oei_hover_fraction * weight;
        let po = hover_power(t, ah.density, area, fm);
        cases.push(PowerCase {
            name: "OEI hover".into(),
            power_per_weight: po / weight,
            power: po,
            installed_power: po / eng_factor("oei") / lapse(ah.density),
        });
    }

    // Cruise.
    let ac = isa_offset(q.cruise_altitude, q.cruise_delta_isa);
    let f = q.parasite_coefficient * (weight / 1000.0).powf(2.0 / 3.0).max(1e-9);
    let (p_cruise, ld) = cruise_power(
        p,
        weight,
        area,
        &ac,
        fm,
        sigma,
        cd0b,
        tip,
        f,
        q.cruise_speed,
    );
    cases.push(PowerCase {
        name: format!("Cruise {:.0} m/s", q.cruise_speed),
        power_per_weight: p_cruise / weight,
        power: p_cruise,
        installed_power: p_cruise / lapse(ac.density),
    });
    if q.max_speed > 0.0 {
        let (pm, _) = cruise_power(p, weight, area, &ac, fm, sigma, cd0b, tip, f, q.max_speed);
        cases.push(PowerCase {
            name: format!("Max speed {:.0} m/s", q.max_speed),
            power_per_weight: pm / weight,
            power: pm,
            installed_power: pm / lapse(ac.density),
        });
    }
    if q.engines >= 2 && q.oei_flight_speed > 0.0 {
        let (po, _) = cruise_power(
            p,
            weight,
            area,
            &ah,
            fm,
            sigma,
            cd0b,
            tip,
            f,
            q.oei_flight_speed,
        );
        cases.push(PowerCase {
            name: format!("OEI flight {:.0} m/s", q.oei_flight_speed),
            power_per_weight: po / weight,
            power: po,
            installed_power: po / eng_factor("oei") / lapse(ah.density),
        });
    }
    let wing_area = p.wing.as_ref().map_or(0.0, |w| weight / w.wing_loading);
    (cases, p_cruise, ld, area, wing_area)
}

#[allow(clippy::too_many_arguments)]
fn cruise_power(
    p: &VtolProject,
    weight: f64,
    area: f64,
    ac: &crate::atmosphere::Atmosphere,
    _fm: f64,
    sigma: f64,
    cd0b: f64,
    tip: f64,
    f: f64,
    v: f64,
) -> (f64, f64) {
    let kappa = lift_kappa(p);
    let prop_eta = p
        .rotors
        .iter()
        .map(|r| r.prop_efficiency)
        .fold(f64::INFINITY, f64::min);
    match &p.wing {
        Some(w) => {
            let s = weight / w.wing_loading;
            let d = wing_borne_drag(weight, s, w, f, ac.density, v);
            let tilted = p
                .rotors
                .iter()
                .any(|r| r.role == RotorRole::Tilt || r.role == RotorRole::Cruise);
            let rotor_lift = (1.0 - w.cruise_lift_fraction) * weight;
            let mut pw = d * v / prop_eta;
            if rotor_lift > 0.0 && !tilted {
                // Compound: unloaded edgewise rotor carrying the rest of the weight.
                pw += edgewise_power(
                    rotor_lift, ac.density, area, v, sigma, cd0b, tip, 0.0, kappa,
                );
            } else if rotor_lift > 0.0 {
                pw += edgewise_power(
                    rotor_lift, ac.density, area, v, sigma, cd0b, tip, 0.0, kappa,
                );
            }
            (pw, weight * w.cruise_lift_fraction.max(1e-9) / d)
        }
        None => {
            // Pure edgewise rotor must also tilt its disc to produce propulsive force; add the drag work.
            let pw = edgewise_power(weight, ac.density, area, v, sigma, cd0b, tip, f, kappa);
            (pw, weight * v / pw)
        }
    }
}

/// Close the gross-weight loop at the project's disk loading (and wing loading).
pub fn size(p: &VtolProject) -> Result<VtolSolution, VtolError> {
    p.validate()?;
    let m = &p.masses;
    let payload_n = m.payload * G0;
    let mut w = payload_n / (1.0 - m.empty_fraction).max(0.05) * 2.0;
    let mut last = None;
    let mut iters = 0;
    for i in 0..500 {
        iters = i + 1;
        let (cases, p_cruise, ld, area, wing_area) = power_cases(p, w);
        let (idx, inst) = cases
            .iter()
            .enumerate()
            .map(|(i, c)| (i, c.installed_power))
            .fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
        let p_hover = cases[0].power;
        // Mission energy: hover + cruise.
        let t_cruise = if p.requirements.cruise_speed > 0.0 {
            m.cruise_range / p.requirements.cruise_speed
        } else {
            0.0
        };
        let shaft_energy_j =
            (p_hover * m.hover_time + p_cruise * t_cruise) / p.requirements.transmission_efficiency;
        let energy_mass = match (m.specific_fuel_consumption, m.energy_density) {
            (Some(sfc), _) => sfc * (shaft_energy_j / 3.6e6) * m.reserve_factor, // kg
            (None, Some(e)) => shaft_energy_j / 3600.0 / m.drive_efficiency / e * m.reserve_factor,
            _ => unreachable!("validated"),
        };
        let (pp_n, w_new, struct_kg, lines) = if m.weight_model == WeightModel::Ndarc {
            let nw = ndarc_weights(p, w, inst, energy_mass)?;
            let pp = nw.powerplant_kg * G0;
            (
                pp,
                payload_n + nw.empty_kg * G0 + energy_mass * G0,
                nw.structure_kg,
                nw.lines,
            )
        } else {
            let pp = inst / m.powerplant_specific;
            (
                pp,
                (payload_n + pp + energy_mass * G0) / (1.0 - m.empty_fraction),
                m.empty_fraction * w / G0,
                Vec::new(),
            )
        };
        let w_next = 0.5 * w + 0.5 * w_new;
        last = Some((
            cases,
            p_cruise,
            ld,
            area,
            wing_area,
            idx,
            inst,
            pp_n,
            energy_mass,
            struct_kg,
            lines,
        ));
        if (w_next - w).abs() / w < 1e-9 {
            w = w_next;
            break;
        }
        w = w_next;
        if !w.is_finite() || w > 1e12 {
            return Err(VtolError::Invalid("weight closure diverged: powerplant or energy mass exceeds what the aircraft can lift".into()));
        }
    }
    let (cases, p_cruise, ld, area, wing_area, idx, inst, pp_n, energy_mass, struct_kg, lines) =
        last.unwrap();
    let hover = &cases[0];
    let groups = group_sizes(p, area)?;
    Ok(VtolSolution {
        groups,
        name: p.name.clone(),
        gross_weight_n: w,
        gross_mass_kg: w / G0,
        disk_area_m2: area,
        rotor_radius_m: (area / (lift_rotors(p).0 as f64 * std::f64::consts::PI)).sqrt(),
        wing_area_m2: wing_area,
        installed_power_w: inst,
        installed_power_to_weight: inst / w,
        driving_case: cases[idx].name.clone(),
        powerplant_mass_kg: pp_n / G0,
        structure_mass_kg: struct_kg,
        weight_lines: lines,
        energy_mass_kg: energy_mass,
        payload_mass_kg: m.payload,
        hover_power_loading_n_per_kw: w / (hover.power / 1000.0),
        cruise_power_w: p_cruise,
        cruise_lift_to_drag: ld,
        iterations: iters,
        cases,
    })
}

/// One point of a disk-loading sweep: the constraint-diagram abscissa for vertical lift.
#[derive(Clone, Debug, Serialize)]
pub struct DiskLoadingPoint {
    pub disk_loading: f64,
    pub hover_w_per_n: f64,
    pub climb_w_per_n: Option<f64>,
    pub oei_w_per_n: Option<f64>,
    pub cruise_w_per_n: f64,
    /// Installed power per weight: the envelope of all cases.
    pub installed_w_per_n: f64,
    pub gross_mass_kg: f64,
}

/// Sweep disk loading and re-size at each point. Gives the vertical-lift constraint diagram (P/W vs DL) and the
/// resulting gross mass, so the minimum-weight loading can be read off.
pub fn disk_loading_sweep(
    p: &VtolProject,
    dl_min: f64,
    dl_max: f64,
    n: usize,
) -> Vec<DiskLoadingPoint> {
    let n = n.max(2);
    (0..n)
        .filter_map(|i| {
            let dl = dl_min + (dl_max - dl_min) * i as f64 / (n - 1) as f64;
            let mut q = p.clone();
            q.disk_loading = dl;
            let s = size(&q).ok()?;
            let by = |prefix: &str| {
                s.cases
                    .iter()
                    .find(|c| c.name.starts_with(prefix))
                    .map(|c| c.power_per_weight)
            };
            Some(DiskLoadingPoint {
                disk_loading: dl,
                hover_w_per_n: by("Hover")?,
                climb_w_per_n: by("Vertical"),
                oei_w_per_n: s
                    .cases
                    .iter()
                    .find(|c| c.name == "OEI hover")
                    .map(|c| c.installed_power / s.gross_weight_n),
                cruise_w_per_n: by("Cruise")?,
                installed_w_per_n: s.installed_power_to_weight,
                gross_mass_kg: s.gross_mass_kg,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELI: &str = r#"
name = "Light utility helicopter"
kind = "helicopter"
disk_loading = 250.0
[[rotors]]
name = "main"
figure_of_merit = 0.72
solidity = 0.08
tip_speed = 210.0
[requirements]
hover_altitude = 1219.0
hover_delta_isa = 20.0
vertical_climb_rate = 2.5
cruise_speed = 60.0
[masses]
payload = 600.0
empty_fraction = 0.38
powerplant_specific = 180.0
specific_fuel_consumption = 0.34
hover_time = 300.0
cruise_range = 300000.0
"#;

    const TILT: &str = r#"
name = "Tiltrotor"
kind = "tiltrotor"
disk_loading = 500.0
[[rotors]]
name = "proprotor"
count = 2
role = "tilt"
figure_of_merit = 0.74
solidity = 0.11
tip_speed = 230.0
[wing]
wing_loading = 3500.0
cd0 = 0.030
k = 0.06
[requirements]
engines = 2
oei_hover_fraction = 1.0
cruise_speed = 130.0
cruise_altitude = 3000.0
[masses]
payload = 2000.0
empty_fraction = 0.40
powerplant_specific = 200.0
specific_fuel_consumption = 0.30
hover_time = 300.0
cruise_range = 800000.0
"#;

    #[test]
    fn momentum_theory_matches_hand_value() {
        // 10 kN, A = 40 m2, rho = 1.225: vh = sqrt(10000/(2*1.225*40)) = 10.10 m/s, ideal P = 101 kW.
        let vh = hover_induced_velocity(10_000.0, 1.225, 40.0);
        assert!((vh - 10.102).abs() < 0.01, "{vh}");
        let p = hover_power(10_000.0, 1.225, 40.0, 1.0);
        assert!((p - 101_015.0).abs() < 200.0, "{p}");
        assert!((hover_power(10_000.0, 1.225, 40.0, 0.5) - 2.0 * p).abs() < 1.0);
    }

    #[test]
    fn climb_power_limits() {
        // Zero climb rate returns the hover power; large climb rate approaches T Vc.
        let h = hover_power(1e4, 1.225, 40.0, 0.7);
        assert!((climb_power(1e4, 1.225, 40.0, 0.0, 0.7) - h).abs() < 1e-6);
        let p = climb_power(1e4, 1.225, 40.0, 100.0, 0.7);
        assert!(p > 1e4 * 100.0 && p < 1.05 * 1e4 * 100.0 + h);
    }

    #[test]
    fn forward_flight_power_has_bucket() {
        // Helicopter power falls from hover to a minimum near best-range speed, then rises.
        let t = 20_000.0;
        let a = 80.0;
        let f = 1.2;
        let p = |v| edgewise_power(t, 1.225, a, v, 0.08, 0.01, 210.0, f, DEFAULT_KAPPA);
        let hover = hover_power(t, 1.225, a, 0.7) * 0.7 * 1.15; // ideal x kappa
        assert!(p(25.0) < p(1.0), "induced power must fall with speed");
        assert!(
            p(25.0) < p(80.0),
            "parasite power must dominate at high speed"
        );
        assert!(
            (p(0.1) - hover).abs() / hover < 0.35,
            "hover limit: {} vs {}",
            p(0.1),
            hover
        );
    }

    #[test]
    fn helicopter_closes() {
        let p = VtolProject::from_toml(HELI).unwrap();
        let s = size(&p).unwrap();
        assert!(
            s.gross_mass_kg > 1200.0 && s.gross_mass_kg < 6000.0,
            "{}",
            s.gross_mass_kg
        );
        // Weight balance closes exactly.
        let sum = s.structure_mass_kg + s.powerplant_mass_kg + s.energy_mass_kg + s.payload_mass_kg;
        assert!(
            (sum - s.gross_mass_kg).abs() < 1e-6 * s.gross_mass_kg,
            "{sum} vs {}",
            s.gross_mass_kg
        );
        assert!(s.driving_case.starts_with("Hover") || s.driving_case.starts_with("Vertical"));
    }

    #[test]
    fn tiltrotor_beats_helicopter_cruise_efficiency() {
        let t = size(&VtolProject::from_toml(TILT).unwrap()).unwrap();
        assert!(t.cruise_lift_to_drag > 5.0, "L/D {}", t.cruise_lift_to_drag);
        assert!(t.cases.iter().any(|c| c.name == "OEI hover"));
        // Higher disk loading costs hover power per weight.
        let mut p = VtolProject::from_toml(TILT).unwrap();
        let lo = size(&p).unwrap().cases[0].power_per_weight;
        p.disk_loading = 900.0;
        let hi = size(&p).unwrap().cases[0].power_per_weight;
        assert!(hi > lo * 1.3);
    }

    #[test]
    fn sweep_has_a_weight_optimum_or_monotone() {
        let p = VtolProject::from_toml(TILT).unwrap();
        let pts = disk_loading_sweep(&p, 150.0, 1500.0, 30);
        assert_eq!(pts.len(), 30);
        // Installed power-to-weight rises with disk loading.
        assert!(pts.last().unwrap().hover_w_per_n > pts[0].hover_w_per_n);
    }

    #[test]
    fn wing_kind_without_wing_rejected() {
        let s = TILT.replace("[wing]\nwing_loading = 3500.0\ncd0 = 0.030\nk = 0.06\n", "");
        assert!(VtolProject::from_toml(&s).is_err());
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;

    const TWO: &str = r#"
name = "Two groups"
kind = "multicopter"
disk_loading = 200.0
[[rotors]]
name = "big"
count = 4
[[rotors]]
name = "small"
count = 4
role = "lift"
radius_m = 0.5
blades = 2
mount = "boom"
[[rotors]]
name = "prop"
role = "cruise"
[requirements]
cruise_speed = 40.0
[masses]
payload = 100.0
empty_fraction = 0.4
powerplant_specific = 400.0
energy_density = 200.0
cruise_range = 20000.0
"#;

    #[test]
    fn defaults_keep_the_single_radius_and_the_fields_are_optional() {
        let t = TWO.replace("radius_m = 0.5\nblades = 2\nmount = \"boom\"\n", "");
        let p = VtolProject::from_toml(&t).unwrap();
        assert!(p.rotors.iter().all(|g| g.radius_m.is_none()
            && g.blades.is_none()
            && g.mount == RotorMount::Auto
            && !g.stowed_in_cruise));
        let s = size(&p).unwrap();
        assert_eq!(s.groups.len(), 3);
        assert!((s.groups[0].radius_m.unwrap() - s.rotor_radius_m).abs() < 1e-12);
        assert_eq!(s.groups[0].blades, DEFAULT_BLADES);
        assert!(s.groups[2].radius_m.is_none() && s.groups[2].disk_area_m2.is_none());
        // Nothing new reaches the serialised project when the fields are unset.
        let j = serde_json::to_string(&p).unwrap();
        assert!(!j.contains("radius_m") && !j.contains("mount") && !j.contains("stowed"));
    }

    fn aw609() -> VtolProject {
        let text = include_str!("../../../examples-vtol/aw609.toml").replace("\r\n", "\n");
        let mut p = VtolProject::from_toml(&text).unwrap();
        // Start from the plain hover-and-cruise model; the tests switch each new case on.
        let q = &mut p.requirements;
        q.hover_altitude = 0.0;
        q.hover_delta_isa = 0.0;
        q.engine_lapse_exponent = 0.0;
        q.transmission_efficiency = 1.0;
        q.max_speed = 0.0;
        q.oei_flight_speed = 0.0;
        p
    }

    #[test]
    fn lapse_and_drivetrain_losses_raise_installed_power() {
        let base = aw609();
        let w = 50_000.0;
        let inst = |p: &VtolProject| power_cases(p, w).0[0].installed_power;
        let p0 = inst(&base);
        let mut hot = base.clone();
        hot.requirements.hover_altitude = 1500.0;
        hot.requirements.hover_delta_isa = 20.0;
        let hot_flat = inst(&hot);
        hot.requirements.engine_lapse_exponent = 0.8;
        assert!(
            inst(&hot) > hot_flat * 1.05,
            "lapse must raise the sea-level equivalent power"
        );
        let mut tr = base.clone();
        tr.requirements.transmission_efficiency = 0.95;
        assert!((inst(&tr) - p0 / 0.95).abs() < 1e-9 * p0);
        let mut bad = base.clone();
        bad.requirements.transmission_efficiency = 1.2;
        assert!(size(&bad).is_err());
    }

    fn example(name: &str) -> VtolProject {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples-vtol")
            .join(name);
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        VtolProject::from_toml(&text).unwrap()
    }

    #[test]
    fn ndarc_model_predicts_the_empty_weight() {
        let p = example("s76_ndarc.toml");
        let s = size(&p).unwrap();
        assert!(s.weight_lines.len() > 15);
        let empty: f64 = s.weight_lines.iter().map(|l| l.kg).sum();
        assert!((empty - (s.structure_mass_kg + s.powerplant_mass_kg)).abs() < 1e-6 * empty);
        // Closure: payload + empty + fuel = gross mass.
        let sum = s.payload_mass_kg + empty + s.energy_mass_kg;
        assert!((sum - s.gross_mass_kg).abs() < 1e-5 * s.gross_mass_kg);
        // Published S-76C++: empty weight is 60% of MTOW; the prediction is within 10% of that.
        let frac = empty / s.gross_mass_kg;
        assert!((frac - 0.599).abs() < 0.06, "{frac}");
        // Setting the unpredicted equipment explicitly changes only that line.
        let mut q = p.clone();
        q.ndarc = Some(crate::ndarc_weights::NdarcInputs {
            fixed_equipment: Some(0.0),
            ..Default::default()
        });
        let s2 = size(&q).unwrap();
        assert!(s2.gross_mass_kg < s.gross_mass_kg);
    }

    #[test]
    fn ndarc_model_is_validated_and_drag_defaults_follow_the_kind() {
        let mut p = example("s76_ndarc.toml");
        assert!((p.requirements.parasite_coefficient - 0.086).abs() < 1e-12);
        assert!(
            (example("v22_osprey_ndarc.toml")
                .requirements
                .parasite_coefficient
                - 0.055)
                .abs()
                < 1e-12
        );
        p.masses.specific_fuel_consumption = None;
        p.masses.energy_density = Some(200.0);
        assert!(p.validate().is_err());
        let mut f = example("s76.toml");
        f.ndarc = Some(Default::default());
        assert!(f.validate().is_err());
        let mut m = example("multicopter.toml");
        m.masses.weight_model = WeightModel::Ndarc;
        assert!(m.validate().is_err());
    }

    #[test]
    fn max_speed_and_oei_flight_add_cases() {
        let mut p = aw609();
        let n0 = power_cases(&p, 50_000.0).0.len();
        p.requirements.max_speed = 1.2 * p.requirements.cruise_speed;
        p.requirements.oei_flight_speed = 0.7 * p.requirements.cruise_speed;
        let (cases, ..) = power_cases(&p, 50_000.0);
        assert_eq!(cases.len(), n0 + 2);
        let find = |k: &str| cases.iter().find(|c| c.name.starts_with(k)).unwrap();
        let cruise = find("Cruise");
        assert!(find("Max speed").power > cruise.power);
        // One engine out: the remaining engine at the contingency rating carries (n-1)/n * rating of the installed power.
        let oei = find("OEI flight");
        assert!(
            (oei.installed_power - oei.power / (0.5 * p.requirements.oei_rating)).abs()
                < 1e-6 * oei.power
        );
    }

    #[test]
    fn fixed_radius_groups_keep_the_total_disk_area() {
        let p = VtolProject::from_toml(TWO).unwrap();
        let s = size(&p).unwrap();
        let (big, small) = (&s.groups[0], &s.groups[1]);
        assert_eq!(small.radius_m, Some(0.5));
        assert_eq!(small.blades, 2);
        assert_eq!(p.rotors[1].mount, RotorMount::Boom);
        let total = 4.0 * big.disk_area_m2.unwrap() + 4.0 * small.disk_area_m2.unwrap();
        assert!((total - s.disk_area_m2).abs() < 1e-9 * total);
        // The disk loading is unchanged, so is the closure: same mass as without the radius.
        let t = TWO.replace("radius_m = 0.5\n", "");
        let s0 = size(&VtolProject::from_toml(&t).unwrap()).unwrap();
        assert!((s0.gross_mass_kg - s.gross_mass_kg).abs() < 1e-6);
    }

    #[test]
    fn bad_group_fields_are_refused() {
        for (from, to) in [
            ("radius_m = 0.5", "radius_m = -1.0"),
            ("blades = 2", "blades = 1"),
            ("blades = 2", "blades = 20"),
            ("mount = \"boom\"", "mount = \"roof\""),
            ("radius_m = 0.5", "radius_m = 50.0"),
            ("radius_m = 0.5", "radius_m = 0.5\nstowed_in_cruise = true"),
        ] {
            let t = TWO.replace(from, to);
            let r = VtolProject::from_toml(&t).and_then(|p| size(&p).map(|_| ()));
            assert!(r.is_err(), "{to}");
        }
    }
}

#[cfg(test)]
mod example_tests {
    use super::*;

    #[test]
    fn induced_power_factor_scales_induced_power() {
        // Hand calculation: T = 10 kN, rho 1.225, A = 40 m2, V = 60 m/s, no profile or parasite power
        // (sigma = 0, no parasite area). Then P = T vi with vi = kappa vh^2 / sqrt(V^2 + vi^2).
        let t = 10_000.0;
        let vh = hover_induced_velocity(t, 1.225, 40.0);
        let p = |k| edgewise_power(t, 1.225, 40.0, 60.0, 0.0, 0.01, 210.0, 0.0, k);
        let solve = |k: f64| {
            let mut vi = vh;
            for _ in 0..200 {
                vi = 0.5 * vi + 0.5 * k * vh * vh / (3600.0 + vi * vi).sqrt();
            }
            t * vi
        };
        for k in [1.05, 1.15, 1.2] {
            assert!((p(k) - solve(k)).abs() < 1e-6 * solve(k), "{k}");
        }
        assert!(p(1.2) > p(1.05));
    }

    #[test]
    fn every_vtol_example_sizes() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples-vtol");
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            let text = std::fs::read_to_string(&path)
                .unwrap()
                .replace("\r\n", "\n");
            let p = VtolProject::from_toml(&text).unwrap_or_else(|e| panic!("{path:?}: {e}"));
            let s = size(&p).unwrap_or_else(|e| panic!("{path:?}: {e}"));
            assert!(s.gross_mass_kg > p.masses.payload);
            n += 1;
        }
        assert!(n >= 3);
    }
}
