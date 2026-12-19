//! Landing-gear placement (Raymer ch. 11) and the full gear check.
//!
//! Placement: nose-gear load 8-15 % of weight, tipback angle at least 15 deg (and beyond the takeoff
//! rotation angle), overturn angle at most 63 deg, ground clearance and tail-strike angle, tires from
//! the statistical fits of Table 11.1 (metric form).
//!
//! The check ([`design`]) then runs the airframe meshes (wing, tails, fuselage, nacelles, inlets,
//! booms) and the rotor and propeller tip circles against the ground in several attitudes and gear
//! states:
//!
//! | case | gear state | attitude |
//! |---|---|---|
//! | static | all three struts and tires at the 1 g deflection | on the three wheels |
//! | static, rolled | as static | rolled about the downhill main wheel by the class bank angle |
//! | nose compressed | nose strut bottomed, main gear fully extended (Raymer's panic-braking case) | on the three wheels |
//! | rotation | strut fully extended | nose up by the rotation angle about the main wheels |
//! | rotation, rolled | as rotation | and rolled by the bank angle |
//! | flat tire | one main tire flat, the other two wheels static | on the three wheels |
//! | shocks bottomed | all three struts bottomed | on the three wheels |
//!
//! Which numbers are textbook and which are rules of thumb is stated per row in the `source` column
//! (`rule_of_thumb` in the JSON). The deflections, the bank angles and every limit other than Raymer's
//! printed ones are rules of thumb. Flaps, control surfaces, external stores and tip tanks are not modelled.
//! If a check fails the design pass tries bounded automatic fixes (strut, track, main-gear position) and
//! lists them in `fixes`.

use crate::inputs::AircraftClass;
use crate::mesh;
use crate::model::*;
use serde::Serialize;

/// Raymer ch. 11 pp. 342-343 (tipback, overturn, 5 deg roll, 7 in propeller clearance).
const R11: &str = "Raymer ch. 11 pp. 342-343";
const R11_PROP: &str = "Raymer ch. 11 p. 343 (7 in tricycle)";
const RULE: &str = "rule of thumb";

/// Tire deflection at 1 g, fraction of the tire diameter (rule of thumb).
const TIRE_STATIC: f64 = 0.08;
/// Shock-strut stroke, fraction of the tire diameter (rule of thumb).
const STROKE: f64 = 0.30;
/// Strut compression at 1 g, fraction of the stroke (rule of thumb).
const STRUT_STATIC: f64 = 0.40;
/// A flat tire sits on its rim: loss of height, fraction of the tire diameter (rule of thumb).
const TIRE_FLAT: f64 = 0.25;
/// Largest strut lengthening and track widening the automatic fix may apply, fraction of the first value.
const STRUT_GROWTH_MAX: f64 = 0.6;
const TRACK_GROWTH_MAX: f64 = 0.6;
const FIX_ITERATIONS: usize = 10;
/// Furthest forward the nose gear may go: distance behind the fuselage nose tip (m; engineering choice).
const NOSE_GEAR_MIN_X: f64 = 0.5;

#[derive(Clone, Debug, Serialize, Default)]
pub struct GearCheck {
    pub nose_load_aft_cg: f64,
    pub nose_load_fwd_cg: f64,
    pub wheelbase: f64,
    pub track: f64,
    pub height: f64,
    pub tipback_deg: f64,
    pub tipback_required_deg: f64,
    pub overturn_deg: f64,
    pub tail_strike_deg: f64,
    pub rotation_deg: f64,
    /// Bank angle used for the wingtip, nacelle and pod clearance (deg).
    pub bank_deg: f64,
    /// Every check of the gear table passes.
    pub ok: bool,
    pub notes: Vec<String>,
    /// The `gear_checks` table (also written as `gear_checks` in the report).
    #[serde(skip)]
    pub items: Vec<GearItem>,
    /// What the automatic fix changed.
    pub fixes: Vec<GearFix>,
}

/// One row of the gear check table.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct GearItem {
    pub group: String,
    pub item: String,
    pub value: f64,
    pub unit: String,
    pub limit: f64,
    /// `">="` (value must be at least the limit) or `"<="`.
    pub sense: String,
    /// Distance to the limit on the passing side, in the unit of `value` (negative when failing).
    pub margin: f64,
    pub pass: bool,
    pub source: String,
    /// The limit (or the model behind the value) is an engineering rule of thumb, not a printed rule.
    pub rule_of_thumb: bool,
    /// The row fails and no placement of a tricycle gear inside the fuselage can pass it (see the
    /// note of the check for the numbers): the row reports the best achievable value.
    pub infeasible: bool,
}

/// One change of the automatic fix.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct GearFix {
    pub change: String,
    pub from: f64,
    pub to: f64,
    pub unit: String,
    pub reason: String,
}

pub struct GearInput<'a> {
    pub class: AircraftClass,
    pub w0: f64,
    pub x_cg_aft: f64,
    pub x_cg_fwd: f64,
    pub z_cg: f64,
    pub fuselage: &'a Body,
    /// Lowest point (z) of anything that must clear the ground, with its x (e.g. nacelle).
    pub lowest: Option<(f64, f64)>,
    pub taildragger: bool,
}

/// Bank angle (deg) for the wingtip and nacelle clearance of a class: Raymer's 5 deg (p. 342) for
/// everything but light general aviation, 8 deg there (crosswind landings; rule of thumb).
pub fn bank_deg(class: AircraftClass) -> f64 {
    match class {
        AircraftClass::Homebuilt
        | AircraftClass::GaSingle
        | AircraftClass::GaTwin
        | AircraftClass::Agricultural
        | AircraftClass::TwinTurboprop => 8.0,
        _ => 5.0,
    }
}

