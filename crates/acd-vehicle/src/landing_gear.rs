//! Landing gear layout checks: static load split over the CG range, tip-over and tip-back
//! angles, tail and wingtip ground clearance, statistical tire sizing and a first flotation look.
//!
//! Report-only, like [`crate::balance`]: it never changes the sizing. It takes the sized takeoff
//! mass and the most forward and most aft CG of `[balance]` (or explicit stations) and checks the
//! gear stations given in `[landing_gear]`. Every station is measured along the fuselage from the
//! same datum as `[balance]`.
//!
//! Method
//! * Static loads (Raymer 6th ed. Sec. 11.3, Fig. 11.6, Eqs. 11.1 to 11.4). Tricycle, wheel base
//!   `B`, `Na` and `Nf` the distances from the nose gear to the aft and forward CG, `Ma` and
//!   `Mf` from the CG to the main gear: maximum main load `W Na/B` (11.1), maximum nose load
//!   `W Mf/B` (11.2), minimum nose load `W Ma/B` (11.3) and the added nose load under 10 ft/s2
//!   braking `10 H W/(g B)` (11.4), with `H` the CG height. `Ma/B` above 0.05 and `Mf/B` below
//!   0.20 (0.08 and 0.15 preferred). 7 % is added to wheel loads under FAR 25 and 25 % is
//!   common for growth (both opt-in).
//! * Tire size (Raymer Table 11.1): diameter and width `A Ww^B` in inches with `Ww` the load on
//!   one main wheel in lb, per aircraft class; +30 % for rough unpaved fields; nose tires 60 to
//!   100 % of the main tires. Final selection comes from a manufacturer catalog; a tire given
//!   in the input is checked against the design load.
//! * Longitudinal tip-back, tricycle: the angle from the main gear to the most aft CG,
//!   `atan((x_main - x_cg_aft) / H)`, must be at least 15 deg and at least the tail strike
//!   angle (Roskam Part II Fig. 9.1a; Part IV Fig. 2.48a; Raymer Sec. 11.3: larger than the
//!   tipback angle or 15 deg). Above 25 deg the nose is hard to lift (Raymer).
//! * Tail clearance, tricycle: the strike angle `atan(h_tail / (x_tail - x_main))` about the main
//!   wheel must exceed the rotation or landing attitude, 10 to 15 deg (Raymer Sec. 11.3, Roskam
//!   Part II Fig. 9.1b `theta > theta_LOF ~ 15 deg`).
//! * Longitudinal, taildragger: the CG lies 16 to 25 deg behind the vertical through the main
//!   gear (Raymer Fig. 11.4; Roskam Part IV Fig. 2.48c, about 15 deg usual).
//! * Lateral tip-over: the angle `psi` seen from the rear between the vertical and the line from
//!   the CG to the ground line joining the nose (tail) wheel and the main wheel; `tan psi = H/d`
//!   with `d = (x_cg - x_nose) (track/2) / sqrt(B^2 + (track/2)^2)` at the most forward CG
//!   (tricycle) or the mirrored expression at the most aft CG (taildragger, Roskam Fig. 9.1a
//!   note). Limits: 55 deg hard surface, 50 deg rough field (Roskam Part IV Fig. 2.48a), 63 deg
//!   largest land-based value (Raymer Sec. 11.3).
//! * Lateral clearance: wingtip height over the half-span outboard of the main wheel gives the
//!   roll angle at which the tip touches, which must exceed 5 deg (Roskam Part II Fig. 9.1b).
//! * Flotation first look: when the main tire pressure and surface are given the pressure is
//!   compared with the maximum allowable for that surface (Roskam Part IV Table 2.3). That table
//!   does not apply above 10,000 lb per strut. The ACN/PCN (or LCN) method needs the ESWL charts
//!   of Roskam Part IV Fig. 2.12, which are not legible in the text, so it is a follow-up.
//!
//! Limitations: bicycle and tandem gear, nose-gear steering and shimmy, shock-absorber energy
//! sizing, propeller ground clearance, dynamic loads other than braking, and ACN/PCN are not
//! modelled. Every default noted PLACEHOLDER is an assumption to edit.

use crate::stability::{Check, Status};
use crate::units::Length;
use serde::{Deserialize, Serialize};

const G_FPS2: f64 = 32.174;
const KG_PER_LB: f64 = 0.453_592_37;
const M_PER_IN: f64 = 0.0254;
const PSI_PER_KPA: f64 = 0.145_037_74;
/// Roskam Part IV Table 2.3 does not apply above this load per strut.
const TABLE_2_3_MAX_STRUT_LB: f64 = 10_000.0;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GearConfig {
    #[default]
    Tricycle,
    Taildragger,
}

/// Aircraft class for the statistical tire sizing (Raymer Table 11.1).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TireClass {
    #[default]
    GeneralAviation,
    BusinessTwin,
    Transport,
    Fighter,
}

impl TireClass {
    /// (A, B) for diameter and width in inches with the load on one wheel in lb.
    fn coeffs(self) -> ((f64, f64), (f64, f64)) {
        match self {
            TireClass::GeneralAviation => ((1.51, 0.349), (0.7150, 0.312)),
            TireClass::BusinessTwin => ((2.69, 0.251), (1.170, 0.216)),
            TireClass::Transport => ((1.63, 0.315), (0.1043, 0.480)),
            TireClass::Fighter => ((1.59, 0.302), (0.0980, 0.467)),
        }
    }
}