/// The free dimensions of the gear.
#[derive(Clone, Debug)]
struct Layout {
    x_n: f64,
    x_m: f64,
    y_m: f64,
    h: f64,
    dia: f64,
    wid: f64,
    wheels_main: u32,
    nose_dia: f64,
    nose_wid: f64,
    nose_wheels: u32,
    belly: f64,
    /// Aft end of the fuselage (x).
    l: f64,
    rot: f64,
}

fn layout(g: &GearInput, rotor_low: Option<f64>) -> Layout {
    let l = g.fuselage.x_start() + g.fuselage.length();
    let nose_frac = 0.08;
    let x_n0 = (0.13 * l).max(g.fuselage.x_start() + 1.0);
    let x_m0 = ((g.x_cg_aft - nose_frac * x_n0) / (1.0 - nose_frac)).max(x_n0 + 0.5);
    // A wide CG range needs a long wheelbase: nose load goes from 8 % (aft CG) to at most 19 % (forward CG).
    let dx = (g.x_cg_aft - g.x_cg_fwd).max(0.0);
    let base = (x_m0 - x_n0).max(dx / 0.11);
    let x_m = g.x_cg_aft + nose_frac * base;
    let x_n = (x_m - base).max(g.fuselage.x_start() + NOSE_GEAR_MIN_X);
    let (a_d, b_d, a_w, b_w) = g.class.tire_fit();
    let wheels_main: u32 = {
        let per_leg = g.w0 * (1.0 - nose_frac) / 2.0;
        let lim = if g.class.is_fighter_like() {
            4000.0
        } else {
            9000.0
        };
        let n = (per_leg / lim).ceil().max(1.0);
        if n <= 1.0 {
            1
        } else if n <= 2.0 {
            2
        } else if n <= 4.0 {
            4
        } else {
            6
        }
    };
    let w_wheel = g.w0 * (1.0 - nose_frac) / (2.0 * wheels_main as f64);
    let dia = a_d * w_wheel.powf(b_d) / 100.0;
    let wid = a_w * w_wheel.powf(b_w) / 100.0;
    // Tail strike: rotation angle 12 deg (transport/GA) or 14 deg (fighter); the tail bottom
    // must clear the ground by the tail arm times tan(angle).
    let rot = if g.class.is_fighter_like() {
        14.0f64
    } else {
        12.0
    };
    // The aft fuselage (every section behind the main gear, not only the end) must clear the ground at
    // the rotation angle: with upsweep the first strike can be ahead of the tail cone.
    let mut h = aft_sections(g.fuselage, x_m, l)
        .map(|(dx, bottom)| dx * rot.to_radians().tan() - bottom)
        .fold(0.0f64, f64::max);
    // Fuselage belly clearance of 0.35 m and, if given, lowest engine part.
    let belly = g
        .fuselage
        .sections
        .iter()
        .map(|s| s.zc - s.height / 2.0)
        .fold(f64::MAX, f64::min);
    h = h.max(-belly + 0.35);
    // Static (1 g) compression of the main gear: strut height lost against the extended gear.
    let c_static = (TIRE_STATIC + STROKE * STRUT_STATIC) * dia;
    if let Some((z, _)) = g.lowest {
        h = h.max(-z + 0.5).max(-z + 0.30 + c_static + 0.05);
    }
    if let Some(z) = rotor_low {
        // Propeller and rotor tips: 7 in static (nose and main gear compressed alike).
        h = h.max(-z + 0.18 + c_static + 0.02);
    }
    let hcg = g.z_cg + h;
    // Overturn: smallest track half-width y with overturn angle <= 63 deg.
    let b = x_m - x_n;
    let a = g.x_cg_aft - x_n;
    let d0 = hcg / 63.0f64.to_radians().tan();
    let y_m = if a > d0 {
        d0 * b / (a * a - d0 * d0).sqrt()
    } else {
        0.5 * b
    };
    let y_m = y_m.max(0.9 * (g.fuselage.max_width() / 2.0 + 0.25));
    Layout {
        x_n,
        x_m,
        y_m,
        h,
        dia,
        wid,
        wheels_main,
        nose_dia: 0.8 * dia,
        nose_wid: 0.8 * wid,
        nose_wheels: if g.w0 > 12_000.0 { 2 } else { 1 },
        belly,
        l,
        rot,
    }
}

/// (distance behind the main gear, bottom z) of the aft fuselage sections up to the tail end.
fn aft_sections(fus: &Body, x_m: f64, l: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
    let end = fus.at(l - 0.05);
    fus.sections
        .iter()
        .filter(move |s| s.x > x_m && s.x < l - 0.05)
        .map(move |s| (s.x - x_m, s.zc - s.height / 2.0))
        .chain(std::iter::once((l - 0.05 - x_m, end.zc - end.height / 2.0)))
}

fn legs(lay: &Layout, g: &GearInput) -> Vec<GearLeg> {
    let mk_main = |y: f64| GearLeg {
        name: "Main gear".into(),
        attach: [
            lay.x_m,
            y.signum() * y.abs().min(g.fuselage.max_width() / 2.0),
            lay.belly * 0.5,
        ],
        wheel: [lay.x_m, y, -lay.h + lay.dia / 2.0],
        tire_diameter: lay.dia,
        tire_width: lay.wid,
        wheels: lay.wheels_main,
        symmetric: false,
    };
    vec![
        GearLeg {
            name: "Nose gear".into(),
            attach: [lay.x_n, 0.0, lay.belly * 0.5],
            wheel: [lay.x_n, 0.0, -lay.h + lay.nose_dia / 2.0],
            tire_diameter: lay.nose_dia,
            tire_width: lay.nose_wid,
            wheels: lay.nose_wheels,
            symmetric: false,
        },
        mk_main(lay.y_m),
        mk_main(-lay.y_m),
    ]
}

/// The textbook placement angles and loads of a layout (the old `GearCheck` fields and notes).
fn basic_check(lay: &Layout, g: &GearInput) -> GearCheck {
    let (x_m, x_n, h, l) = (lay.x_m, lay.x_n, lay.h, lay.l);
    let hcg = g.z_cg + h;
    let b = x_m - x_n;
    let a = g.x_cg_aft - x_n;
    let d = lay.y_m * a / (b * b + lay.y_m * lay.y_m).sqrt();
    let overturn = (hcg / d).atan().to_degrees();
    let tip = ((x_m - g.x_cg_aft) / hcg).atan().to_degrees();
    let tip_req = 15.0f64.max(lay.rot);
    let ts_angle = aft_sections(g.fuselage, x_m, l)
        .map(|(dx, bottom)| ((bottom + h) / dx).atan().to_degrees())
        .fold(90.0f64, f64::min);
    let nose_aft = (x_m - g.x_cg_aft) / b;
    let nose_fwd = (x_m - g.x_cg_fwd) / b;
    GearCheck {
        nose_load_aft_cg: nose_aft,
        nose_load_fwd_cg: nose_fwd,
        wheelbase: b,
        track: 2.0 * lay.y_m,
        height: h,
        tipback_deg: tip,
        tipback_required_deg: tip_req,
        overturn_deg: overturn,
        tail_strike_deg: ts_angle,
        rotation_deg: lay.rot,
        bank_deg: bank_deg(g.class),
        ..Default::default()
    }
}

/// Textbook placement only (no clearance table, no automatic fix): the nose and main gear legs and
/// the basic check.
pub fn place(g: &GearInput) -> (Vec<GearLeg>, GearCheck) {
    let lay = layout(g, None);
    let mut c = basic_check(&lay, g);
    c.notes = basic_notes(&c);
    c.ok = c.notes.is_empty();
    (legs(&lay, g), c)
}

fn basic_notes(c: &GearCheck) -> Vec<String> {
    let mut notes = Vec::new();
    if c.nose_load_fwd_cg > 0.20 {
        notes.push(format!(
            "Nose gear carries {:.0} % at the forward CG (over 20 %): main gear too far aft.",
            c.nose_load_fwd_cg * 100.0
        ));
    }
    if c.nose_load_aft_cg < 0.05 {
        notes.push("Nose gear carries under 5 % at the aft CG: steering traction is poor.".into());
    }
    if c.tipback_deg < c.tipback_required_deg {
        notes.push(format!(
            "Tipback margin {:.1} deg is below the {:.0} deg needed.",
            c.tipback_deg, c.tipback_required_deg
        ));
    }
    if c.overturn_deg > 63.0 + 0.5 {
        notes.push(format!(
            "Overturn angle {:.0} deg exceeds 63 deg.",
            c.overturn_deg
        ));
    }
    notes
}

// ---------------------------------------------------------------------------------------------
// Ground clearance of the airframe parts.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Rotor,
    Engine,
    Boom,
    Wing,
    Tail,
    Fuselage,
}

/// Vertices of one part group (mesh vertices, or the tip circle of a rotor).
struct Cloud {
    part: Part,
    pusher: bool,
    pts: Vec<V3>,
}

fn clouds(af: &Airframe, x_cg_aft: f64) -> Vec<Cloud> {
    let mut out = Vec::new();
    for s in &af.surfaces {
        let part = match s.role {
            SurfaceRole::HorizontalTail | SurfaceRole::VerticalTail | SurfaceRole::VTail => {
                Part::Tail
            }
            _ => Part::Wing,
        };
        out.push(Cloud {
            part,
            pusher: false,
            pts: mesh::surface_mesh(s, 12, 24).v,
        });
    }
    for b in &af.bodies {
        let part = match b.role {
            BodyRole::Fuselage => Part::Fuselage,
            BodyRole::Nacelle => Part::Engine,
            BodyRole::Pod if b.name.to_lowercase().contains("inlet") => Part::Engine,
            _ => Part::Boom,
        };
        let pts: Vec<V3> = mesh::body_mesh(b, 16)
            .into_iter()
            .flat_map(|m| m.v)
            .collect();
        out.push(Cloud {
            part,
            pusher: false,
            pts,
        });
    }
    for r in &af.rotors {
        // A tilting rotor is checked in the landing (hover) position; the others as built.
        let steps: &[f64] = if r.kind == RotorKind::Tilting {
            &[0.0]
        } else {
            &[r.tilt_deg]
        };
        let mut pts = Vec::new();
        for &t in steps {
            let mut rr = r.clone();
            rr.tilt_deg = t;
            let ax = rr.axis();
            let u = [0.0, 1.0, 0.0];
            let v = [
                ax[1] * u[2] - ax[2] * u[1],
                ax[2] * u[0] - ax[0] * u[2],
                ax[0] * u[1] - ax[1] * u[0],
            ];
            for j in 0..48 {
                let th = 2.0 * std::f64::consts::PI * j as f64 / 48.0;
                let (s, c) = th.sin_cos();
                pts.push([
                    r.hub[0] + r.radius * (c * u[0] + s * v[0]),
                    r.hub[1] + r.radius * (c * u[1] + s * v[1]),
                    r.hub[2] + r.radius * (c * u[2] + s * v[2]),
                ]);
            }
        }
        out.push(Cloud {
            part: Part::Rotor,
            pusher: r.kind == RotorKind::Propeller && r.hub[0] > x_cg_aft,
            pts,
        });
    }
    out
}

/// A ground plane in the airframe frame: clearance of a point is its distance along the unit normal.
#[derive(Clone, Copy)]
struct Ground {
    pivot: V3,
    n: V3,
}