/// Surface for the flotation check, Roskam Part IV Table 2.3 (allowable tire pressure, psi).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    SoftSand,
    WetGrass,
    HardSand,
    HardGrass,
    SmallTarmacPoor,
    SmallTarmacGood,
    LargeConcrete,
}

impl Surface {
    fn psi_range(self) -> (f64, f64) {
        match self {
            Surface::SoftSand => (25.0, 35.0),
            Surface::WetGrass => (30.0, 45.0),
            Surface::HardSand => (40.0, 60.0),
            Surface::HardGrass => (45.0, 60.0),
            Surface::SmallTarmacPoor => (50.0, 70.0),
            Surface::SmallTarmacGood => (70.0, 90.0),
            Surface::LargeConcrete => (120.0, 200.0),
        }
    }
    fn label(self) -> &'static str {
        match self {
            Surface::SoftSand => "soft loose desert sand",
            Surface::WetGrass => "wet boggy grass",
            Surface::HardSand => "hard desert sand",
            Surface::HardGrass => "hard grass",
            Surface::SmallTarmacPoor => "small tarmac runway, poor foundation",
            Surface::SmallTarmacGood => "small tarmac runway, good foundation",
            Surface::LargeConcrete => "large well-maintained concrete runway",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct LandingGearInputs {
    pub config: GearConfig,
    /// Main gear station (axle ground contact), same datum as `[balance]`.
    pub main_station: Option<Length>,
    /// Nose gear station (tricycle).
    pub nose_station: Option<Length>,
    /// Tail wheel station (taildragger).
    pub tail_station: Option<Length>,
    /// Lateral distance between the left and right main wheels.
    pub track: Option<Length>,
    /// Static height of the CG above the ground (tires and struts at static deflection).
    pub cg_height: Option<Length>,
    /// Most forward and most aft CG station; omitted: taken from `[balance]`.
    pub cg_forward_station: Option<Length>,
    pub cg_aft_station: Option<Length>,
    /// Wheels on each of the two main struts.
    pub main_wheels_per_strut: u32,
    /// Wheels on the nose (or tail) strut.
    pub nose_wheels: u32,
    pub tire_class: TireClass,
    /// Rough unpaved field: tires +30 % (Raymer) and the 50 deg overturn limit.
    pub rough_field: bool,
    /// Add the 7 % FAR 25 wheel-load margin (Raymer Sec. 11.3).
    pub far25_margin: bool,
    /// Growth margin on wheel loads; Raymer: 0.25 is common. PLACEHOLDER 0.
    pub growth_margin: f64,
    /// Rotation or landing attitude the tail must clear (deg). Raymer 10 to 15; Roskam about
    /// 15. PLACEHOLDER.
    pub rotation_angle_deg: f64,
    /// Lowest tail point (tricycle): station and height above the ground at static deflection.
    pub tail_strike_station: Option<Length>,
    pub tail_strike_height: Option<Length>,
    /// Wingtip height above the ground at static deflection and the wing span; the span
    /// defaults to the `[stability]` span.
    pub wingtip_height: Option<Length>,
    pub wing_span: Option<Length>,
    /// Main strut stroke; with it the tail strike angle is also checked at full compression.
    pub strut_stroke: Option<Length>,
    /// Selected main tire (optional): outside diameter and width, rated load (kg) and inflation
    /// pressure (kPa). The rating is compared with the design wheel load.
    pub main_tire_diameter: Option<Length>,
    pub main_tire_width: Option<Length>,
    pub main_tire_rated_load_kg: f64,
    pub main_tire_pressure_kpa: f64,
    /// Surface for the flotation first look.
    pub surface: Option<Surface>,
}

impl Default for LandingGearInputs {
    fn default() -> Self {
        LandingGearInputs {
            config: GearConfig::Tricycle,
            main_station: None,
            nose_station: None,
            tail_station: None,
            track: None,
            cg_height: None,
            cg_forward_station: None,
            cg_aft_station: None,
            main_wheels_per_strut: 1,
            nose_wheels: 1,
            tire_class: TireClass::GeneralAviation,
            rough_field: false,
            far25_margin: false,
            growth_margin: 0.0,
            rotation_angle_deg: 15.0,
            tail_strike_station: None,
            tail_strike_height: None,
            wingtip_height: None,
            wing_span: None,
            strut_stroke: None,
            main_tire_diameter: None,
            main_tire_width: None,
            main_tire_rated_load_kg: 0.0,
            main_tire_pressure_kpa: 0.0,
            surface: None,
        }
    }
}

fn pos(v: Option<Length>) -> Option<f64> {
    v.map(|q| q.0)
}

impl LandingGearInputs {
    pub fn check(&self) -> Result<(), String> {
        let bad = |m: &str| Err(format!("[landing_gear] {m}"));
        let need = |v: Option<Length>, n: &str| match v {
            Some(q) if q.0.is_finite() => Ok(q.0),
            _ => Err(format!("[landing_gear] {n} is required")),
        };
        let xm = need(self.main_station, "main_station")?;
        let (front_name, front) = match self.config {
            GearConfig::Tricycle => ("nose_station", self.nose_station),
            GearConfig::Taildragger => ("tail_station", self.tail_station),
        };
        let xf = need(front, front_name)?;
        let track = need(self.track, "track")?;
        let h = need(self.cg_height, "cg_height")?;
        if track <= 0.0 || h <= 0.0 {
            return bad("track and cg_height must be positive");
        }
        match self.config {
            GearConfig::Tricycle if xm <= xf => {
                return bad("main_station must be aft of nose_station (stations grow aft)")
            }
            GearConfig::Taildragger if xf <= xm => {
                return bad("tail_station must be aft of main_station (stations grow aft)")
            }
            _ => {}
        }
        if self.cg_forward_station.is_some() != self.cg_aft_station.is_some() {
            return bad("give both cg_forward_station and cg_aft_station, or neither");
        }
        if let (Some(f), Some(a)) = (self.cg_forward_station, self.cg_aft_station) {
            if !(f.0.is_finite() && a.0.is_finite()) || f.0 > a.0 {
                return bad("cg_forward_station must not be aft of cg_aft_station");
            }
        }
        if self.main_wheels_per_strut == 0 || self.nose_wheels == 0 {
            return bad("wheel counts must be at least 1");
        }
        if !(0.0..=1.0).contains(&self.growth_margin) {
            return bad("growth_margin must be in [0, 1]");
        }
        if !(0.0..60.0).contains(&self.rotation_angle_deg) {
            return bad("rotation_angle_deg must be in [0, 60)");
        }
        if self.tail_strike_station.is_some() != self.tail_strike_height.is_some() {
            return bad("give both tail_strike_station and tail_strike_height, or neither");
        }
        for (n, v) in [
            ("tail_strike_height", pos(self.tail_strike_height)),
            ("wingtip_height", pos(self.wingtip_height)),
            ("wing_span", pos(self.wing_span)),
            ("strut_stroke", pos(self.strut_stroke)),
            ("main_tire_diameter", pos(self.main_tire_diameter)),
            ("main_tire_width", pos(self.main_tire_width)),
        ] {
            if v.is_some_and(|x| !(x.is_finite() && x > 0.0)) {
                return bad(&format!("{n} must be positive"));
            }
        }
        if self.main_tire_rated_load_kg < 0.0 || self.main_tire_pressure_kpa < 0.0 {
            return bad("tire rated load and pressure must not be negative");
        }
        if self.surface.is_some() && self.main_tire_pressure_kpa <= 0.0 {
            return bad("surface needs main_tire_pressure_kpa");
        }
        Ok(())
    }
}

/// Static load split at one CG.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct GearLoad {
    pub name: String,
    pub cg_station: f64,
    /// Share of the weight on the nose (tricycle) or tail (taildragger) gear.
    pub front_fraction: f64,
    /// Share on the two main struts together.
    pub main_fraction: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TireSize {
    pub load_per_wheel_kg: f64,
    pub diameter_m: f64,
    pub width_m: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct LandingGearReport {
    pub config: GearConfig,
    pub weight_kg: f64,
    pub wheel_base: f64,
    pub track: f64,
    pub cg_forward_station: f64,
    pub cg_aft_station: f64,
    pub cg_source: String,
    /// Load split at the most forward and most aft CG.
    pub loads: Vec<GearLoad>,
    /// Maximum static load on one main wheel, kg, and the design load with margins.
    pub main_wheel_load_kg: f64,
    pub main_wheel_design_kg: f64,
    /// Maximum static plus braking load on one nose wheel, tricycle, kg, and the design load.
    pub nose_wheel_load_kg: Option<f64>,
    pub nose_wheel_design_kg: Option<f64>,
    /// Added nose load under 10 ft/s2 braking (Raymer Eq. 11.4), kg, per wheel.
    pub braking_nose_load_kg: Option<f64>,
    pub main_tire: TireSize,
    /// 60 % and 100 % of the main tire, nose (tricycle) or a quarter to a third (taildragger).
    pub front_tire_min: TireSize,
    pub front_tire_max: TireSize,
    /// Angles in degrees.
    pub tipback_deg: Option<f64>,
    pub tail_strike_deg: Option<f64>,
    pub tail_strike_compressed_deg: Option<f64>,
    pub overturn_deg: f64,
    pub wingtip_clearance_deg: Option<f64>,
    pub checks: Vec<Check>,
    pub notes: Vec<String>,
}

impl LandingGearReport {
    /// (label, value text) rows for tables in every report format.
    pub fn rows(&self) -> Vec<(String, String)> {
        let pc = |x: f64| format!("{:.1} %", 100.0 * x);
        let front = match self.config {
            GearConfig::Tricycle => "Nose gear",
            GearConfig::Taildragger => "Tail wheel",
        };
        let mut v = vec![
            (
                "Configuration".into(),
                format!(
                    "{:?}, wheel base {:.2} m, track {:.2} m",
                    self.config, self.wheel_base, self.track
                ),
            ),
            (
                "CG range used".into(),
                format!(
                    "station {:.2} to {:.2} m ({})",
                    self.cg_forward_station, self.cg_aft_station, self.cg_source
                ),
            ),
        ];
        for l in &self.loads {
            v.push((
                format!("{front} load, {}", l.name),
                format!(
                    "{} of weight ({} on the mains)",
                    pc(l.front_fraction),
                    pc(l.main_fraction)
                ),
            ));
        }
        v.push((
            "Main wheel load (static / design)".into(),
            format!(
                "{:.0} / {:.0} kg",
                self.main_wheel_load_kg, self.main_wheel_design_kg
            ),
        ));
        if let (Some(n), Some(d)) = (self.nose_wheel_load_kg, self.nose_wheel_design_kg) {
            v.push((
                "Nose wheel load (static + braking / design)".into(),
                format!("{n:.0} / {d:.0} kg"),
            ));
        }
        let deg = |x: Option<f64>| match x {
            Some(a) => format!("{a:.1} deg"),
            None => "n/a".into(),
        };
        if self.config == GearConfig::Tricycle {
            v.push(("Tip-back angle".into(), deg(self.tipback_deg)));
            v.push(("Tail strike angle".into(), deg(self.tail_strike_deg)));
        } else {
            v.push((
                "CG behind main gear (most forward)".into(),
                deg(self.tipback_deg),
            ));
        }
        v.push((
            "Lateral overturn angle".into(),
            format!("{:.1} deg", self.overturn_deg),
        ));
        v.push((
            "Wingtip clearance (roll) angle".into(),
            deg(self.wingtip_clearance_deg),
        ));
        v.push((
            "Main tire (statistical)".into(),
            format!(
                "{:.0} mm diameter x {:.0} mm wide at {:.0} kg per wheel",
                1000.0 * self.main_tire.diameter_m,
                1000.0 * self.main_tire.width_m,
                self.main_tire.load_per_wheel_kg
            ),
        ));
        v.push((
            format!("{front} tire (60 to 100 % of main)"),
            format!(
                "{:.0} to {:.0} mm diameter",
                1000.0 * self.front_tire_min.diameter_m,
                1000.0 * self.front_tire_max.diameter_m
            ),
        ));
        v
    }
}

/// What `analyse` needs from the sized design and, when present, the balance and stability.
pub struct LandingGearContext {
    /// Sized takeoff mass, kg.
    pub weight_kg: f64,
    /// Most forward and most aft CG station of the `[balance]` envelope.
    pub balance_cg: Option<(f64, f64)>,
    /// Wing span from `[stability]`, m.
    pub span: Option<f64>,
}

fn tire(class: TireClass, wheel_lb: f64, rough: bool) -> TireSize {
    let ((ad, bd), (aw, bw)) = class.coeffs();
    let k = if rough { 1.3 } else { 1.0 };
    TireSize {
        load_per_wheel_kg: wheel_lb * KG_PER_LB,
        diameter_m: k * ad * wheel_lb.powf(bd) * M_PER_IN,
        width_m: k * aw * wheel_lb.powf(bw) * M_PER_IN,
    }
}

fn scaled(t: &TireSize, k: f64) -> TireSize {
    TireSize {
        load_per_wheel_kg: t.load_per_wheel_kg,
        diameter_m: k * t.diameter_m,
        width_m: k * t.width_m,
    }
}

fn chk(name: &str, v: f64, lo: Option<f64>, hi: Option<f64>, status: Status, note: &str) -> Check {
    Check {
        name: name.into(),
        value: v,
        lo,
        hi,
        status,
        note: note.into(),
    }
}

/// Fail outside `[fail_lo, fail_hi]`, warn outside `[warn_lo, warn_hi]`.
fn graded(v: f64, fail: (Option<f64>, Option<f64>), warn: (Option<f64>, Option<f64>)) -> Status {
    if fail.0.is_some_and(|l| v < l) || fail.1.is_some_and(|h| v > h) {
        Status::Fail
    } else if warn.0.is_some_and(|l| v < l) || warn.1.is_some_and(|h| v > h) {
        Status::Warn
    } else {
        Status::Ok
    }
}

pub fn analyse(
    inp: &LandingGearInputs,
    ctx: &LandingGearContext,
) -> Result<LandingGearReport, String> {
    inp.check()?;
    if ctx.weight_kg <= 0.0 || !ctx.weight_kg.is_finite() {
        return Err("[landing_gear] needs a positive sized takeoff mass".into());
    }
    let (xf_cg, xa_cg, cg_source) = match (inp.cg_forward_station, inp.cg_aft_station) {
        (Some(f), Some(a)) => (f.0, a.0, "cg_forward_station and cg_aft_station".to_string()),
        _ => match ctx.balance_cg {
            Some((f, a)) => (f, a, "most forward and most aft CG of [balance]".to_string()),
            None => {
                return Err("[landing_gear] needs [balance] or both cg_forward_station and cg_aft_station for the CG range".into())
            }
        },
    };
    // `check` guarantees these are present.
    let xm = pos(inp.main_station).unwrap_or(0.0);
    let track = pos(inp.track).unwrap_or(0.0);
    let h = pos(inp.cg_height).unwrap_or(0.0);
    let tri = inp.config == GearConfig::Tricycle;
    let xo = pos(if tri {
        inp.nose_station
    } else {
        inp.tail_station
    })
    .unwrap_or(0.0);
    let base = (xm - xo).abs();
    let w = ctx.weight_kg;
    let n_main = 2.0 * inp.main_wheels_per_strut as f64;
    let n_front = inp.nose_wheels as f64;
    let margin = if inp.far25_margin { 1.07 } else { 1.0 } * (1.0 + inp.growth_margin);
    let mut notes = vec![];
    let mut checks = vec![];

    // Share of the weight on the front (nose or tail) gear at a CG station.
    let front_frac = |x: f64| {
        if tri {
            (xm - x) / base
        } else {
            (x - xm) / base
        }
    };
    let loads: Vec<GearLoad> = [("most forward CG", xf_cg), ("most aft CG", xa_cg)]
        .iter()
        .map(|(n, x)| GearLoad {
            name: n.to_string(),
            cg_station: *x,
            front_fraction: front_frac(*x),
            main_fraction: 1.0 - front_frac(*x),
        })
        .collect();
    let (fwd, aft) = (&loads[0], &loads[1]);

    // Eq. 11.1: tricycle max main load at the most aft CG; the taildragger mains peak at the
    // most forward CG.
    let main_max_frac = fwd.main_fraction.max(aft.main_fraction);
    let main_static = w * main_max_frac / n_main;
    let main_design = main_static * margin;
    let front_max_frac = fwd.front_fraction.max(aft.front_fraction);
    let (nose_load, nose_design, braking) = if tri {
        // Eq. 11.4: 10 ft/s2 braking, mu = 0.3, added nose load 10 H W / (g B).
        let dyn_kg = 10.0 * h * w / (G_FPS2 * base);
        let total = (w * front_max_frac + dyn_kg) / n_front;
        (Some(total), Some(total * margin), Some(dyn_kg / n_front))
    } else {
        (None, None, None)
    };

    // Static load split checks, Raymer p. 343 and p. 345.
    if tri {
        let nose_fwd = fwd.front_fraction;
        let nose_aft = aft.front_fraction;
        checks.push(chk(
            "Nose load at most forward CG (Mf/B)",
            nose_fwd,
            None,
            Some(0.20),
            graded(nose_fwd, (None, Some(0.20)), (None, Some(0.15))),
            "Raymer Sec. 11.3: must be below 0.20, 0.08 to 0.15 preferred; above 0.20 the main gear is too far aft of the CG (hard rotation, porpoising)",
        ));
        checks.push(chk(
            "Nose load at most aft CG (Ma/B)",
            nose_aft,
            Some(0.05),
            None,
            graded(nose_aft, (Some(0.05), None), (Some(0.08), None)),
            "Raymer Sec. 11.3: must exceed 0.05 for steering traction, 0.08 or more preferred; negative means the airplane sits on its tail",
        ));
    } else {
        let tail_aft = aft.front_fraction;
        checks.push(chk(
            "Tail wheel load at most aft CG",
            tail_aft,
            Some(0.0),
            None,
            graded(tail_aft, (Some(0.0), None), (None, None)),
            "The CG must stay ahead of the tail wheel and behind the mains; typical tail wheel loads are 5 to 15 % (PLACEHOLDER typical value, not from the books)",
        ));
    }

    // Longitudinal tip-over / tip-back.
    let strike = match (inp.tail_strike_station, inp.tail_strike_height) {
        (Some(s), Some(hh)) if tri && s.0 > xm => Some((s.0, hh.0)),
        _ => None,
    };
    let strike_deg = strike.map(|(s, hh)| (hh / (s - xm)).atan().to_degrees());
    let strike_comp = match (strike, inp.strut_stroke) {
        (Some((s, hh)), Some(st)) => Some(((hh - st.0).max(0.0) / (s - xm)).atan().to_degrees()),
        _ => None,
    };
    let tipback = if tri {
        // Angle from the main gear to the most aft CG.
        (xm - xa_cg).atan2(h).to_degrees()
    } else {
        // Angle behind the vertical through the main gear to the most forward CG.
        (xf_cg - xm).atan2(h).to_degrees()
    };
    if tri {
        let need = 15f64.max(strike_deg.unwrap_or(0.0));
        let mut c = chk(
            "Tip-back angle, main gear to most aft CG (deg)",
            tipback,
            Some(need),
            Some(25.0),
            graded(tipback, (Some(need), None), (None, Some(25.0))),
            "Roskam Part II Fig. 9.1a and Part IV Fig. 2.48a: at least 15 deg and at least the tail strike angle; Raymer Sec. 11.3: much over 25 deg makes rotation hard",
        );
        if strike_deg.is_none() {
            c.note.push_str(". No tail_strike_station and tail_strike_height: only the 15 deg minimum was applied.");
        }
        checks.push(c);
        match strike_deg {
            Some(sd) => {
                let ok = graded(
                    sd,
                    (Some(inp.rotation_angle_deg), None),
                    (None, None),
                );
                checks.push(chk(
                    "Tail strike angle at static deflection (deg)",
                    sd,
                    Some(inp.rotation_angle_deg),
                    None,
                    ok,
                    "Raymer Sec. 11.3: clear the landing attitude at 90 % CLmax, 10 to 15 deg; Roskam Part II Fig. 9.1b: theta > theta_LOF, about 15 deg. rotation_angle_deg is a PLACEHOLDER",
                ));
                if let Some(sc) = strike_comp {
                    checks.push(chk(
                        "Tail strike angle, main strut fully compressed (deg)",
                        sc,
                        Some(inp.rotation_angle_deg),
                        None,
                        graded(sc, (None, None), (Some(inp.rotation_angle_deg), None)),
                        "Tail height reduced by the strut stroke (tire deflection ignored); a warning only, since the attitude seldom coincides with full compression",
                    ));
                }
            }
            None => notes.push("No tail strike point given: tail clearance is not checked. Add tail_strike_station and tail_strike_height.".into()),
        }
    } else {
        checks.push(chk(
            "CG angle behind main gear, most forward CG (deg)",
            tipback,
            Some(15.0),
            Some(25.0),
            graded(tipback, (Some(15.0), None), (Some(16.0), Some(25.0))),
            "Raymer Fig. 11.4: the CG lies 16 to 25 deg behind the vertical through the main gear (too far forward: nose-over); Roskam Part IV Fig. 2.48c about 15 deg",
        ));
        let aft_deg = (xa_cg - xm).atan2(h).to_degrees();
        checks.push(chk(
            "CG angle behind main gear, most aft CG (deg)",
            aft_deg,
            None,
            Some(25.0),
            graded(aft_deg, (None, None), (None, Some(25.0))),
            "Raymer Fig. 11.4: too far back and the airplane tends to groundloop",
        ));
    }

    // Lateral overturn angle, Raymer Sec. 11.3 and Roskam Part II Fig. 9.1a.
    let half = track / 2.0;
    let cg_worst = if tri { xf_cg } else { xa_cg };
    let along = (cg_worst - xo).abs();
    let d = along * half / (base * base + half * half).sqrt();
    let overturn = if d > 0.0 {
        (h / d).atan().to_degrees()
    } else {
        90.0
    };
    let lim = if inp.rough_field { 50.0 } else { 55.0 };
    checks.push(chk(
        "Lateral overturn angle (deg)",
        overturn,
        None,
        Some(lim),
        graded(overturn, (None, Some(63.0)), (None, Some(lim))),
        "Roskam Part IV Fig. 2.48a: at most 55 deg hard surface, 50 deg rough field; Raymer Sec. 11.3: no greater than 63 deg (the fail limit here). Evaluated at the most forward CG (tricycle) or most aft CG (taildragger)",
    ));

    // Lateral ground clearance.
    let span = pos(inp.wing_span).or(ctx.span);
    let tip_deg = match (inp.wingtip_height, span) {
        (Some(ht), Some(b)) if b / 2.0 > half => {
            Some((ht.0 / (b / 2.0 - half)).atan().to_degrees())
        }
        _ => None,
    };
    match tip_deg {
        Some(a) => checks.push(chk(
            "Wingtip clearance roll angle (deg)",
            a,
            Some(5.0),
            None,
            graded(a, (Some(5.0), None), (None, None)),
            "Roskam Part II Fig. 9.1b: lateral ground clearance angle above 5 deg (tires and struts deflated); Raymer checks the tip in a 5 deg roll at the landing attitude",
        )),
        None => notes.push("No wingtip height (or no span): lateral ground clearance is not checked. Add wingtip_height and wing_span (or [stability]).".into()),
    }

    // Tire sizing, Raymer Table 11.1.
    let main_lb = main_static / KG_PER_LB;
    let main_tire = tire(inp.tire_class, main_lb, inp.rough_field);
    let (fmin, fmax) = if tri {
        (scaled(&main_tire, 0.6), scaled(&main_tire, 1.0))
    } else {
        (scaled(&main_tire, 0.25), scaled(&main_tire, 1.0 / 3.0))
    };
    if inp.main_tire_rated_load_kg > 0.0 {
        checks.push(chk(
            "Selected main tire rated load against design wheel load (kg)",
            inp.main_tire_rated_load_kg,
            Some(main_design),
            None,
            graded(inp.main_tire_rated_load_kg, (Some(main_design), None), (None, None)),
            "Raymer Sec. 11.3: pick the smallest tire rated for the static and dynamic loads, with the FAR 25 (7 %) and growth margins if set",
        ));
    }
    if let (Some(dm), Some(wm)) = (inp.main_tire_diameter, inp.main_tire_width) {
        let r = dm.0 / main_tire.diameter_m;
        checks.push(chk(
            "Selected main tire diameter over statistical diameter",
            r,
            Some(0.8),
            Some(1.25),
            graded(r, (None, None), (Some(0.8), Some(1.25))),
            &format!(
                "Raymer Table 11.1 is a statistical fit; {:.0} x {:.0} mm chosen against {:.0} x {:.0} mm",
                1000.0 * dm.0,
                1000.0 * wm.0,
                1000.0 * main_tire.diameter_m,
                1000.0 * main_tire.width_m
            ),
        ));
    }

    // Flotation first look, Roskam Part IV Table 2.3.
    if let Some(s) = inp.surface {
        let (lo, hi) = s.psi_range();
        let p = inp.main_tire_pressure_kpa * PSI_PER_KPA;
        let strut_lb = w * main_max_frac / 2.0 / KG_PER_LB;
        if strut_lb > TABLE_2_3_MAX_STRUT_LB {
            notes.push(format!(
                "Load per main strut {strut_lb:.0} lb exceeds 10,000 lb: Roskam Part IV Table 2.3 does not apply, use the ACN/PCN (or LCN) method (not implemented)."
            ));
        }
        checks.push(chk(
            &format!("Main tire pressure on {} (psi)", s.label()),
            p,
            None,
            Some(hi),
            graded(p, (None, Some(hi)), (None, Some(lo))),
            "Roskam Part IV Table 2.3 maximum allowable tire pressure; warns above the low end of the range (depends on the subsoil)",
        ));
    } else {
        notes.push("No surface: flotation is not checked. Add surface and main_tire_pressure_kpa for the Roskam Part IV Table 2.3 pressure check.".into());
    }
    notes.push("First-look layout checks at the static load. Not modelled: bicycle and tandem gear, shock-absorber energy sizing, propeller ground clearance (Raymer: 7 in. tricycle, 9 in. taildragger), nose gear shimmy, dynamic landing loads and ACN/PCN. Tire sizes are statistical (Raymer Table 11.1): select a catalog tire for the real design.".into());

    Ok(LandingGearReport {
        config: inp.config,
        weight_kg: w,
        wheel_base: base,
        track,
        cg_forward_station: xf_cg,
        cg_aft_station: xa_cg,
        cg_source,
        loads,
        main_wheel_load_kg: main_static,
        main_wheel_design_kg: main_design,
        nose_wheel_load_kg: nose_load,
        nose_wheel_design_kg: nose_design,
        braking_nose_load_kg: braking,
        main_tire,
        front_tire_min: fmin,
        front_tire_max: fmax,
        tipback_deg: Some(tipback),
        tail_strike_deg: strike_deg,
        tail_strike_compressed_deg: strike_comp,
        overturn_deg: overturn,
        wingtip_clearance_deg: tip_deg,
        checks,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Qty;

    fn len(x: f64) -> Option<Length> {
        Some(Qty(x))
    }

    /// Tricycle: nose 1.0 m, main 4.0 m (B = 3.0), CG 3.7 to 3.85 m, H 1.2 m.
    fn inputs() -> LandingGearInputs {
        LandingGearInputs {
            nose_station: len(1.0),
            main_station: len(4.0),
            track: len(2.0),
            cg_height: len(1.2),
            cg_forward_station: len(3.7),
            cg_aft_station: len(3.85),
            tail_strike_station: len(7.5),
            tail_strike_height: len(1.2),
            wingtip_height: len(1.4),
            wing_span: len(11.0),
            ..Default::default()
        }
    }

    fn ctx() -> LandingGearContext {
        LandingGearContext {
            weight_kg: 1000.0,
            balance_cg: None,
            span: None,
        }
    }

    #[test]
    fn load_split_matches_hand_calculation() {
        let r = analyse(&inputs(), &ctx()).unwrap();
        // Mf/B = 0.3/3 = 0.1 at the forward CG; Ma/B = 0.15/3 = 0.05 at the aft CG.
        assert!((r.loads[0].front_fraction - 0.1).abs() < 1e-12);
        assert!((r.loads[1].front_fraction - 0.05).abs() < 1e-12);
        // Eq. 11.1: max main load W Na/B = 1000 x 2.85/3 = 950 kg over two wheels.
        assert!((r.main_wheel_load_kg - 475.0).abs() < 1e-9);
        // Eq. 11.4: 10 H W/(g B) = 10 x 1.2 x 1000 / (32.174 x 3) = 124.3 kg.
        let dynamic = 10.0 * 1.2 * 1000.0 / (32.174 * 3.0);
        assert!((r.braking_nose_load_kg.unwrap() - dynamic).abs() < 1e-9);
        assert!((r.nose_wheel_load_kg.unwrap() - (100.0 + dynamic)).abs() < 1e-9);
    }

    #[test]
    fn margins_scale_the_design_loads() {
        let mut i = inputs();
        i.far25_margin = true;
        i.growth_margin = 0.25;
        let r = analyse(&i, &ctx()).unwrap();
        assert!((r.main_wheel_design_kg - 475.0 * 1.07 * 1.25).abs() < 1e-9);
    }

    #[test]
    fn tire_size_follows_table_11_1() {
        let r = analyse(&inputs(), &ctx()).unwrap();
        let lb = 475.0 / KG_PER_LB;
        assert!((r.main_tire.diameter_m - 1.51 * lb.powf(0.349) * 0.0254).abs() < 1e-9);
        assert!((r.main_tire.width_m - 0.7150 * lb.powf(0.312) * 0.0254).abs() < 1e-9);
        let mut i = inputs();
        i.rough_field = true;
        let rr = analyse(&i, &ctx()).unwrap();
        assert!((rr.main_tire.diameter_m / r.main_tire.diameter_m - 1.3).abs() < 1e-9);
        assert!((r.front_tire_min.diameter_m / r.main_tire.diameter_m - 0.6).abs() < 1e-9);
    }

    #[test]
    fn angles_match_geometry() {
        let r = analyse(&inputs(), &ctx()).unwrap();
        // Tip-back: atan(0.15 / 1.2).
        assert!((r.tipback_deg.unwrap() - (0.15f64 / 1.2).atan().to_degrees()).abs() < 1e-9);
        // Tail strike: atan(1.2 / 3.5).
        assert!((r.tail_strike_deg.unwrap() - (1.2f64 / 3.5).atan().to_degrees()).abs() < 1e-9);
        // Overturn at the forward CG: d = 2.7 x 1.0 / sqrt(9 + 1).
        let d = 2.7 / 10f64.sqrt();
        assert!((r.overturn_deg - (1.2 / d).atan().to_degrees()).abs() < 1e-9);
        // Wingtip: atan(1.4 / (5.5 - 1.0)).
        assert!(
            (r.wingtip_clearance_deg.unwrap() - (1.4f64 / 4.5).atan().to_degrees()).abs() < 1e-9
        );
    }

    #[test]
    fn tipback_and_light_nose_fail() {
        // Aft CG 0.2 m ahead of the mains at H 1.2 m: 9.5 deg, below 15 deg.
        let mut i = inputs();
        i.cg_aft_station = len(3.8);
        let r = analyse(&i, &ctx()).unwrap();
        let c = r
            .checks
            .iter()
            .find(|c| c.name.starts_with("Tip-back"))
            .unwrap();
        assert_eq!(c.status, Status::Fail);
        // Ma/B = 0.067: above the 0.05 limit but below the preferred 0.08.
        let n = r.checks.iter().find(|c| c.name.contains("Ma/B")).unwrap();
        assert_eq!(n.status, Status::Warn);
        // A CG behind the main gear fails the nose load.
        let mut i = inputs();
        i.cg_aft_station = len(4.2);
        let r = analyse(&i, &ctx()).unwrap();
        let n = r.checks.iter().find(|c| c.name.contains("Ma/B")).unwrap();
        assert_eq!(n.status, Status::Fail);
    }

    #[test]
    fn good_layout_passes_all_checks() {
        let mut i = inputs();
        i.cg_height = len(0.9);
        i.main_station = len(4.0);
        i.cg_forward_station = len(3.6);
        i.cg_aft_station = len(3.7);
        i.tail_strike_height = len(1.0);
        i.tail_strike_station = len(7.5);
        let r = analyse(&i, &ctx()).unwrap();
        for c in &r.checks {
            assert_eq!(c.status, Status::Ok, "{} {}", c.name, c.value);
        }
    }

    #[test]
    fn stroke_reduces_the_compressed_strike_angle() {
        let mut i = inputs();
        i.strut_stroke = len(0.2);
        let r = analyse(&i, &ctx()).unwrap();
        assert!(r.tail_strike_compressed_deg.unwrap() < r.tail_strike_deg.unwrap());
    }

    #[test]
    fn taildragger_geometry() {
        let i = LandingGearInputs {
            config: GearConfig::Taildragger,
            main_station: len(2.0),
            tail_station: len(6.0),
            track: len(2.0),
            cg_height: len(1.0),
            cg_forward_station: len(2.35),
            cg_aft_station: len(2.5),
            ..Default::default()
        };
        let r = analyse(&i, &ctx()).unwrap();
        assert!((r.loads[0].front_fraction - 0.35 / 4.0).abs() < 1e-12);
        assert!((r.loads[1].front_fraction - 0.5 / 4.0).abs() < 1e-12);
        assert!((r.tipback_deg.unwrap() - (0.35f64).atan().to_degrees()).abs() < 1e-9);
        assert!(r.nose_wheel_load_kg.is_none());
        // Overturn at the aft CG: d = 3.5 x 1.0 / sqrt(16 + 1).
        let d = 3.5 / 17f64.sqrt();
        assert!((r.overturn_deg - (1.0 / d).atan().to_degrees()).abs() < 1e-9);
    }

    #[test]
    fn flotation_check_uses_table_2_3() {
        let mut i = inputs();
        i.surface = Some(Surface::HardGrass);
        i.main_tire_pressure_kpa = 400.0; // 58 psi, inside 45 to 60
        let r = analyse(&i, &ctx()).unwrap();
        let c = r
            .checks
            .iter()
            .find(|c| c.name.starts_with("Main tire pressure"))
            .unwrap();
        assert_eq!(c.status, Status::Warn);
        i.main_tire_pressure_kpa = 500.0; // 72.5 psi
        let r = analyse(&i, &ctx()).unwrap();
        let c = r
            .checks
            .iter()
            .find(|c| c.name.starts_with("Main tire pressure"))
            .unwrap();
        assert_eq!(c.status, Status::Fail);
    }

    #[test]
    fn cg_comes_from_balance_when_not_given() {
        let mut i = inputs();
        i.cg_forward_station = None;
        i.cg_aft_station = None;
        assert!(analyse(&i, &ctx()).is_err());
        let c = LandingGearContext {
            balance_cg: Some((3.7, 3.85)),
            ..ctx()
        };
        let r = analyse(&i, &c).unwrap();
        assert!((r.cg_aft_station - 3.85).abs() < 1e-12);
    }

    #[test]
    fn rejects_bad_inputs() {
        let mut i = inputs();
        i.main_station = len(0.5);
        assert!(i.check().is_err());
        let mut i = inputs();
        i.track = None;
        assert!(i.check().is_err());
        let mut i = inputs();
        i.cg_aft_station = None;
        assert!(i.check().is_err());
        let mut i = inputs();
        i.surface = Some(Surface::HardSand);
        assert!(i.check().is_err());
        assert!(toml::from_str::<LandingGearInputs>("bogus = 1").is_err());
    }
}