impl Ground {
    fn clearance(&self, p: &V3) -> f64 {
        self.n[0] * (p[0] - self.pivot[0])
            + self.n[1] * (p[1] - self.pivot[1])
            + self.n[2] * (p[2] - self.pivot[2])
    }
    /// Nose up by `alpha` about the y axis, then right side down by `phi` about the x axis, through `pivot`.
    fn rotated(pivot: V3, alpha: f64, phi: f64) -> Ground {
        Ground {
            pivot,
            n: [
                -alpha.sin() * phi.cos(),
                -phi.sin(),
                alpha.cos() * phi.cos(),
            ],
        }
    }
}

/// Deflection states of the three legs (loss of wheel-contact height against the extended strut).
#[derive(Clone, Copy)]
struct Defl {
    nose: f64,
    left: f64,
    right: f64,
}

impl Layout {
    fn static_defl(&self) -> Defl {
        let m = (TIRE_STATIC + STROKE * STRUT_STATIC) * self.dia;
        Defl {
            nose: (TIRE_STATIC + STROKE * STRUT_STATIC) * self.nose_dia,
            left: m,
            right: m,
        }
    }
    fn bottomed_defl(&self) -> Defl {
        let m = (TIRE_STATIC + STROKE) * self.dia;
        Defl {
            nose: (TIRE_STATIC + STROKE) * self.nose_dia,
            left: m,
            right: m,
        }
    }
    /// Slopes (aft, to the right) of the ground plane through the three contact points in the airframe frame.
    fn slopes(&self, d: Defl) -> (f64, f64) {
        let z_n = -self.h + d.nose;
        let z_m = -self.h + 0.5 * (d.left + d.right);
        let a = (z_m - z_n) / (self.x_m - self.x_n);
        let b = (d.right - d.left) / (2.0 * self.y_m);
        (a, b)
    }
    /// Ground of the airframe resting on the three wheels in state `d`.
    fn on_wheels(&self, d: Defl) -> Ground {
        let (a, b) = self.slopes(d);
        let z_n = -self.h + d.nose;
        let nrm = (1.0 + a * a + b * b).sqrt();
        Ground {
            pivot: [self.x_n, 0.0, z_n],
            n: [-a / nrm, -b / nrm, 1.0 / nrm],
        }
    }
    /// Pitched and rolled about the downhill main contact. `side` is +1 (right wing down) or -1.
    fn banked(&self, d: Defl, alpha: f64, phi: f64, side: f64) -> Ground {
        let dm = if side > 0.0 { d.right } else { d.left };
        Ground::rotated([self.x_m, side * self.y_m, -self.h + dm], alpha, side * phi)
    }
}

/// Smallest clearance (m) of a part group above the worst of the given grounds.
fn clearance(clouds: &[Cloud], part: Part, grounds: &[Ground]) -> Option<f64> {
    let mut best: Option<f64> = None;
    for c in clouds.iter().filter(|c| c.part == part) {
        for p in &c.pts {
            for g in grounds {
                let v = g.clearance(p);
                best = Some(best.map_or(v, |b| b.min(v)));
            }
        }
    }
    best
}

/// Smallest clearance of the rotors, split by pusher and tractor (a pusher needs 9 in at every attitude).
fn rotor_clearance(clouds: &[Cloud], grounds: &[Ground], pusher: bool) -> Option<f64> {
    let mut best: Option<f64> = None;
    for c in clouds
        .iter()
        .filter(|c| c.part == Part::Rotor && c.pusher == pusher)
    {
        for p in &c.pts {
            for g in grounds {
                let v = g.clearance(p);
                best = Some(best.map_or(v, |b| b.min(v)));
            }
        }
    }
    best
}

fn item(
    group: &str,
    name: &str,
    value: f64,
    unit: &str,
    limit: f64,
    min: bool,
    source: &str,
    rule: bool,
) -> GearItem {
    let margin = if min { value - limit } else { limit - value };
    GearItem {
        group: group.into(),
        item: name.into(),
        value,
        unit: unit.into(),
        limit,
        sense: if min { ">=" } else { "<=" }.into(),
        margin,
        pass: margin >= -1e-6,
        source: source.into(),
        rule_of_thumb: rule,
        infeasible: false,
    }
}

/// Ground, in each requested state, for both roll directions where a roll is involved.
struct Cases {
    stat: Vec<Ground>,
    stat_roll: Vec<Ground>,
    nose_comp: Vec<Ground>,
    rotation: Vec<Ground>,
    rot_roll: Vec<Ground>,
    flat: Vec<Ground>,
    bottomed: Vec<Ground>,
}

fn cases(lay: &Layout, bank: f64) -> Cases {
    let ext = Defl {
        nose: 0.0,
        left: 0.0,
        right: 0.0,
    };
    let st = lay.static_defl();
    let al_s = lay.slopes(st).0.atan();
    let phi = bank.to_radians();
    let rot = lay.rot.to_radians();
    let nose_comp = Defl {
        nose: lay.bottomed_defl().nose,
        ..ext
    };
    let flat_m = (TIRE_FLAT + STROKE * STRUT_STATIC) * lay.dia;
    let flat = |left: bool| Defl {
        left: if left { flat_m } else { st.left },
        right: if left { st.right } else { flat_m },
        nose: st.nose,
    };
    // The airframe sits on the main wheels at a rotation attitude: the ground passes through the
    // main contacts, nose wheel off the ground.
    Cases {
        stat: vec![lay.on_wheels(st)],
        stat_roll: vec![
            lay.banked(st, al_s, phi, 1.0),
            lay.banked(st, al_s, phi, -1.0),
        ],
        nose_comp: vec![lay.on_wheels(nose_comp)],
        rotation: vec![lay.banked(ext, rot, 0.0, 1.0)],
        rot_roll: vec![
            lay.banked(ext, rot, phi, 1.0),
            lay.banked(ext, rot, phi, -1.0),
        ],
        flat: vec![lay.on_wheels(flat(true)), lay.on_wheels(flat(false))],
        bottomed: vec![lay.on_wheels(lay.bottomed_defl())],
    }
}

/// The full table for one layout.
fn items(lay: &Layout, g: &GearInput, c: &GearCheck, cl: &[Cloud]) -> Vec<GearItem> {
    let mut out = Vec::new();
    let cs = cases(lay, c.bank_deg);
    let bank = c.bank_deg;
    // --- Textbook placement angles and loads.
    out.push(item(
        "Placement",
        "Nose load, aft CG",
        c.nose_load_aft_cg * 100.0,
        "%",
        5.0,
        true,
        &format!("{R11}: under 5 % no steering, optimum 8-15 %"),
        false,
    ));
    out.push(item(
        "Placement",
        "Nose load, forward CG",
        c.nose_load_fwd_cg * 100.0,
        "%",
        20.0,
        false,
        &format!("{R11}: over 20 % main gear too far aft, optimum 8-15 %"),
        false,
    ));
    out.push(item(
        "Placement",
        "Tipback margin (strut extended)",
        c.tipback_deg,
        "deg",
        c.tipback_required_deg,
        true,
        &format!("{R11}: larger of 15 deg and the rotation angle"),
        false,
    ));
    out.push(item(
        "Placement",
        "Tail strike angle (fuselage end)",
        c.tail_strike_deg,
        "deg",
        c.rotation_deg,
        true,
        &format!("{R11}; rotation angle 12 deg (14 deg fighter) is a rule of thumb"),
        true,
    ));
    out.push(item(
        "Stability",
        "Overturn angle",
        c.overturn_deg,
        "deg",
        63.0,
        false,
        &format!("{R11}: at most 63 deg (54 deg carrier)"),
        false,
    ));
    let hcg = g.z_cg + lay.h;
    let lat = (lay.y_m / hcg).atan().to_degrees();
    out.push(item(
        "Stability",
        "Lateral stability angle atan(half track / CG height)",
        lat,
        "deg",
        25.0,
        true,
        &format!("{RULE}: about 0.47 g of lateral acceleration before the main wheel lifts"),
        true,
    ));
    let v_turn = (9.81 * 30.0 * lay.y_m / hcg).sqrt();
    out.push(item(
        "Stability",
        "Taxi-turn speed at wheel lift-off, 30 m radius",
        v_turn,
        "m/s",
        10.0,
        true,
        &format!("{RULE}: v = sqrt(g R y/h), about 20 kt on a 30 m turn"),
        true,
    ));
    // --- Clearances. Limits in metres.
    let prop_lim = if g.taildragger { 0.23 } else { 0.18 };
    for pusher in [false, true] {
        if !cl
            .iter()
            .any(|c| c.part == Part::Rotor && c.pusher == pusher)
        {
            continue;
        }
        let lim = if pusher { 0.23 } else { prop_lim };
        let who = if pusher {
            "Pusher propeller"
        } else {
            "Propeller and rotor tips"
        };
        let src = if pusher {
            "Raymer ch. 10 p. 314: 9 in at all attitudes (pusher)"
        } else if g.taildragger {
            "Raymer ch. 11 p. 340: 9 in taildragger"
        } else {
            R11_PROP
        };
        let rows: [(&str, &Vec<Ground>, f64, &str, bool); 5] = [
            ("static", &cs.stat, lim, src, false),
            (
                "nose strut bottomed, main extended",
                &cs.nose_comp,
                lim,
                "Raymer ch. 11 p. 343: nose compressed, main extended (panic braking)",
                false,
            ),
            (
                "rotation attitude",
                &cs.rotation,
                lim,
                "Raymer ch. 11 p. 343; rotation angle is a rule of thumb",
                true,
            ),
            (
                "one main tire flat",
                &cs.flat,
                0.05,
                "rule of thumb: 2 in with a flat tire (FAR 23.925 / 25 style minimum, check the rule)",
                true,
            ),
            (
                "all struts bottomed",
                &cs.bottomed,
                0.05,
                "rule of thumb: 2 in with the struts bottomed",
                true,
            ),
        ];
        for (case, gr, lim, s, rule) in rows {
            if let Some(v) = rotor_clearance(cl, gr, pusher) {
                out.push(item(
                    "Clearance",
                    &format!("{who}, {case}"),
                    v,
                    "m",
                    lim,
                    true,
                    s,
                    rule,
                ));
            }
        }
    }
    let mut part_rows = |part: Part, name: &str, rows: &[(&str, &Vec<Ground>, f64, &str, bool)]| {
        for (case, gr, lim, src, rule) in rows {
            if let Some(v) = clearance(cl, part, gr) {
                out.push(item(
                    "Clearance",
                    &format!("{name}, {case}"),
                    v,
                    "m",
                    *lim,
                    true,
                    src,
                    *rule,
                ));
            }
        }
    };
    let roll_label = format!("static, {bank:.0} deg roll");
    let rot_roll_label = format!("rotation, {bank:.0} deg roll");
    part_rows(
        Part::Engine,
        "Engine nacelles and inlets",
        &[
            ("static", &cs.stat, 0.30, "rule of thumb: 12 in, debris ingestion", true),
            (
                &roll_label,
                &cs.stat_roll,
                0.10,
                "rule of thumb: 4 in at the class bank angle (Raymer p. 342 checks tip and pods for a 5 deg roll)",
                true,
            ),
            ("one main tire flat", &cs.flat, 0.0, "rule of thumb: no ground contact", true),
            ("all struts bottomed", &cs.bottomed, 0.0, "rule of thumb: no ground contact", true),
        ],
    );
    part_rows(
        Part::Wing,
        "Wingtips and lifting surfaces",
        &[
            (
                &roll_label,
                &cs.stat_roll,
                0.10,
                "Raymer ch. 11 p. 342 (no strike at the roll angle); 4 in margin is a rule of thumb",
                true,
            ),
            (
                &rot_roll_label,
                &cs.rot_roll,
                0.10,
                "Raymer ch. 11 p. 342: wingtip check at the nose-up angle in a 5 deg roll; 4 in margin is a rule of thumb",
                true,
            ),
        ],
    );
    part_rows(
        Part::Boom,
        "Booms, pods and pylons",
        &[
            ("static", &cs.stat, 0.15, "rule of thumb: 6 in", true),
            (
                &roll_label,
                &cs.stat_roll,
                0.05,
                "rule of thumb: 2 in at the class bank angle",
                true,
            ),
        ],
    );
    part_rows(
        Part::Fuselage,
        "Fuselage",
        &[
            (
                "static (belly)",
                &cs.stat,
                0.15,
                "rule of thumb: 6 in belly",
                true,
            ),
            (
                "rotation attitude (tail strike)",
                &cs.rotation,
                0.0,
                "Raymer ch. 11 p. 342: tail must clear the ground at the rotation angle",
                false,
            ),
            (
                "all struts bottomed",
                &cs.bottomed,
                0.0,
                "rule of thumb: no ground contact",
                true,
            ),
        ],
    );
    part_rows(
        Part::Tail,
        "Tail surfaces",
        &[(
            "rotation attitude (tail strike)",
            &cs.rotation,
            0.0,
            "Raymer ch. 11 p. 342",
            false,
        )],
    );
    out
}

// ---------------------------------------------------------------------------------------------
// Design pass: place, check, fix.

pub struct GearResult {
    pub legs: Vec<GearLeg>,
    pub check: GearCheck,
}

/// Evaluate `lay` into the full check.
fn evaluate(lay: &Layout, g: &GearInput, cl: &[Cloud]) -> GearCheck {
    let mut c = basic_check(lay, g);
    c.items = items(lay, g, &c, cl);
    c.ok = c.items.iter().all(|i| i.pass);
    c.notes = basic_notes(&c);
    for i in c.items.iter().filter(|i| {
        !i.pass
            && (i.unit == "m"
                || i.item.starts_with("Lateral")
                || i.item.starts_with("Taxi")
                || i.item.starts_with("Tail strike"))
    }) {
        c.notes.push(format!(
            "{} is {:.2} {}, needs {} {:.2} {}.",
            i.item, i.value, i.unit, i.sense, i.limit, i.unit
        ));
    }
    c
}

/// Flag the forward-CG nose load row when no tricycle placement inside the fuselage can meet it, and
/// say why. The best placement has the nose gear as far forward as the fuselage allows and the main
/// gear as far forward as the aft-CG nose load (5 %) and the tipback angle allow.
fn mark_infeasible(c: &mut GearCheck, lay: &Layout, g: &GearInput) {
    let Some(row) = c
        .items
        .iter()
        .position(|i| i.item == "Nose load, forward CG" && !i.pass)
    else {
        return;
    };
    let x_n = g.fuselage.x_start() + NOSE_GEAR_MIN_X;
    let tip_floor = g.x_cg_aft + (g.z_cg + lay.h) * c.tipback_required_deg.to_radians().tan();
    let aft_floor = (g.x_cg_aft - 0.05 * x_n) / 0.95;
    let x_m = tip_floor.max(aft_floor);
    let best = (x_m - g.x_cg_fwd) / (x_m - x_n);
    if best <= 0.20 + 1e-9 {
        return;
    }
    let range = (g.x_cg_aft - g.x_cg_fwd).max(0.0);
    let cause = if tip_floor > aft_floor {
        format!(
            "the {:.0} deg tipback angle at this strut height puts the main gear at least {:.2} m behind the aft CG",
            c.tipback_required_deg,
            tip_floor - g.x_cg_aft
        )
    } else {
        format!(
            "the CG range of {:.2} m needs a wheelbase of {:.1} m to stay inside the 5 % to 20 % window, the fuselage allows {:.1} m",
            range,
            range / 0.15,
            x_m - x_n
        )
    };
    c.items[row].infeasible = true;
    c.notes.push(format!(
        "Infeasible: the nose load at the forward CG cannot meet Raymer's 20 % limit with a tricycle gear (best {:.1} % with the nose gear {:.1} m behind the nose): {}. Narrow the CG range (payload and fuel placement) or choose another gear arrangement.",
        best * 100.0,
        NOSE_GEAR_MIN_X,
        cause
    ));
}

/// Check the gear a user placed (the configuration builder) instead of placing it: the nose leg is
/// the foremost one and the main legs the aftmost, the track is the main legs' lateral position,
/// the strut length comes from the lowest tire contact. Runs the same clearance table as
/// [`design`] but applies no automatic fix. `None` when there are fewer than two legs at different
/// x (no tricycle to check) or no fuselage.
pub fn check_legs(g: &GearInput, af: &Airframe) -> Option<GearCheck> {
    let mut legs: Vec<&GearLeg> = af.gear.iter().collect();
    legs.sort_by(|a, b| a.wheel[0].total_cmp(&b.wheel[0]));
    let nose = *legs.first()?;
    let x_m = legs.last()?.wheel[0];
    if x_m - nose.wheel[0] < 0.3 {
        return None;
    }
    let mains: Vec<&&GearLeg> = legs
        .iter()
        .filter(|l| (l.wheel[0] - x_m).abs() < 0.3)
        .collect();
    let main = **mains.first()?;
    let y_m = mains
        .iter()
        .map(|l| l.wheel[1].abs())
        .fold(0.0f64, f64::max);
    let contact = |l: &GearLeg| l.wheel[2] - l.tire_diameter / 2.0;
    let h = -legs.iter().map(|l| contact(l)).fold(f64::MAX, f64::min);
    let l_end = g.fuselage.x_start() + g.fuselage.length();
    let belly = g
        .fuselage
        .sections
        .iter()
        .map(|s| s.zc - s.height / 2.0)
        .fold(f64::MAX, f64::min);
    let rot = if g.class.is_fighter_like() {
        14.0
    } else {
        12.0
    };
    let lay = Layout {
        x_n: nose.wheel[0],
        x_m,
        y_m: y_m.max(1e-3),
        h: h.max(1e-3),
        dia: main.tire_diameter,
        wid: main.tire_width,
        wheels_main: main.wheels.max(1),
        nose_dia: nose.tire_diameter,
        nose_wid: nose.tire_width,
        nose_wheels: nose.wheels.max(1),
        belly,
        l: l_end,
        rot,
    };
    let cl = clouds(af, g.x_cg_aft);
    Some(evaluate(&lay, g, &cl))
}

/// Place the gear for the airframe `af` (without gear), check every item and, where one fails, try the
/// cheap automatic fixes (strut, track, main gear position) for a bounded number of rounds.
pub fn design(g: &GearInput, af: &Airframe) -> GearResult {
    let lowest = af
        .bodies
        .iter()
        .filter(|b| b.role == BodyRole::Nacelle)
        .flat_map(|b| b.sections.iter().map(move |s| (s.zc - s.height / 2.0, s.x)))
        .fold(None, |acc: Option<(f64, f64)>, v| match acc {
            Some(a) if a.0 <= v.0 => Some(a),
            _ => Some(v),
        });
    let gi = GearInput {
        class: g.class,
        w0: g.w0,
        x_cg_aft: g.x_cg_aft,
        x_cg_fwd: g.x_cg_fwd,
        z_cg: g.z_cg,
        fuselage: g.fuselage,
        lowest: g.lowest.or(lowest),
        taildragger: g.taildragger,
    };
    let g = &gi;
    let cl = clouds(af, g.x_cg_aft);
    let rotor_low = cl
        .iter()
        .filter(|c| c.part == Part::Rotor)
        .flat_map(|c| c.pts.iter().map(|p| p[2]))
        .fold(None, |a: Option<f64>, z| Some(a.map_or(z, |a| a.min(z))));
    let mut lay = layout(g, rotor_low);
    let (h0, y0) = (lay.h, lay.y_m);
    let semi = af
        .surfaces
        .first()
        .map(|s| s.semi_span())
        .unwrap_or(f64::MAX);
    let mut fixes: Vec<GearFix> = Vec::new();
    let mut c = evaluate(&lay, g, &cl);
    for _ in 0..FIX_ITERATIONS {
        if c.ok {
            break;
        }
        let before = (lay.h, lay.y_m, lay.x_m, lay.x_n);
        let hcg = |lay: &Layout| g.z_cg + lay.h;
        // 1. Clearance deficits: longer strut, widened track for the roll cases.
        let worst_clear = c
            .items
            .iter()
            .filter(|i| !i.pass && i.group == "Clearance")
            .map(|i| -i.margin)
            .fold(0.0f64, f64::max);
        let ts_need = if c.tail_strike_deg < c.rotation_deg {
            aft_sections(g.fuselage, lay.x_m, lay.l)
                .map(|(dx, bottom)| dx * lay.rot.to_radians().tan() - bottom - lay.h)
                .fold(0.0f64, f64::max)
        } else {
            0.0
        };
        let worst_clear = worst_clear.max(ts_need);
        if worst_clear > 0.0 {
            let room = (1.0 + STRUT_GROWTH_MAX) * h0 - lay.h;
            let dh = (worst_clear + 0.01).min(room.max(0.0));
            if dh > 1e-6 {
                fixes.push(GearFix {
                    change: "Lengthen the struts".into(),
                    from: lay.h,
                    to: lay.h + dh,
                    unit: "m".into(),
                    reason: "ground clearance".into(),
                });
                lay.h += dh;
            } else {
                // Strut at its limit: a wider track lifts the high side in a roll.
                let roll_fail = c
                    .items
                    .iter()
                    .any(|i| !i.pass && i.group == "Clearance" && i.item.contains("roll"));
                let cap = ((1.0 + TRACK_GROWTH_MAX) * y0).min(0.5 * semi);
                if roll_fail && lay.y_m < cap - 1e-6 {
                    let ny = (lay.y_m * 1.15).min(cap);
                    fixes.push(GearFix {
                        change: "Widen the track".into(),
                        from: 2.0 * lay.y_m,
                        to: 2.0 * ny,
                        unit: "m".into(),
                        reason: "wingtip and pod clearance in a roll".into(),
                    });
                    lay.y_m = ny;
                }
            }
        }
        // 2. Tipback: move the main gear aft; the nose gear goes forward as far as needed to keep the nose
        // load at the forward CG at 19 % (wheelbase grows), within the fuselage.
        let c1 = evaluate(&lay, g, &cl);
        if c1.tipback_deg < c1.tipback_required_deg {
            let need = g.x_cg_aft + hcg(&lay) * c1.tipback_required_deg.to_radians().tan();
            let nx = need.min(lay.l - 1.0).max(lay.x_m);
            // Nose gear x so that (x_m - x_fwd) <= 0.19 (x_m - x_n) at the new main gear position.
            let xn_need = nx - (nx - g.x_cg_fwd) / 0.19;
            let xn = xn_need
                .max(g.fuselage.x_start() + NOSE_GEAR_MIN_X)
                .min(lay.x_n);
            if nx > lay.x_m + 1e-6 {
                fixes.push(GearFix {
                    change: "Move the main gear aft".into(),
                    from: lay.x_m,
                    to: nx,
                    unit: "m".into(),
                    reason: "tipback angle".into(),
                });
                lay.x_m = nx;
            }
            if xn < lay.x_n - 1e-6 {
                fixes.push(GearFix {
                    change: "Move the nose gear forward".into(),
                    from: lay.x_n,
                    to: xn,
                    unit: "m".into(),
                    reason: "keep the nose load at the forward CG".into(),
                });
                lay.x_n = xn;
            }
        }
        // 3. Nose load limits: lengthen the wheelbase (nose gear forward) first, then move the main gear.
        let b = lay.x_m - lay.x_n;
        let fwd = (lay.x_m - g.x_cg_fwd) / b;
        let aft = (lay.x_m - g.x_cg_aft) / b;
        if fwd > 0.20 {
            let b_fwd = (lay.x_m - g.x_cg_fwd) / 0.19;
            let b_aft = (lay.x_m - g.x_cg_aft) / 0.06;
            let xn = (lay.x_m - b_fwd.min(b_aft).max(b))
                .max(g.fuselage.x_start() + NOSE_GEAR_MIN_X)
                .min(lay.x_n);
            if xn < lay.x_n - 1e-6 {
                fixes.push(GearFix {
                    change: "Move the nose gear forward".into(),
                    from: lay.x_n,
                    to: xn,
                    unit: "m".into(),
                    reason: "nose load at the forward CG".into(),
                });
                lay.x_n = xn;
            }
            // Still over 20 %: main gear forward, if the tipback angle allows it.
            let b = lay.x_m - lay.x_n;
            if (lay.x_m - g.x_cg_fwd) / b > 0.20 {
                let cap = (g.x_cg_fwd - 0.19 * lay.x_n) / 0.81;
                let floor = (g.x_cg_aft - 0.06 * lay.x_n) / 0.94;
                let tip_floor = g.x_cg_aft + hcg(&lay) * c.tipback_required_deg.to_radians().tan();
                let nx = cap.max(floor).max(tip_floor).min(lay.x_m);
                // Only when it cures the forward load, or when the nose gear is already as far forward
                // as the fuselage allows (then the window cannot be met and the smallest forward load
                // is the best placement): a partial move otherwise just costs nose-wheel traction.
                let cures = (nx - g.x_cg_fwd) / (nx - lay.x_n) <= 0.20 + 1e-9;
                let nose_at_limit = lay.x_n <= g.fuselage.x_start() + NOSE_GEAR_MIN_X + 1e-6;
                if nx < lay.x_m - 1e-6 && (cures || nose_at_limit) {
                    fixes.push(GearFix {
                        change: "Move the main gear forward".into(),
                        from: lay.x_m,
                        to: nx,
                        unit: "m".into(),
                        reason: "nose load at the forward CG".into(),
                    });
                    lay.x_m = nx;
                }
            }
        } else if aft < 0.05 {
            let nx = (g.x_cg_aft - 0.06 * lay.x_n) / 0.94;
            if nx > lay.x_m + 1e-6 {
                fixes.push(GearFix {
                    change: "Move the main gear aft".into(),
                    from: lay.x_m,
                    to: nx,
                    unit: "m".into(),
                    reason: "nose load at the aft CG".into(),
                });
                lay.x_m = nx;
            }
        }
        // 4. Overturn and lateral stability: widen the track.
        let c2 = evaluate(&lay, g, &cl);
        let lat_fail = c2.items.iter().any(|i| !i.pass && i.group == "Stability");
        if lat_fail {
            let hc = hcg(&lay);
            let bb = lay.x_m - lay.x_n;
            let a = g.x_cg_aft - lay.x_n;
            let d0 = hc / 63.0f64.to_radians().tan();
            let y_ot = if a > d0 {
                d0 * bb / (a * a - d0 * d0).sqrt()
            } else {
                lay.y_m
            };
            let y_lat = hc * 25.0f64.to_radians().tan();
            let y_v = hc * (10.0f64 * 10.0 / (9.81 * 30.0));
            let want = y_ot.max(y_lat).max(y_v) * 1.01;
            let cap = ((1.0 + TRACK_GROWTH_MAX) * y0).min(0.5 * semi);
            let ny = want.min(cap);
            if ny > lay.y_m + 1e-6 {
                fixes.push(GearFix {
                    change: "Widen the track".into(),
                    from: 2.0 * lay.y_m,
                    to: 2.0 * ny,
                    unit: "m".into(),
                    reason: "overturn and lateral stability".into(),
                });
                lay.y_m = ny;
            }
        }
        c = evaluate(&lay, g, &cl);
        if (lay.h, lay.y_m, lay.x_m, lay.x_n) == before {
            break;
        }
    }
    mark_infeasible(&mut c, &lay, g);
    // Merge repeated steps of the same change into one line each.
    let mut merged: Vec<GearFix> = Vec::new();
    for f in fixes {
        if let Some(m) = merged
            .iter_mut()
            .find(|m| m.change == f.change && m.reason == f.reason)
        {
            m.to = f.to;
        } else {
            merged.push(f);
        }
    }
    for f in &merged {
        c.notes.push(format!(
            "Gear fix: {} from {:.2} to {:.2} {} ({}).",
            f.change.to_lowercase(),
            f.from,
            f.to,
            f.unit,
            f.reason
        ));
    }
    c.fixes = merged;
    GearResult {
        legs: legs(&lay, g),
        check: c,
    }
}
