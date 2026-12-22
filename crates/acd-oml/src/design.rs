//! Automatic layout: from the sizing result to a complete airframe (surfaces, bodies, rotors,
//! gear, masses) with the wing placed so the aft-most centre of gravity meets the static margin.
//!
//! Methods: Raymer ch. 4-6 and 11 (fuselage length Table 6.3, tail volume Table 6.4 and Eqs. 6.28
//! and 6.29, tire Table 11.1), ch. 7 and 10 (fuel volume, 85 % / 92 % usable), ch. 16 (static
//! margin); Roskam Parts II-IV; Torenbeek ch. 7 and 10; Munk apparent-mass fuselage moment.

use crate::arearule;
use crate::gear::{self, GearCheck, GearInput};
use crate::inputs::*;
use crate::layouts;
use crate::model::*;
use crate::prop::{self, EngineSpec};
use crate::wing::{self, WingParams};
use acd_core::layout::{LayoutKind, LiftSystem};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub group: String,
    pub name: String,
    pub value: f64,
    pub unit: String,
    pub source: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct CgCase {
    pub name: String,
    pub mass: f64,
    pub x_cg: f64,
    /// Static margin in fractions of wing MAC (positive stable).
    pub static_margin: f64,
    /// CG position in % of wing MAC from its leading edge.
    pub pct_mac: f64,
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct Stability {
    pub x_np: f64,
    pub mac: f64,
    pub x_mac_le: f64,
    pub x_cg_fwd: f64,
    pub x_cg_aft: f64,
    pub target_margin: f64,
    pub margin_aft: f64,
    pub margin_fwd: f64,
    pub cl_alpha_wing: f64,
    pub tail_volume_h: f64,
    pub tail_volume_v: f64,
    pub tail_arm: f64,
    pub fuselage_moment_shift: f64,
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct FuelCheck {
    pub required_m3: f64,
    pub wing_m3: f64,
    pub fuselage_m3: f64,
    pub wing_capacity_m3: f64,
    pub fuselage_capacity_m3: f64,
    pub ok: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub lines: Vec<Line>,
    pub notes: Vec<String>,
    pub cg_cases: Vec<CgCase>,
    pub stability: Stability,
    pub fuel: FuelCheck,
    pub gear: GearCheck,
    pub area_rule: Option<arearule::AreaRuleResult>,
    pub extents: (f64, f64, f64),
    pub wing_airfoil: String,
}

#[derive(Clone, Debug)]
pub struct Design {
    pub inputs: OmlInputs,
    pub airframe: Airframe,
    pub report: Report,
}

struct Ctx<'a> {
    inp: &'a OmlInputs,
    wp: WingParams,
    wing_pos: WingPos,
    tail: TailKind,
    eng: EngineSpec,
    /// Area of the main wing (the total minus any canard / front wing).
    s_wing: f64,
    s_front: f64,
    fuse: FusePlan,
    fuel_density: f64,
    wing_tank_m3: f64,
    sm_target: f64,
    n_vt: u32,
    notes: Vec<String>,
    /// Main and nose gear x from the previous pass (the gear depends on the CG, which depends on the gear).
    gear_hint: Option<(f64, f64)>,
    /// Blended wing body planform (layouts.rs).
    bwb: Option<layouts::BwbPlan>,
    /// Rotors from `[oml.rotorcraft]` (rotors.rs).
    rc: Option<crate::rotors::RotorPlan>,
}

#[derive(Clone, Debug)]
struct FusePlan {
    len: f64,
    w: f64,
    h: f64,
    n: f64,
    nose_len: f64,
    tail_len: f64,
    end_ratio_w: f64,
    end_ratio_h: f64,
    p_nose: f64,
    q_tail: f64,
    upsweep: f64,
    comps: Vec<Compartment>,
    fuselage_fuel_m3: f64,
    engine_x0: f64,
    boom: bool,
}

const G: f64 = 9.80665;

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn fuse_shape(
    inp: &OmlInputs,
    eng: &EngineSpec,
    vfus_fuel: f64,
    vpay: f64,
    ncrew: u32,
    nseat: u32,
) -> FusePlan {
    let cls = inp.class;
    let o = &inp.overrides;
    let (a, c) = cls.fuselage_length_fit();
    let l_stat = a * inp.w0.powf(c);
    let mut l = o.fuselage_length.unwrap_or(l_stat);
    let fineness = o.fineness.unwrap_or(cls.fineness());
    let buried = eng.mount == EngineMount::Buried;
    let nose_engine = eng.mount == EngineMount::Nose;
    let (nose_f, tail_f, end_r, p_nose, q_tail, upsweep) = match cls {
        AircraftClass::JetFighter => (0.26, 0.10, 0.55, 0.85, 1.3, 0.05),
        AircraftClass::JetTrainer => (0.24, 0.12, 0.45, 0.8, 1.3, 0.08),
        AircraftClass::JetTransport => (0.12, 0.27, 0.04, 0.6, 1.0, 0.30),
        AircraftClass::MilCargoBomber => (0.11, 0.22, 0.12, 0.6, 1.0, 0.35),
        AircraftClass::TwinTurboprop => (0.13, 0.26, 0.05, 0.6, 1.0, 0.28),
        AircraftClass::Sailplane => (0.18, 0.50, 0.03, 0.6, 1.3, 0.05),
        AircraftClass::UavMale | AircraftClass::UavHale => (0.18, 0.32, 0.05, 0.6, 1.3, 0.10),
        AircraftClass::UavTactical => (0.16, 0.30, 0.06, 0.6, 1.2, 0.10),
        _ => (0.17, 0.38, 0.06, 0.55, 1.2, 0.20),
    };
    // Equivalent diameter from fineness; refined after the required lengths are known.
    let mut d_eq = l / fineness;
    let (mut w, mut h);
    let mut plan_len = l;
    let mut comps: Vec<Compartment> = Vec::new();
    for _ in 0..12 {
        let sq = if cls.is_fighter_like() { 1.0 } else { 0.97 };
        w = d_eq * sq;
        h = d_eq * if cls.is_fighter_like() { 1.08 } else { 1.03 };
        let n_exp = if cls.is_fighter_like() { 2.3 } else { 2.0 };
        if buried {
            let pairs = if eng.n >= 2 { eng.n as f64 } else { 1.0 };
            w = w.max(pairs * 1.15 * eng.diameter);
            h = h.max(1.15 * eng.diameter);
        }
        let a0 = superellipse_area(w, h, n_exp);
        // Compartments from the nose.
        let nose_len = nose_f * plan_len;
        let radome = if cls.is_fighter_like() {
            0.9 * d_eq
        } else if nose_engine {
            eng.length + 0.3
        } else {
            0.4 * d_eq
        };
        let cockpit = if ncrew == 0 {
            0.0
        } else if cls.is_fighter_like() {
            2.3 + 0.9 * (ncrew as f64 - 1.0)
        } else if matches!(
            cls,
            AircraftClass::JetTransport
                | AircraftClass::MilCargoBomber
                | AircraftClass::TwinTurboprop
        ) {
            3.2
        } else {
            let seats = (nseat + ncrew).max(2) as f64;
            0.6 + 0.9 * (seats / 2.0).ceil()
        };
        let pay_len = if vpay > 0.0 { vpay / (0.62 * a0) } else { 0.0 };
        let fuel_len = if vfus_fuel > 0.0 {
            vfus_fuel / (0.60 * a0)
        } else {
            0.0
        };
        let eng_len = if buried { eng.length + 0.3 } else { 0.0 };
        let tail_len = if buried {
            0.5 * eng.length.max(0.3 * plan_len * tail_f)
        } else {
            tail_f * plan_len
        };
        let req = radome + cockpit + pay_len + fuel_len + eng_len + tail_len;
        let slack = plan_len - req;
        if slack < 0.0 {
            plan_len = req * 1.02;
            d_eq = (o
                .fuselage_length
                .map(|_| d_eq)
                .unwrap_or(plan_len / fineness))
            .max(d_eq);
            continue;
        }
        // Slack: cabin/centre section grows (transports, cargo), systems volume (others).
        let (pay_len2, sys_len) = if matches!(
            cls,
            AircraftClass::JetTransport
                | AircraftClass::MilCargoBomber
                | AircraftClass::TwinTurboprop
                | AircraftClass::GaTwin
                | AircraftClass::GaSingle
        ) && vpay > 0.0
        {
            (pay_len + slack, 0.0)
        } else {
            (pay_len, slack)
        };
        let mut x = 0.0;
        comps.clear();
        let mut push = |name: &str, len: f64, vol: f64, x: &mut f64| {
            if len > 1e-6 {
                comps.push(Compartment {
                    name: name.into(),
                    x0: *x,
                    x1: *x + len,
                    volume: vol,
                });
                *x += len;
            }
        };
        push(
            if nose_engine {
                "Engine & spinner"
            } else {
                "Radome & avionics"
            },
            radome,
            0.0,
            &mut x,
        );
        push(
            if ncrew > 0 {
                "Cockpit"
            } else {
                "Mission avionics"
            },
            cockpit,
            0.0,
            &mut x,
        );
        push("Payload bay", pay_len2, vpay, &mut x);
        push("Systems & free volume", sys_len, 0.0, &mut x);
        push("Fuselage fuel tank", fuel_len, vfus_fuel, &mut x);
        let engine_x0 = x;
        push("Engine bay", eng_len, 0.0, &mut x);
        push("Tail cone", tail_len, 0.0, &mut x);
        let end_w;
        let end_h;
        if buried {
            let nz = 0.85 * eng.diameter * if eng.n >= 2 { eng.n as f64 * 1.05 } else { 1.0 };
            end_w = (nz / w).clamp(0.2, 1.0);
            end_h = (0.85 * eng.diameter / h).clamp(0.2, 1.0);
        } else {
            end_w = end_r;
            end_h = end_r;
        }
        return FusePlan {
            len: plan_len,
            w,
            h,
            n: n_exp,
            nose_len,
            tail_len,
            end_ratio_w: end_w,
            end_ratio_h: end_h,
            p_nose,
            q_tail,
            upsweep,
            comps,
            fuselage_fuel_m3: vfus_fuel,
            engine_x0,
            boom: false,
        };
    }
    l = plan_len;
    FusePlan {
        len: l,
        w: d_eq,
        h: d_eq,
        n: 2.0,
        nose_len: nose_f * l,
        tail_len: tail_f * l,
        end_ratio_w: end_r,
        end_ratio_h: end_r,
        p_nose,
        q_tail,
        upsweep,
        comps,
        fuselage_fuel_m3: vfus_fuel,
        engine_x0: 0.0,
        boom: false,
    }
}

fn fuselage_body(fp: &FusePlan, name: &str) -> Body {
    let n = 60;
    let mut sections = Vec::new();
    for i in 0..=n {
        // Cosine clustering near both ends where curvature is high.
        let t = 0.5 * (1.0 - (std::f64::consts::PI * i as f64 / n as f64).cos());
        let x = t * fp.len;
        let (fw, fh, zc);
        if x < fp.nose_len {
            let xi = x / fp.nose_len;
            let f = (xi.powf(fp.p_nose)).max(0.02);
            fw = f;
            fh = f;
            zc = -0.10 * fp.h * (1.0 - xi).powf(1.5);
        } else if x > fp.len - fp.tail_len {
            let eta = ((x - (fp.len - fp.tail_len)) / fp.tail_len).clamp(0.0, 1.0);
            let g = (1.0 - eta).powf(fp.q_tail);
            fw = fp.end_ratio_w + (1.0 - fp.end_ratio_w) * g;
            fh = fp.end_ratio_h + (1.0 - fp.end_ratio_h) * g;
            zc = fp.upsweep * fp.h * eta.powf(1.7);
        } else {
            fw = 1.0;
            fh = 1.0;
            zc = 0.0;
        }
        sections.push(BodySection {
            x,
            width: fp.w * fw,
            height: fp.h * fh,
            zc,
            n: lerp(2.0, fp.n, fw.min(1.0)),
        });
    }
    Body {
        name: name.into(),
        role: BodyRole::Fuselage,
        y: 0.0,
        symmetric: false,
        sections,
    }
}

/// Usable wing fuel volume (m3): box between 15 % and 65 % chord, 90 % of local thickness, from the
/// fuselage side to 85 % semi-span, times 0.85 usable (Raymer ch. 10 rule of thumb).
pub(crate) fn wing_tank_volume(wing: &Surface, y0: f64) -> f64 {
    let y1 = 0.85 * wing.semi_span();
    if y1 <= y0 {
        return 0.0;
    }
    let n = 100;
    let mut v = 0.0;
    for i in 0..n {
        let y = y0 + (i as f64 + 0.5) / n as f64 * (y1 - y0);
        let c = wing.chord_at(y);
        let t = wing.interp(y, |s| s.tc) * c;
        v += 0.5 * c * 0.9 * t * (y1 - y0) / n as f64;
    }
    2.0 * v * 0.85
}

fn wing_z(fp: &FusePlan, body: &Body, x: f64, pos: WingPos) -> f64 {
    let s = body.at(x);
    let h = if s.height > 0.0 { s.height } else { fp.h };
    s.zc + match pos {
        WingPos::High => 0.30 * h,
        WingPos::Mid => 0.0,
        WingPos::Low => -0.32 * h,
        WingPos::Shoulder => 0.42 * h,
        // Above the fuselage on a pylon: the wing sits about one body height over the centreline.
        WingPos::Parasol => 0.95 * h,
    }
}

/// Smallest front-surface share of the wing area the design pass may fall back to for a canard or
/// tandem layout (engineering choice: below about a tenth the front surface is a trim tab).
const FRONT_FRACTION_MIN: f64 = 0.10;
/// Largest stretch of the fuselage (tail boom) the design pass may apply to reach the static margin
/// target, as a multiple of the class-table length (engineering choice).
const FUSELAGE_STRETCH_MAX: f64 = 3.0;

/// True when the layout positions the wing by the static-margin bisection and the margin target was
/// missed with the wing at its limit.
fn margin_missed(d: &Design) -> bool {
    d.report
        .notes
        .iter()
        .any(|n| n.starts_with("Static margin below the target"))
}

/// Bisect `p` in `[from, to]` (`ok` becomes true towards `to`) for the value nearest `from` that
/// satisfies `ok`. `None` when `to` does not either.
fn search_margin(
    inp: &OmlInputs,
    from: f64,
    to: f64,
    set: &dyn Fn(&mut OmlInputs, f64),
    ok: &dyn Fn(&Design) -> bool,
) -> Option<(f64, Design)> {
    let run = |p: f64| {
        let mut i = inp.clone();
        set(&mut i, p);
        design_once(&i)
    };
    let d_to = run(to);
    if !ok(&d_to) {
        return None;
    }
    let (mut bad, mut good, mut best) = (from, to, d_to);
    for _ in 0..12 {
        let mid = 0.5 * (bad + good);
        let d = run(mid);
        if ok(&d) {
            good = mid;
            best = d;
        } else {
            bad = mid;
        }
    }
    Some((good, best))
}

/// Design the airframe. When the static-margin target cannot be reached with the class-table
/// layout (a canard or tandem front surface that is too large for the CG, or a fuselage too short
/// for a tail arm), the front-surface share, then the fuselage length, is adjusted and noted. If
/// nothing reaches the target the class-table design is returned with its note.
pub fn design(inp: &OmlInputs) -> Design {
    let d = design_auto(inp);
    match &inp.configuration {
        Some(c) => {
            let mut d = crate::config::apply(d, c);
            let o = &inp.overrides;
            if inp.layout != LayoutKind::Conventional
                || o.wing_position.is_some()
                || o.tail.is_some()
                || o.engine_mount.is_some()
            {
                d.report.notes.push(
                    "The drawing and exports follow the [configuration] components, which may not show the chosen arrangement, wing position, tail or engine mount. Remove [configuration] to draw the automatic layout for those choices."
                        .into(),
                );
            }
            d
        }
        None => d,
    }
}

fn design_auto(inp: &OmlInputs) -> Design {
    let d = design_once(inp);
    if !margin_missed(&d) {
        return d;
    }
    let o = &inp.overrides;
    let front_layout = matches!(
        inp.layout,
        LayoutKind::Canard | LayoutKind::ThreeSurface | LayoutKind::TandemWing
    );
    let tail_layout = !matches!(
        inp.layout,
        LayoutKind::FlyingWing
            | LayoutKind::BlendedWingBody
            | LayoutKind::JoinedWing
            | LayoutKind::BoxWing
    );
    let l0 = d.airframe.fuselage().map(|f| f.length()).unwrap_or(0.0);
    let finish = |mut r: Design, note: String| {
        r.inputs = inp.clone();
        r.report.notes.push(note);
        r
    };
    let mut front_floor: Option<f64> = None;
    if front_layout && o.front_area_fraction.is_none() {
        let f0 = if matches!(inp.layout, LayoutKind::Canard | LayoutKind::ThreeSurface) {
            0.20
        } else {
            0.5
        };
        let set = |i: &mut OmlInputs, p: f64| i.overrides.front_area_fraction = Some(p);
        // First the largest share that reaches the margin and also passes the gear table (a smaller
        // front surface moves the airplane forward on the gear and narrows the CG range), then the
        // largest share that reaches the margin.
        let both = |d: &Design| !margin_missed(d) && d.report.gear.ok;
        let margin_only = |d: &Design| !margin_missed(d);
        for (ok, why) in [
            (
                &both as &dyn Fn(&Design) -> bool,
                " and the gear table passes",
            ),
            (&margin_only, ""),
        ] {
            if let Some((f, r)) = search_margin(inp, f0, FRONT_FRACTION_MIN, &set, ok) {
                return finish(
                    r,
                    format!(
                        "Static margin: the front surface share was reduced from {:.0} % to {:.0} % of the wing area so that the target is reached{why} (the class-table share puts the neutral point ahead of the aft CG); engineering choice, lower limit {:.0} %.",
                        100.0 * f0,
                        100.0 * f,
                        100.0 * FRONT_FRACTION_MIN
                    ),
                );
            }
        }
        front_floor = Some(FRONT_FRACTION_MIN);
    }
    if tail_layout && o.fuselage_length.is_none() && l0 > 0.0 {
        let set = move |i: &mut OmlInputs, k: f64| {
            i.overrides.fuselage_length = Some(k * l0);
            if let Some(f) = front_floor {
                i.overrides.front_area_fraction = Some(f);
            }
        };
        if let Some((k, r)) =
            search_margin(inp, 1.0, FUSELAGE_STRETCH_MAX, &set, &|d| !margin_missed(d))
        {
            let mut note = format!(
                "Static margin: the fuselage (tail boom) was lengthened from {:.2} to {:.2} m to reach the target (the class-table length leaves too short a tail arm); engineering limit {:.0}x.",
                l0,
                k * l0,
                FUSELAGE_STRETCH_MAX
            );
            if let Some(f) = front_floor {
                note.push_str(&format!(
                    " The front surface share was also reduced to {:.0} %.",
                    100.0 * f
                ));
            }
            return finish(r, note);
        }
    }
    let mut d = d;
    d.report.notes.push(
        "Static margin: the target cannot be reached by moving the wing, resizing the front surface or stretching the fuselage within the limits (3x length); the class-table design is kept. Move mass aft, enlarge the tail or lengthen the fuselage by hand."
            .into(),
    );
    d
}

fn design_once(inp: &OmlInputs) -> Design {
    let o = &inp.overrides;
    let mut notes: Vec<String> = Vec::new();
    let cls = inp.class;
    let wing_pos = o.wing_position.unwrap_or(match cls {
        AircraftClass::MilCargoBomber
        | AircraftClass::Agricultural
        | AircraftClass::UavTactical => WingPos::High,
        AircraftClass::JetFighter | AircraftClass::JetTrainer => WingPos::Mid,
        AircraftClass::JetTransport => WingPos::Low,
        AircraftClass::TwinTurboprop => WingPos::High,
        AircraftClass::GaSingle => WingPos::Low,
        AircraftClass::Sailplane => WingPos::Mid,
        _ => WingPos::Low,
    });
    let layout = inp.layout;
    let wing_pos = layouts::default_wing_pos(layout, wing_pos);
    let front_frac = match layout {
        LayoutKind::Canard | LayoutKind::ThreeSurface => o.front_area_fraction.unwrap_or(0.20),
        LayoutKind::TandemWing | LayoutKind::JoinedWing | LayoutKind::BoxWing => {
            o.front_area_fraction.unwrap_or(0.5)
        }
        _ => 0.0,
    };
    let s_front = inp.wing_area * front_frac;
    let s_wing = inp.wing_area - s_front;
    let mut wp = wing::select(inp, s_wing, wing_pos);
    layouts::adjust_wing_params(layout, &mut wp, o.aspect_ratio.is_some());
    // Rotors fix the minimum span of a tiltrotor.
    let tilt = inp.lift_system == LiftSystem::Tiltrotor;
    let lift_plus = inp.lift_system == LiftSystem::LiftPlusCruise;
    let n_rot = o.n_rotors.unwrap_or(if tilt {
        2
    } else if lift_plus {
        4
    } else {
        0
    });
    let rotor_r = if n_rot > 0 {
        (inp.w0 * G / inp.disk_loading / (n_rot as f64 * std::f64::consts::PI)).sqrt()
    } else {
        0.0
    };
    if layout == LayoutKind::FlyingWing {
        wp.twist_deg = o.twist_deg.unwrap_or(-4.0);
    }
    let tail = o.tail.unwrap_or(match layout {
        LayoutKind::FlyingWing
        | LayoutKind::BlendedWingBody
        | LayoutKind::Canard
        | LayoutKind::TandemWing
        | LayoutKind::JoinedWing
        | LayoutKind::BoxWing => TailKind::None,
        LayoutKind::TwinBoom => TailKind::TwinFin,
        _ => {
            if cls == AircraftClass::JetTransport && inp.w0 < 30_000.0 {
                TailKind::TTail
            } else {
                TailKind::Conventional
            }
        }
    });
    let semi_guess = (wp.area * wp.aspect_ratio).sqrt() / 2.0;
    let eng = prop::size(inp, semi_guess);
    let mut notes_eng = eng.notes.clone();
    notes.append(&mut notes_eng);

    // Fuel: wing tank first, rest in the fuselage.
    let fuel_density = match inp.propulsion {
        PropKind::Prop { power, .. }
            if power < 600_000.0
                && matches!(
                    cls,
                    AircraftClass::GaSingle
                        | AircraftClass::GaTwin
                        | AircraftClass::Homebuilt
                        | AircraftClass::Agricultural
                ) =>
        {
            720.0
        }
        _ => 800.0,
    };
    let probe = wing::trapezoid(
        "w",
        SurfaceRole::Wing,
        wp.area,
        wp.aspect_ratio,
        wp.taper,
        wp.sweep_c4_deg,
        wp.tc_mean,
        wp.twist_deg,
        wp.dihedral_deg,
        wp.camber,
        wp.camber_pos,
        [0.0; 3],
    );
    let a_l = cls.fuselage_length_fit();
    let d_probe = o.fuselage_length.unwrap_or(a_l.0 * inp.w0.powf(a_l.1))
        / o.fineness.unwrap_or(cls.fineness());
    let wing_cap = wing_tank_volume(&probe, d_probe / 2.0);
    let v_fuel = inp.fuel_mass / fuel_density * 1.03; // 3 % expansion volume (Raymer ch. 10)
    let v_wing = v_fuel.min(wing_cap);
    let v_fus_net = (v_fuel - v_wing).max(0.0);
    let v_fus_gross = v_fus_net / 0.92;
    // Payload: crew in the cockpit, the rest in the bay (fighters carry it externally).
    let crew = o.crew.unwrap_or(match cls {
        c if c.is_uav() => 0,
        AircraftClass::JetFighter => 1,
        AircraftClass::JetTrainer
        | AircraftClass::GaTwin
        | AircraftClass::JetTransport
        | AircraftClass::TwinTurboprop
        | AircraftClass::MilCargoBomber => 2,
        _ => 1,
    });
    let crew_mass = (crew as f64 * 95.0).min(inp.payload_mass);
    let cargo_mass = (inp.payload_mass - crew_mass).max(0.0);
    let dens = o.payload_density.unwrap_or(match cls {
        AircraftClass::JetTransport
        | AircraftClass::TwinTurboprop
        | AircraftClass::GaTwin
        | AircraftClass::GaSingle => 115.0,
        AircraftClass::MilCargoBomber => 170.0,
        AircraftClass::UavTactical | AircraftClass::UavMale | AircraftClass::UavHale => 250.0,
        _ => 300.0,
    });
    let external = cls.is_fighter_like();
    let vpay = if external { 0.0 } else { cargo_mass / dens };
    let nseat = o.passengers.unwrap_or(0);
    let mut fuse = fuse_shape(inp, &eng, v_fus_gross, vpay, crew, nseat);
    if tail == TailKind::TwinFin && layout == LayoutKind::TwinBoom {
        fuse.boom = true;
    }
    let bwb = if layouts::is_bwb(layout) {
        // Gross cabin, bay and fuselage-fuel volume with 62 % / 60 % packing (as in fuse_shape) and
        // 15 % for flight deck and systems.
        let v_pod = 1.15 * (vpay / 0.62 + v_fus_gross / 0.60);
        let plan = layouts::bwb_plan(&wp, s_wing, v_pod);
        wp.aspect_ratio = plan.aspect_ratio;
        let k = plan.pod.len / fuse.len;
        fuse.len *= k;
        fuse.nose_len *= k;
        fuse.tail_len *= k;
        fuse.engine_x0 *= k;
        for c in fuse.comps.iter_mut() {
            c.x0 *= k;
            c.x1 *= k;
        }
        (fuse.w, fuse.h, fuse.n) = (plan.pod.w, plan.pod.h, plan.pod.n);
        notes.extend(plan.notes());
        Some(plan)
    } else {
        None
    };
    let sm_target = o.static_margin.unwrap_or(match cls {
        AircraftClass::JetFighter => 0.05,
        AircraftClass::GaSingle | AircraftClass::GaTwin => 0.12,
        _ => 0.10,
    });
    let n_vt = o.n_vertical_tails.unwrap_or(match (tail, cls) {
        (TailKind::TwinFin, _) => 2,
        (_, AircraftClass::JetFighter) if eng.n >= 2 => 2,
        _ => 1,
    });
    let rc = match &o.rotorcraft {
        Some(p) => match crate::rotors::RotorPlan::new(p) {
            Ok(plan) => Some(plan),
            Err(e) => {
                notes.push(format!(
                    "{e}; the rotors come from the class tables instead."
                ));
                None
            }
        },
        None => None,
    };
    let mut ctx = Ctx {
        inp,
        wp,
        wing_pos,
        tail,
        eng,
        s_wing,
        s_front,
        fuse,
        fuel_density,
        wing_tank_m3: wing_cap,
        sm_target,
        n_vt,
        notes: notes.clone(),
        gear_hint: None,
        bwb,
        rc,
    };
    let _ = (n_rot, rotor_r);

    let l = ctx.fuse.len;
    // The area rule waists the fuselage after assembly and moves the neutral point a little, so
    // the wing bisection below evaluates the airframe with the waist already applied.
    let area_rule_on = o.area_rule.unwrap_or(inp.mach_max >= 0.95);
    let build = |ctx: &Ctx, xw: f64| -> (Built, Option<arearule::AreaRuleResult>) {
        let mut b = assemble(ctx, xw);
        let r = area_rule_on.then(|| arearule::apply(&mut b.airframe, inp.wing_area));
        (b, r)
    };
    let mut xw = 0.4 * l;
    let (mut flo, mut fhi) = (0.0, 0.0);
    for _pass in 0..4 {
        let (mut lo, mut hi) = layouts::xw_range(layout, l).unwrap_or((0.12 * l, 0.80 * l));
        let ctx_ref = &ctx;
        let eval = |xw: f64| -> f64 {
            let (b, _) = build(ctx_ref, xw);
            metrics(ctx_ref, &b.airframe, &b).margin_aft - ctx_ref.sm_target
        };
        flo = eval(lo);
        fhi = eval(hi);
        xw = if flo >= 0.0 {
            lo
        } else if fhi <= 0.0 {
            hi
        } else {
            for _ in 0..50 {
                let mid = 0.5 * (lo + hi);
                if eval(mid) < 0.0 {
                    lo = mid
                } else {
                    hi = mid
                }
            }
            0.5 * (lo + hi)
        };
        // Gear for this wing position, to feed the next pass.
        let (b, _) = build(&ctx, xw);
        let m = metrics(&ctx, &b.airframe, &b);
        let fus = b.airframe.fuselage().unwrap().clone();
        let legs = gear::design(
            &GearInput {
                class: cls,
                w0: inp.w0,
                x_cg_aft: m.stab.x_cg_aft,
                x_cg_fwd: m.stab.x_cg_fwd,
                z_cg: b.airframe.cg()[2],
                fuselage: &fus,
                lowest: None,
                taildragger: o.taildragger.unwrap_or(false),
            },
            &b.airframe,
        )
        .legs;
        let new_hint = (legs[1].wheel[0], legs[0].wheel[0]);
        let done = ctx
            .gear_hint
            .map(|h| (h.0 - new_hint.0).abs() < 1e-4)
            .unwrap_or(false);
        ctx.gear_hint = Some(new_hint);
        if done {
            break;
        }
    }
    let (mut built, ar_applied) = build(&ctx, xw);
    let mut notes = ctx.notes.clone();
    notes.extend(built.layout_notes.iter().cloned());
    if flo >= 0.0 {
        notes.push("Static margin exceeds the target even with the wing at its forward limit (12 % of the fuselage length).".into());
    }
    if fhi <= 0.0 {
        notes.push("Static margin below the target even with the wing at its aft limit (80 % of the fuselage length): enlarge the tail or move mass aft.".into());
    }
    // Area rule for transonic and supersonic designs.
    let ar_result =
        Some(ar_applied.unwrap_or_else(|| arearule::analyze(&built.airframe, inp.wing_area)));
    let m = metrics(&ctx, &built.airframe, &built);
    // Landing gear (needs the CG range).
    let fus = built.airframe.fuselage().unwrap().clone();
    let gres = gear::design(
        &GearInput {
            class: cls,
            w0: inp.w0,
            x_cg_aft: m.stab.x_cg_aft,
            x_cg_fwd: m.stab.x_cg_fwd,
            z_cg: built.airframe.cg()[2],
            fuselage: &fus,
            lowest: None,
            taildragger: o.taildragger.unwrap_or(false),
        },
        &built.airframe,
    );
    let (legs, gcheck) = (gres.legs, gres.check);
    built.airframe.ground_z = -gcheck.height;
    built.airframe.gear = legs;
    let m = metrics(&ctx, &built.airframe, &built);

    let fuel = FuelCheck {
        required_m3: v_fuel,
        wing_m3: v_wing,
        fuselage_m3: v_fus_net,
        wing_capacity_m3: wing_cap,
        fuselage_capacity_m3: ctx
            .fuse
            .comps
            .iter()
            .find(|c| c.name == "Fuselage fuel tank")
            .map(|c| c.volume * 0.92)
            .unwrap_or(0.0),
        ok: true,
    };
    let rpt = build_report(&ctx, &built, &m, fuel, gcheck, ar_result, &mut notes, xw);
    Design {
        inputs: inp.clone(),
        airframe: built.airframe,
        report: rpt,
    }
}

struct Built {
    airframe: Airframe,
    /// Aerodynamic data needed by the stability calculation.
    surfaces_a: Vec<(f64, f64, f64)>, // (a*S/Sref, x_ac, kind)
    /// Notes from the layout builders (layouts.rs).
    layout_notes: Vec<String>,
}

struct Metrics {
    stab: Stability,
    cases: Vec<CgCase>,
    margin_aft: f64,
}

fn assemble(ctx: &Ctx, xw: f64) -> Built {
    let inp = ctx.inp;
    let o = &inp.overrides;
    let wp = &ctx.wp;
    let fp = &ctx.fuse;
    let mut af = Airframe {
        name: inp.name.clone(),
        ..Default::default()
    };
    let body = fuselage_body(fp, "Fuselage");
    let l = fp.len;
    let cls = inp.class;
    let layout = inp.layout;
    let zw = wing_z(fp, &body, xw + 0.5 * 1.0, ctx.wing_pos);

    // Main wing (or flying wing).
    let mut wing = wing::trapezoid(
        "Wing",
        SurfaceRole::Wing,
        ctx.s_wing,
        wp.aspect_ratio,
        wp.taper,
        wp.sweep_c4_deg,
        wp.tc_mean,
        wp.twist_deg,
        wp.dihedral_deg,
        wp.camber,
        wp.camber_pos,
        [xw, 0.0, zw],
    );
    wing.incidence_deg = wp.incidence_deg;
    if let Some(p) = &ctx.bwb {
        wing = p.wing([xw, 0.0, zw]);
    }
    let mac_w = wing.mac();
    let x_ac_w = wing.x_ac();
    let sref = inp.wing_area;
    let cref = mac_w.0;
    let a_w = wing::cl_alpha(wp.aspect_ratio, inp.mach.min(0.85), wp.sweep_c4_deg);
    let mut surfaces_a: Vec<(f64, f64, f64)> = vec![(a_w * ctx.s_wing / sref, x_ac_w, 0.0)];
    let eps_slope = 2.0 * a_w / (std::f64::consts::PI * wp.aspect_ratio);
    let (cht, cvt) = (
        o.horizontal_tail_volume.unwrap_or(cls.tail_volume().0),
        o.vertical_tail_volume.unwrap_or(cls.tail_volume().1),
    );
    let tail_t = ctx.tail;
    let fighter = cls.is_fighter_like();
    let sweep_t = if wp.sweep_c4_deg > 5.0 {
        wp.sweep_c4_deg + 5.0
    } else {
        0.0
    };
    let tc_t = (0.9 * wp.tc_mean).max(0.06);
    let b_w = wing.span();
    let mut surfaces: Vec<Surface> = Vec::new();

    // Tail arm estimate: tail ac at the aft end of the fuselage.
    let mut s_ht = 0.0;
    let mut s_vt = 0.0;
    let mut l_t = 0.0;
    let tail_end = l - 0.02 * l;
    let mut ht_surf: Option<Surface> = None;
    let mut vt_surfs: Vec<Surface> = Vec::new();
    let twin_boom = fp.boom;
    // Moment arm iteration (tail size depends on arm, arm on tail root chord).
    let mut arm = (0.5 * l).max(1.0);
    for _ in 0..6 {
        s_ht = if matches!(tail_t, TailKind::None) {
            0.0
        } else {
            cht * cref * ctx.s_wing / arm
        };
        s_vt = match (layout, tail_t) {
            (LayoutKind::FlyingWing | LayoutKind::BlendedWingBody, _) => {
                cvt * b_w * ctx.s_wing
                    / (0.6 * mac_w.0 * 2.5)
                        .max(1.0)
                        .max(arm * 0.0 + 0.5 * wing.sections[0].chord)
            }
            _ => cvt * b_w * ctx.s_wing / arm,
        };
        if matches!(tail_t, TailKind::TTail) {
            s_ht *= 0.95;
            s_vt *= 0.95;
        } else if matches!(tail_t, TailKind::TwinFin) {
            s_ht *= 0.95;
        }
        let ar_ht = if fighter { 3.0 } else { 4.0 };
        let tap_ht = if fighter {
            0.3
        } else if matches!(tail_t, TailKind::TTail) {
            0.6
        } else {
            0.4
        };
        let (ar_vt, tap_vt) = if fighter {
            (1.2, 0.3)
        } else if matches!(tail_t, TailKind::TTail) {
            (1.0, 0.7)
        } else {
            (1.6, 0.4)
        };
        let sweep_v = if inp.mach >= 0.6 || fighter {
            38.0
        } else {
            20.0
        };
        let vs_each = s_vt / ctx.n_vt as f64;
        // Vertical tail root.
        let vt_probe = wing::fin(
            "Vertical tail",
            SurfaceRole::VerticalTail,
            vs_each,
            ar_vt,
            tap_vt,
            sweep_v,
            tc_t,
            [0.0; 3],
        );
        let cr_v = vt_probe.sections[0].chord;
        let x_vt_le = (if twin_boom { l } else { tail_end }) - cr_v;
        let z_vt = {
            let s = body.at((x_vt_le + 0.5 * cr_v).min(l - 0.01));
            s.zc + 0.3 * s.height
        };
        vt_surfs.clear();
        let y_fin = |i: u32| -> f64 {
            if ctx.n_vt == 1 {
                0.0
            } else if fighter {
                let s = body.at(x_vt_le.min(l - 0.01));
                (if i == 0 { 1.0 } else { -1.0 }) * 0.40 * s.width
            } else if twin_boom {
                (if i == 0 { 1.0 } else { -1.0 }) * 0.3 * b_w
            } else {
                (if i == 0 { 1.0 } else { -1.0 }) * 0.15 * b_w
            }
        };
        let rx = if twin_boom { 0.0 } else { 0.0 };
        let _ = rx;
        if !matches!(tail_t, TailKind::VTail | TailKind::None)
            || matches!(
                layout,
                LayoutKind::Canard
                    | LayoutKind::TandemWing
                    | LayoutKind::JoinedWing
                    | LayoutKind::BoxWing
            ) && !matches!(tail_t, TailKind::VTail)
        {
            for i in 0..ctx.n_vt {
                let mut f = wing::fin(
                    if ctx.n_vt > 1 {
                        if i == 0 {
                            "Vertical tail (right)"
                        } else {
                            "Vertical tail (left)"
                        }
                    } else {
                        "Vertical tail"
                    },
                    SurfaceRole::VerticalTail,
                    vs_each,
                    ar_vt,
                    tap_vt,
                    sweep_v,
                    tc_t,
                    [x_vt_le, y_fin(i), z_vt],
                );
                if fighter && ctx.n_vt == 2 {
                    f.cant_deg = if i == 0 { 0.0 } else { 0.0 };
                }
                vt_surfs.push(f);
            }
        }
        if matches!(layout, LayoutKind::FlyingWing | LayoutKind::BlendedWingBody) {
            vt_surfs.clear();
            let tip = wing.sections.last().unwrap().clone();
            let each = s_vt / 2.0;
            for (i, sg) in [1.0f64, -1.0].iter().enumerate() {
                let mut f = wing::fin(
                    if i == 0 { "Fin (right)" } else { "Fin (left)" },
                    SurfaceRole::VerticalTail,
                    each,
                    1.2,
                    0.5,
                    30.0,
                    tc_t,
                    [
                        xw + tip.x_le + tip.chord - 1.2 * (each / 1.2f64).sqrt().max(0.2),
                        sg * 0.80 * b_w / 2.0,
                        zw + 0.80 * b_w / 2.0 * wp.dihedral_deg.to_radians().tan(),
                    ],
                );
                f.sections.iter_mut().for_each(|s| s.z = 0.0);
                vt_surfs.push(f);
            }
        }
        // Horizontal tail.
        ht_surf = None;
        if s_ht > 0.0 && !matches!(tail_t, TailKind::VTail) {
            let probe = wing::trapezoid(
                "Horizontal tail",
                SurfaceRole::HorizontalTail,
                s_ht,
                ar_ht,
                tap_ht,
                sweep_t,
                tc_t,
                0.0,
                0.0,
                0.0,
                0.4,
                [0.0; 3],
            );
            let cr = probe.sections[0].chord;
            let (x_le, z) = if matches!(tail_t, TailKind::TTail) {
                let v = &vt_surfs[0];
                let tip = v.sections.last().unwrap();
                (
                    v.root_le[0] + tip.x_le + tip.chord - cr - 0.05 * cr,
                    v.root_le[2] + v.semi_span(),
                )
            } else if matches!(tail_t, TailKind::Cruciform) {
                // Part-way up the fin: 45 % of its height, on the fin's chord at that station.
                let v = &vt_surfs[0];
                let (f, tip) = (0.45, v.sections.last().unwrap());
                let chord_f = v.sections[0].chord * (1.0 - f) + tip.chord * f;
                (
                    v.root_le[0] + f * tip.x_le + chord_f - cr - 0.05 * cr,
                    v.root_le[2] + f * v.semi_span(),
                )
            } else if twin_boom {
                (l - cr, body.at(l - 0.01).zc + 0.15)
            } else {
                let s = body.at((tail_end - 0.5 * cr).min(l - 0.01));
                (tail_end - cr, s.zc + 0.1 * s.height)
            };
            let mut h = wing::trapezoid(
                "Horizontal tail",
                SurfaceRole::HorizontalTail,
                s_ht,
                ar_ht,
                tap_ht,
                sweep_t,
                tc_t,
                0.0,
                if matches!(tail_t, TailKind::TTail) {
                    0.0
                } else {
                    2.0
                },
                0.0,
                0.4,
                [x_le, 0.0, z],
            );
            h.incidence_deg = 0.0;
            arm = (h.x_ac() - x_ac_w).max(0.2 * l);
            ht_surf = Some(h);
        } else if !vt_surfs.is_empty() {
            let v = &vt_surfs[0];
            arm = (v.x_ac() - x_ac_w).max(0.2 * l);
        } else {
            arm = (0.5 * l).max(1.0);
        }
        l_t = arm;
    }
    let _ = l_t;
    // V-tail: one surface pair carrying both areas.
    if matches!(tail_t, TailKind::VTail) {
        let s_h = cht * cref * ctx.s_wing / arm;
        let s_v = cvt * b_w * ctx.s_wing / arm;
        let cant = (s_v / s_h).sqrt().atan().to_degrees();
        let area = s_h + s_v;
        let probe = wing::trapezoid(
            "V-tail",
            SurfaceRole::VTail,
            area,
            3.0,
            0.4,
            sweep_t.max(20.0),
            tc_t,
            0.0,
            0.0,
            0.0,
            0.4,
            [0.0; 3],
        );
        let cr = probe.sections[0].chord;
        let s = body.at((tail_end - 0.5 * cr).min(l - 0.01));
        let mut v = wing::trapezoid(
            "V-tail",
            SurfaceRole::VTail,
            area,
            3.0,
            0.4,
            sweep_t.max(20.0),
            tc_t,
            0.0,
            0.0,
            0.0,
            0.4,
            [tail_end - cr, 0.0, s.zc + 0.2 * s.height],
        );
        v.cant_deg = cant;
        ht_surf = None;
        vt_surfs.clear();
        arm = (v.x_ac() - x_ac_w).max(0.2 * l);
        s_ht = s_h * (area.recip() * area);
        s_vt = s_v;
        surfaces.push(v);
    }
    // Canard / tandem front surface.
    let mut front: Option<Surface> = None;
    let mut s_front_eff = 0.0;
    if ctx.s_front > 0.0 && !layouts::is_dual(layout) {
        let ar_f = (0.8 * wp.aspect_ratio).max(3.0);
        let probe = wing::trapezoid(
            "Canard",
            SurfaceRole::Canard,
            ctx.s_front,
            ar_f,
            0.45,
            wp.sweep_c4_deg,
            wp.tc_mean,
            0.0,
            0.0,
            wp.camber,
            wp.camber_pos,
            [0.0; 3],
        );
        let cr = probe.sections[0].chord;
        let x_le = (if layout == LayoutKind::TandemWing {
            0.18
        } else {
            0.30
        } * l)
            .max(0.5 * l - 0.0)
            .min(0.5 * l)
            * if layout == LayoutKind::TandemWing {
                0.5
            } else {
                0.55
            };
        let x_le = x_le.min(xw - 1.5 * cr).max(0.3);
        let s = body.at(x_le + 0.5 * cr);
        let mut c = wing::trapezoid(
            if matches!(layout, LayoutKind::Canard | LayoutKind::ThreeSurface) {
                "Canard"
            } else {
                "Front wing"
            },
            SurfaceRole::Canard,
            ctx.s_front,
            ar_f,
            0.45,
            wp.sweep_c4_deg,
            wp.tc_mean,
            0.0,
            0.0,
            wp.camber,
            wp.camber_pos,
            [x_le, 0.0, s.zc + 0.30 * s.height],
        );
        c.incidence_deg = 2.0;
        s_front_eff = ctx.s_front;
        front = Some(c);
    }
    surfaces.insert(0, wing);
    if let Some(c) = front.clone() {
        surfaces.push(c);
    }
    if let Some(h) = ht_surf.clone() {
        surfaces.push(h);
    }
    surfaces.extend(vt_surfs.iter().cloned());
    // Joined wing and box wing replace the wing, front wing and fins (layouts.rs).
    let mut layout_notes: Vec<String> = Vec::new();
    if layouts::is_dual(layout) {
        let top = body.at(0.85 * l);
        let d = layouts::dual_wing(&layouts::DualArgs {
            layout,
            wp,
            s_front: ctx.s_front,
            s_rear: ctx.s_wing,
            mach: inp.mach,
            sref,
            l,
            x_front: xw,
            z_front: zw,
            z_top_rear: top.zc + 0.5 * top.height,
            fuse_h: fp.h,
            s_vt,
        });
        surfaces = d.surfaces;
        surfaces_a = d.aero;
        layout_notes = d.notes;
    }
    // Aerodynamic terms for the neutral point.
    if let Some(h) = &ht_surf {
        let a_t = wing::cl_alpha(h.aspect_ratio(), inp.mach.min(0.85), h.sweep_deg_at(0.25));
        let eta = if matches!(tail_t, TailKind::TTail) {
            1.0
        } else {
            0.9
        };
        surfaces_a.push((
            a_t * eta * (1.0 - eps_slope).max(0.2) * h.area() / sref,
            h.x_ac(),
            1.0,
        ));
    }
    if let Some(s) = surfaces.iter().find(|s| s.role == SurfaceRole::VTail) {
        let _ = s;
        let v = surfaces
            .iter()
            .find(|s| s.role == SurfaceRole::VTail)
            .unwrap();
        // The V-tail contributes with the vertical-plane component weighting cos^2(cant).
        let a_t = wing::cl_alpha(v.aspect_ratio(), inp.mach.min(0.85), v.sweep_deg_at(0.25));
        surfaces_a.push((
            a_t * 0.9
                * (1.0 - eps_slope).max(0.2)
                * v.area()
                * v.cant_deg.to_radians().sin().powi(0).min(1.0)
                * v.cant_deg.to_radians().cos().powi(2)
                / sref,
            v.x_ac(),
            1.0,
        ));
    }
    if let Some(c) = &front {
        let a_c = wing::cl_alpha(c.aspect_ratio(), inp.mach.min(0.85), c.sweep_deg_at(0.25));
        surfaces_a.push((a_c * 1.1 * s_front_eff / sref, c.x_ac(), 2.0));
        // The wing sits in the canard's downwash: scale its term.
        surfaces_a[0].0 *= 0.95;
    }

    // Bodies: fuselage, canopy, inlets, nacelles.
    af.surfaces = surfaces;
    let mut bodies = vec![body.clone()];
    if fighter {
        let (x0, x1) = fp
            .comps
            .iter()
            .find(|c| c.name == "Cockpit")
            .map(|c| (c.x0, c.x1))
            .unwrap_or((0.2 * l, 0.35 * l));
        let hh = fp.h;
        let mut s = Vec::new();
        for i in 0..=12 {
            let t = i as f64 / 12.0;
            let x = x0 + t * (x1 - x0 + 0.5);
            let prof = (4.0 * t * (1.0 - t)).max(0.0).powf(0.6);
            let fus = body.at(x.min(l));
            s.push(BodySection {
                x,
                width: 0.55 * fp.w * prof.max(0.05),
                height: 0.40 * hh * prof.max(0.05),
                zc: fus.zc + 0.5 * fus.height - 0.12 * hh + 0.12 * hh * prof,
                n: 2.0,
            });
        }
        bodies.push(Body {
            name: "Canopy".into(),
            role: BodyRole::Pod,
            y: 0.0,
            symmetric: false,
            sections: s,
        });
    }
    af.compartments = fp.comps.clone();
    let eng = &ctx.eng;
    let wing_ref = &af.surfaces[0];
    let semi = wing_ref.semi_span();
    let fus_half = |x: f64| body.at(x).width / 2.0;
    let mut engine_cgs: Vec<(f64, f64, f64)> = Vec::new();
    let tilt = inp.lift_system == LiftSystem::Tiltrotor;
    let lift_plus = inp.lift_system == LiftSystem::LiftPlusCruise;
    let n_rot = o.n_rotors.unwrap_or(if tilt {
        2
    } else if lift_plus {
        4
    } else {
        0
    });
    let rotor_r = if n_rot > 0 {
        (inp.w0 * G / inp.disk_loading / (n_rot as f64 * std::f64::consts::PI)).sqrt()
    } else {
        0.0
    };
    let nacelle_body = |name: &str,
                        y: f64,
                        x0: f64,
                        len: f64,
                        d: f64,
                        z: f64,
                        sym: bool,
                        nose_cut: bool|
     -> Body {
        let n = 16;
        let sections = (0..=n)
            .map(|i| {
                let t = i as f64 / n as f64;
                let x = x0 + t * len;
                // Rounded lip at the front, tapering to the nozzle/boat-tail at the rear.
                let f = if t < 0.12 {
                    (if nose_cut { 0.88 } else { 0.0 })
                        + (1.0 - if nose_cut { 0.88 } else { 0.0 })
                            * (1.0 - (1.0 - t / 0.12).powi(2)).sqrt()
                } else if t > 0.65 {
                    1.0 - 0.45 * ((t - 0.65) / 0.35).powf(1.5)
                } else {
                    1.0
                };
                BodySection {
                    x,
                    width: d * f.max(0.02),
                    height: d * f.max(0.02),
                    zc: z,
                    n: 2.0,
                }
            })
            .collect();
        Body {
            name: name.into(),
            role: BodyRole::Nacelle,
            y,
            symmetric: sym,
            sections,
        }
    };
    let mut rc_cruise: Vec<Rotor> = Vec::new();
    if let Some(plan) = &ctx.rc {
        let fus_half_max = body.max_width() / 2.0;
        let placed = crate::rotors::place(
            plan,
            &af.surfaces[0],
            fus_half_max,
            l,
            body.at(l - 0.01).zc,
            body.at(0.01).zc,
            &body,
        );
        layout_notes.extend(placed.notes.iter().cloned());
        let w0_n = inp.w0 * G;
        let mut all = placed.lift_tilt.clone();
        all.extend(placed.cruise.iter().cloned());
        layout_notes.extend(crate::rotors::notes(
            plan,
            &all,
            &af.surfaces[0],
            fus_half_max,
            w0_n,
        ));
        af.rotors.extend(placed.lift_tilt);
        bodies.extend(placed.bodies);
        engine_cgs.extend(placed.engine_cgs);
        rc_cruise = placed.cruise;
    } else if tilt {
        // Rotors at the wing tips, hover axis up, cruise axis forward.
        let tip = af.surfaces[0].sections.last().unwrap().clone();
        let y_hub = (fus_half(xw) + 1.15 * rotor_r).max(semi * 0.98);
        let nz = 0.30 * rotor_r;
        let x_hub = af.surfaces[0].root_le[0] + tip.x_le + 0.25 * tip.chord - 0.3 * nz;
        let z_hub = af.surfaces[0].root_le[2] + tip.z + 0.6 * nz;
        for (i, sg) in [1.0f64, -1.0].iter().enumerate() {
            bodies.push(nacelle_body(
                if i == 0 {
                    "Nacelle (right)"
                } else {
                    "Nacelle (left)"
                },
                0.0,
                x_hub - 0.2 * nz,
                4.2 * nz,
                nz,
                z_hub,
                false,
                false,
            ));
            let last = bodies.last_mut().unwrap();
            last.y = sg * y_hub;
            af.rotors.push(Rotor {
                name: if i == 0 {
                    "Rotor (right)".into()
                } else {
                    "Rotor (left)".into()
                },
                kind: RotorKind::Tilting,
                hub: [x_hub - 0.2 * nz, sg * y_hub, z_hub],
                radius: rotor_r,
                blades: 3,
                axis_hover: [0.0, 0.0, 1.0],
                axis_cruise: [1.0, 0.0, 0.0],
                tilt_deg: 90.0,
                pivot: None,
                tilt_axis: None,
                tilt_range_deg: None,
                stowed_in_cruise: false,
            });
            engine_cgs.push((x_hub + 1.0 * nz, sg * y_hub, z_hub));
        }
    } else if lift_plus {
        let per_side = (n_rot / 2).max(1);
        let y_b = (fus_half(xw) + 1.15 * rotor_r).max(0.45 * semi);
        for sg in [1.0f64, -1.0] {
            let x_first = af.surfaces[0].root_le[0] + af.surfaces[0].x_le_at(y_b) - 1.05 * rotor_r;
            let spacing = 2.1 * rotor_r;
            let x_start = x_first
                - if per_side > 2 {
                    (per_side as f64 - 2.0) * spacing * 0.5
                } else {
                    0.0
                };
            let mut xs = Vec::new();
            for k in 0..per_side {
                let x = if k == 0 {
                    x_start
                } else {
                    x_start + k as f64 * spacing
                };
                xs.push(x);
            }
            // Rear rotors sit behind the wing trailing edge.
            let x_te = af.surfaces[0].root_le[0]
                + af.surfaces[0].x_le_at(y_b)
                + af.surfaces[0].chord_at(y_b);
            if per_side >= 2 {
                let last = xs.len() - 1;
                xs[last] = xs[last].max(x_te + 0.0 + 0.1 * rotor_r);
            }
            let z_h = af.surfaces[0].root_le[2]
                + af.surfaces[0].interp(y_b, |s| s.z)
                + 0.25 * af.surfaces[0].chord_at(y_b)
                + 0.6;
            let (xa, xb) = crate::rotors::boom_span(
                &af.surfaces[0],
                y_b,
                xs[0] - rotor_r * 0.4,
                xs[xs.len() - 1] + rotor_r * 0.4,
            );
            let pylons =
                crate::rotors::pylons(&af.surfaces[0], &body, sg, y_b, z_h - 0.35, xa, xb, rotor_r);
            if pylons.is_empty() {
                layout_notes.push(format!(
                    "Boom ({}): the boom axis is not above the wing, so it has no pylons.",
                    if sg > 0.0 { "right" } else { "left" }
                ));
            }
            bodies.extend(pylons);
            bodies.push(Body {
                name: if sg > 0.0 {
                    "Boom (right)".into()
                } else {
                    "Boom (left)".into()
                },
                role: BodyRole::Boom,
                y: sg * y_b,
                symmetric: false,
                sections: (0..=10)
                    .map(|i| {
                        let t = i as f64 / 10.0;
                        let f = if t < 0.06 {
                            (t / 0.06).sqrt()
                        } else if t > 0.9 {
                            1.0 - 0.7 * (t - 0.9) / 0.1
                        } else {
                            1.0
                        };
                        BodySection {
                            x: xa + t * (xb - xa),
                            width: 0.28 * rotor_r.max(0.5) * f.max(0.05),
                            height: 0.22 * rotor_r.max(0.5) * f.max(0.05),
                            zc: z_h - 0.35,
                            n: 2.0,
                        }
                    })
                    .collect(),
            });
            for (k, x) in xs.iter().enumerate() {
                af.rotors.push(Rotor {
                    name: format!("Lift rotor {}{}", if sg > 0.0 { "R" } else { "L" }, k + 1),
                    kind: RotorKind::Lift,
                    hub: [*x, sg * y_b, z_h],
                    radius: rotor_r,
                    blades: 3,
                    axis_hover: [0.0, 0.0, 1.0],
                    axis_cruise: [0.0, 0.0, 1.0],
                    tilt_deg: 0.0,
                    pivot: None,
                    tilt_axis: None,
                    tilt_range_deg: None,
                    stowed_in_cruise: false,
                });
            }
        }
    }
    let rc_tilt = ctx.rc.as_ref().is_some_and(|p| p.n_tilt > 0);
    if !tilt && !rc_tilt {
        match eng.mount {
            EngineMount::Buried => {
                let x0 = fp.engine_x0;
                let per = eng.n.max(1);
                for i in 0..per {
                    let y = if per == 1 {
                        0.0
                    } else {
                        (i as f64 - (per as f64 - 1.0) / 2.0) * 1.1 * eng.diameter * 1.05
                    };
                    engine_cgs.push((x0 + 0.55 * eng.length, y, 0.0));
                }
                // Inlets: chin for one engine, side cheeks for two or more.
                let a_cap = eng.inlet_area * per as f64 * 1.05;
                let d_in = (4.0 * a_cap / std::f64::consts::PI).sqrt()
                    / (if per >= 2 { 2.0f64.sqrt() } else { 1.0 });
                let cock_end = fp
                    .comps
                    .iter()
                    .find(|c| c.name == "Cockpit")
                    .map(|c| c.x1)
                    .unwrap_or(0.3 * l);
                let x_in = (cock_end - 0.5).max(0.2 * l);
                let len_in = (x0 - x_in).max(2.0 * d_in) * 0.9;
                let sec = |zc: f64, wd: f64, hd: f64| -> Vec<BodySection> {
                    (0..=10)
                        .map(|i| {
                            let t = i as f64 / 10.0;
                            let f = if t < 0.1 {
                                0.88 + 0.12 * (t / 0.1)
                            } else if t > 0.8 {
                                1.0 - 0.9 * (t - 0.8) / 0.2
                            } else {
                                1.0
                            };
                            BodySection {
                                x: x_in + t * len_in,
                                width: wd * f.max(0.05),
                                height: hd * f.max(0.05),
                                zc,
                                n: 2.2,
                            }
                        })
                        .collect()
                };
                if per == 1 {
                    let fh = body.at(x_in).height;
                    bodies.push(Body {
                        name: "Chin inlet".into(),
                        role: BodyRole::Pod,
                        y: 0.0,
                        symmetric: false,
                        sections: sec(
                            body.at(x_in + 0.5 * len_in).zc - 0.5 * fh + 0.35 * d_in * 0.0
                                - 0.2 * d_in,
                            1.25 * d_in,
                            1.0 * d_in,
                        ),
                    });
                } else {
                    let fw = body.at(x_in + 0.3 * len_in).width;
                    bodies.push(Body {
                        name: "Side inlet".into(),
                        role: BodyRole::Pod,
                        y: 0.5 * fw + 0.25 * d_in,
                        symmetric: true,
                        sections: sec(body.at(x_in).zc - 0.1 * fp.h, 0.8 * d_in, 1.25 * d_in),
                    });
                }
            }
            EngineMount::WingPods | EngineMount::WingTractor => {
                let n = eng.n.max(1);
                let fr: Vec<f64> = match n {
                    1 => vec![0.0],
                    2 => vec![0.30, -0.30],
                    3 => vec![0.0, 0.30, -0.30],
                    _ => vec![0.26, 0.58, -0.26, -0.58],
                };
                for (i, f) in fr.iter().enumerate() {
                    let y = f.abs() * semi;
                    let sgn = if *f < 0.0 { -1.0 } else { 1.0 };
                    let chord = af.surfaces[0].chord_at(y);
                    let x_le = af.surfaces[0].root_le[0] + af.surfaces[0].x_le_at(y);
                    let z_w = af.surfaces[0].root_le[2] + af.surfaces[0].interp(y, |s| s.z);
                    let tractor = eng.mount == EngineMount::WingTractor;
                    let x0 = x_le
                        - if tractor {
                            0.55 * eng.length
                        } else {
                            0.45 * eng.length
                        };
                    let z = z_w
                        - if tractor {
                            0.0
                        } else {
                            0.62 * eng.diameter + 0.05 * chord
                        };
                    let mut nb = nacelle_body(
                        &format!("Nacelle {}", i + 1),
                        sgn * y,
                        x0,
                        eng.length,
                        eng.diameter,
                        z,
                        false,
                        !tractor,
                    );
                    if *f == 0.0 {
                        nb.y = 0.0;
                    }
                    bodies.push(nb);
                    engine_cgs.push((x0 + 0.5 * eng.length, sgn * y, z));
                    if let Some(dp) = eng.prop_diameter {
                        af.rotors.push(Rotor {
                            name: format!("Propeller {}", i + 1),
                            kind: RotorKind::Propeller,
                            hub: [x0 - 0.05, sgn * y, z],
                            radius: dp / 2.0,
                            blades: eng.blades,
                            axis_hover: [1.0, 0.0, 0.0],
                            axis_cruise: [1.0, 0.0, 0.0],
                            tilt_deg: 90.0,
                            pivot: None,
                            tilt_axis: None,
                            tilt_range_deg: None,
                            stowed_in_cruise: false,
                        });
                    }
                }
            }
            EngineMount::AftFuselage => {
                for sg in [1.0f64, -1.0].iter().take(eng.n.clamp(1, 2) as usize) {
                    let xe = 0.93 * l;
                    let x0 = xe - eng.length;
                    let s = body.at(x0 + 0.5 * eng.length);
                    let y = s.width / 2.0 + 0.6 * eng.diameter;
                    let z = s.zc + 0.30 * s.height;
                    let mut nb = nacelle_body(
                        if *sg > 0.0 {
                            "Nacelle (right)"
                        } else {
                            "Nacelle (left)"
                        },
                        *sg * y,
                        x0,
                        eng.length,
                        eng.diameter,
                        z,
                        false,
                        true,
                    );
                    nb.y = sg * y;
                    bodies.push(nb);
                    engine_cgs.push((x0 + 0.5 * eng.length, sg * y, z));
                }
                if eng.n == 1 {
                    // single centreline engine: replaced above by one pod on the right; mirror to the centre
                    let last = bodies.last_mut().unwrap();
                    last.y = 0.0;
                    engine_cgs.last_mut().unwrap().1 = 0.0;
                }
            }
            EngineMount::Nose => {
                if let Some(dp) = eng.prop_diameter {
                    af.rotors.push(Rotor {
                        name: "Propeller".into(),
                        kind: RotorKind::Propeller,
                        hub: [-0.12 * dp.min(1.0).max(0.05), 0.0, 0.0],
                        radius: dp / 2.0,
                        blades: eng.blades,
                        axis_hover: [1.0, 0.0, 0.0],
                        axis_cruise: [1.0, 0.0, 0.0],
                        tilt_deg: 90.0,
                        pivot: None,
                        tilt_axis: None,
                        tilt_range_deg: None,
                        stowed_in_cruise: false,
                    });
                }
                engine_cgs.push((0.45 * eng.length, 0.0, 0.0));
            }
            EngineMount::Pusher => {
                if let Some(dp) = eng.prop_diameter {
                    af.rotors.push(Rotor {
                        name: "Pusher propeller".into(),
                        kind: RotorKind::Propeller,
                        hub: [l + 0.1, 0.0, body.at(l - 0.01).zc],
                        radius: dp / 2.0,
                        blades: eng.blades,
                        axis_hover: [-1.0, 0.0, 0.0],
                        axis_cruise: [-1.0, 0.0, 0.0],
                        tilt_deg: 90.0,
                        pivot: None,
                        tilt_axis: None,
                        tilt_range_deg: None,
                        stowed_in_cruise: false,
                    });
                }
                engine_cgs.push((l - 0.5 * eng.length, 0.0, 0.0));
            }
        }
    }
    // Cruise propellers of the rotorcraft data replace the engine propellers.
    if !rc_cruise.is_empty() {
        af.rotors.retain(|r| r.kind != RotorKind::Propeller);
        af.rotors.extend(rc_cruise);
    }
    // Twin booms from the wing to the tail.
    if twin_boom {
        let y_b = 0.28 * b_w / 2.0 * 2.0 * 0.5;
        for sg in [1.0f64, -1.0] {
            let x0 = xw + af.surfaces[0].x_le_at(y_b) + 0.15 * af.surfaces[0].chord_at(y_b);
            let zc = af.surfaces[0].root_le[2] + af.surfaces[0].interp(y_b, |s| s.z);
            let d = 0.45 * fp.w.max(0.3);
            let n = 12;
            bodies.push(Body {
                name: if sg > 0.0 {
                    "Boom (right)".into()
                } else {
                    "Boom (left)".into()
                },
                role: BodyRole::Boom,
                y: sg * y_b,
                symmetric: false,
                sections: (0..=n)
                    .map(|i| {
                        let t = i as f64 / n as f64;
                        BodySection {
                            x: x0 + t * (l - x0),
                            width: d * (1.0 - 0.5 * t),
                            height: d * (1.0 - 0.5 * t),
                            zc,
                            n: 2.0,
                        }
                    })
                    .collect(),
            });
        }
    }
    layout_notes.extend(crate::rotors::pylon_notes(&bodies));
    af.bodies = bodies;

    // Masses.
    let g_ = &mut af.masses;
    let wing_s = &af.surfaces[0];
    let (mac, _, mx) = wing_s.mac();
    let x_wing_cg = {
        // Area-weighted over the wing and, for two-wing layouts, the rear wing.
        let (mut sx, mut sa) = (0.0, 0.0);
        for s in af
            .surfaces
            .iter()
            .filter(|s| matches!(s.role, SurfaceRole::Wing | SurfaceRole::RearWing))
        {
            let (m, _, x) = s.mac();
            sx += s.area() * (s.root_le[0] + x + 0.40 * m);
            sa += s.area();
        }
        if sa > 0.0 {
            sx / sa
        } else {
            wing_s.root_le[0] + mx + 0.40 * mac
        }
    };
    let fixed_rest = (inp.empty_mass - inp.wing_mass - inp.engine_mass - inp.lift_system_mass)
        .max(0.15 * inp.empty_mass);
    let gear_m = (0.04 * inp.w0).min(0.25 * fixed_rest);
    let tail_area: f64 = af
        .surfaces
        .iter()
        .filter(|s| {
            matches!(
                s.role,
                SurfaceRole::HorizontalTail
                    | SurfaceRole::VTail
                    | SurfaceRole::VerticalTail
                    | SurfaceRole::Canard
            )
        })
        .map(|s| {
            s.area()
                * if s.vertical || s.role == SurfaceRole::VTail {
                    1.0
                } else {
                    1.0
                }
        })
        .sum::<f64>();
    let tail_m = (23.0 * tail_area).min(0.3 * fixed_rest);
    let rest = (fixed_rest - gear_m - tail_m).max(0.0);
    let fus_m = 0.5 * rest;
    let sys_m = rest - fus_m;
    let comp_c = |name: &str, fallback: f64| {
        fp.comps
            .iter()
            .find(|c| c.name == name)
            .map(|c| 0.5 * (c.x0 + c.x1))
            .unwrap_or(fallback)
    };
    g_.push(MassItem {
        name: "Wing structure".into(),
        group: "Wing".into(),
        mass: inp.wing_mass,
        x: x_wing_cg,
        y: 0.0,
        z: wing_s.root_le[2],
    });
    if tail_m > 0.0 {
        let xt = af
            .surfaces
            .iter()
            .filter(|s| !matches!(s.role, SurfaceRole::Wing | SurfaceRole::RearWing))
            .map(|s| s.x_ac())
            .fold(0.0, f64::max);
        let xt = if xt > 0.0 { xt } else { x_wing_cg };
        // Canard and tail structure together: weight by area.
        let (mut mx_t, mut ma) = (0.0, 0.0);
        for s in af
            .surfaces
            .iter()
            .filter(|s| !matches!(s.role, SurfaceRole::Wing | SurfaceRole::RearWing))
        {
            mx_t += s.x_ac() * s.area();
            ma += s.area();
        }
        let xt = if ma > 0.0 { mx_t / ma } else { xt };
        g_.push(MassItem {
            name: "Tail surfaces".into(),
            group: "Empennage".into(),
            mass: tail_m,
            x: xt,
            y: 0.0,
            z: 0.0,
        });
    }
    g_.push(MassItem {
        name: "Fuselage structure".into(),
        group: "Fuselage".into(),
        mass: fus_m,
        x: 0.45 * l,
        y: 0.0,
        z: 0.0,
    });
    g_.push(MassItem {
        name: "Avionics".into(),
        group: "Systems".into(),
        mass: 0.35 * sys_m,
        x: comp_c("Radome & avionics", 0.1 * l),
        y: 0.0,
        z: 0.0,
    });
    g_.push(MassItem {
        name: "Systems & equipment".into(),
        group: "Systems".into(),
        mass: 0.65 * sys_m,
        x: 0.42 * l,
        y: 0.0,
        z: 0.0,
    });
    if inp.engine_mass > 0.0 {
        let n = engine_cgs.len().max(1) as f64;
        if engine_cgs.is_empty() {
            engine_cgs.push((0.8 * l, 0.0, 0.0));
        }
        for (i, c) in engine_cgs.iter().enumerate() {
            g_.push(MassItem {
                name: format!("Engine {}", i + 1),
                group: "Propulsion".into(),
                mass: inp.engine_mass / n.max(engine_cgs.len() as f64),
                x: c.0,
                y: c.1,
                z: c.2,
            });
        }
    }
    if inp.lift_system_mass > 0.0 && !af.rotors.is_empty() {
        let n = af.rotors.len() as f64;
        for r in af
            .rotors
            .iter()
            .filter(|r| matches!(r.kind, RotorKind::Lift | RotorKind::Tilting))
        {
            g_.push(MassItem {
                name: format!("Lift system ({})", r.name),
                group: "Lift system".into(),
                mass: inp.lift_system_mass / n,
                x: r.hub[0],
                y: r.hub[1],
                z: r.hub[2],
            });
        }
    } else if inp.lift_system_mass > 0.0 {
        g_.push(MassItem {
            name: "Lift system".into(),
            group: "Lift system".into(),
            mass: inp.lift_system_mass,
            x: x_wing_cg,
            y: 0.0,
            z: 0.0,
        });
    }
    {
        let (xm, xn) = ctx
            .gear_hint
            .unwrap_or((xw + 0.5 * mac + 0.1 * l, 0.13 * l));
        g_.push(MassItem {
            name: "Main gear".into(),
            group: "Landing gear".into(),
            mass: 0.9 * gear_m,
            x: xm,
            y: 0.0,
            z: 0.0,
        });
        g_.push(MassItem {
            name: "Nose gear".into(),
            group: "Landing gear".into(),
            mass: 0.1 * gear_m,
            x: xn,
            y: 0.0,
            z: 0.0,
        });
    }
    // Crew and payload.
    let crew = o.crew.unwrap_or(0);
    let _ = crew;
    let crew_n = {
        let c = fp.comps.iter().any(|c| c.name == "Cockpit");
        if c {
            1
        } else {
            0
        }
    };
    let crew_mass = if crew_n > 0 {
        (95.0
            * o.crew.unwrap_or(if inp.class.is_uav() {
                0
            } else if matches!(
                inp.class,
                AircraftClass::JetFighter | AircraftClass::GaSingle | AircraftClass::Homebuilt
            ) {
                1
            } else {
                2
            }) as f64)
            .min(inp.payload_mass)
    } else {
        0.0
    };
    let pay_mass = inp.payload_mass - crew_mass;
    if crew_mass > 0.0 {
        g_.push(MassItem {
            name: "Crew".into(),
            group: "Payload".into(),
            mass: crew_mass,
            x: comp_c("Cockpit", 0.2 * l),
            y: 0.0,
            z: 0.0,
        });
    }
    if pay_mass > 0.0 {
        if cls.is_fighter_like() {
            g_.push(MassItem {
                name: "Stores (pylons)".into(),
                group: "Payload".into(),
                mass: pay_mass,
                x: af.surfaces[0].x_ac(),
                y: 0.0,
                z: -0.3,
            });
        } else {
            g_.push(MassItem {
                name: "Payload".into(),
                group: "Payload".into(),
                mass: pay_mass,
                x: comp_c("Payload bay", comp_c("Mission avionics", 0.4 * l)),
                y: 0.0,
                z: 0.0,
            });
        }
    }
    // Fuel: wing tank centroid and fuselage tank.
    let m_wing_fuel = (ctx
        .wing_tank_m3
        .min(inp.fuel_mass / ctx.fuel_density * 1.03)
        / 1.03
        * ctx.fuel_density)
        .min(inp.fuel_mass);
    let m_fus_fuel = inp.fuel_mass - m_wing_fuel;
    let yc = 0.5 * (0.15 * semi + 0.85 * semi);
    let xf =
        af.surfaces[0].root_le[0] + af.surfaces[0].x_le_at(yc) + 0.40 * af.surfaces[0].chord_at(yc);
    if m_wing_fuel > 0.0 {
        g_.push(MassItem {
            name: "Wing fuel".into(),
            group: "Fuel".into(),
            mass: m_wing_fuel,
            x: xf,
            y: 0.0,
            z: 0.0,
        });
    }
    if m_fus_fuel > 1e-6 {
        g_.push(MassItem {
            name: "Fuselage fuel".into(),
            group: "Fuel".into(),
            mass: m_fus_fuel,
            x: comp_c("Fuselage fuel tank", 0.5 * l),
            y: 0.0,
            z: 0.0,
        });
    }
    Built {
        airframe: af,
        surfaces_a,
        layout_notes,
    }
}

fn metrics(ctx: &Ctx, af: &Airframe, b: &Built) -> Metrics {
    let inp = ctx.inp;
    let wing = &af.surfaces[0];
    let (mac, _, mx) = wing.mac();
    let x_mac_le = wing.root_le[0] + mx;
    let sref = inp.wing_area;
    let fus = af.fuselage().unwrap();
    let vol = fus.volume();
    let fineness = fus.length()
        / (4.0 * vol / (std::f64::consts::PI * fus.length()))
            .sqrt()
            .max(1e-6);
    let k21 = (1.0 - 1.0 / fineness.max(2.0)).max(0.5);
    // Munk moment: Cm_alpha_f = 2 (k2 - k1) Vol / (S c).
    let cm_af = 2.0 * k21 * vol / (sref * mac);
    let sum_a: f64 = b.surfaces_a.iter().map(|s| s.0).sum();
    let sum_ax: f64 = b.surfaces_a.iter().map(|s| s.0 * s.1).sum();
    let x_np = (sum_ax - cm_af * mac) / sum_a;
    // CG cases.
    let items = &af.masses;
    let sum = |f: &dyn Fn(&MassItem) -> bool| -> (f64, f64) {
        let m: f64 = items.iter().filter(|i| f(i)).map(|i| i.mass).sum();
        let mx: f64 = items.iter().filter(|i| f(i)).map(|i| i.mass * i.x).sum();
        (m, mx)
    };
    let case = |name: &str, f: &dyn Fn(&MassItem) -> bool| -> CgCase {
        let (m, mx_) = sum(f);
        let x = if m > 0.0 { mx_ / m } else { x_np };
        CgCase {
            name: name.into(),
            mass: m,
            x_cg: x,
            static_margin: (x_np - x) / mac,
            pct_mac: 100.0 * (x - x_mac_le) / mac,
        }
    };
    let is_empty = |i: &MassItem| i.group != "Payload" && i.group != "Fuel";
    let cases = vec![
        case("Operating empty", &|i| is_empty(i)),
        case("Empty + crew", &|i| is_empty(i) || i.name == "Crew"),
        case("Empty + payload", &|i| is_empty(i) || i.group == "Payload"),
        case("Empty + fuel", &|i| {
            is_empty(i) || i.group == "Fuel" || i.name == "Crew"
        }),
        case("Takeoff (full)", &|_| true),
    ];
    let (mut fwd, mut aft) = (f64::MAX, f64::MIN);
    for c in &cases {
        fwd = fwd.min(c.x_cg);
        aft = aft.max(c.x_cg);
    }
    let h = af
        .surface(SurfaceRole::HorizontalTail)
        .or(af.surface(SurfaceRole::VTail));
    let arm = h.map(|h| h.x_ac() - wing.x_ac()).unwrap_or(0.0);
    let vh = h.map(|h| h.area() * arm / (sref * mac)).unwrap_or(0.0);
    let vts: f64 = af
        .surfaces
        .iter()
        .filter(|s| s.role == SurfaceRole::VerticalTail)
        .map(|s| s.area())
        .sum();
    let vt_arm = af
        .surfaces
        .iter()
        .find(|s| s.role == SurfaceRole::VerticalTail)
        .map(|s| s.x_ac() - wing.x_ac())
        .unwrap_or(0.0);
    let vv = vts * vt_arm / (sref * wing.span());
    Metrics {
        margin_aft: (x_np - aft) / mac,
        cases,
        stab: Stability {
            x_np,
            mac,
            x_mac_le,
            x_cg_fwd: fwd,
            x_cg_aft: aft,
            target_margin: ctx.sm_target,
            margin_aft: (x_np - aft) / mac,
            margin_fwd: (x_np - fwd) / mac,
            cl_alpha_wing: b.surfaces_a[0].0 * sref / ctx.s_wing,
            tail_volume_h: vh,
            tail_volume_v: vv,
            tail_arm: arm,
            fuselage_moment_shift: cm_af * mac / sum_a / mac,
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn build_report(
    ctx: &Ctx,
    b: &Built,
    m: &Metrics,
    fuel: FuelCheck,
    gear: GearCheck,
    ar: Option<arearule::AreaRuleResult>,
    notes: &mut Vec<String>,
    xw: f64,
) -> Report {
    let af = &b.airframe;
    let wing = &af.surfaces[0];
    let mut lines = Vec::new();
    let mut add = |g: &str, n: &str, v: f64, u: &str, s: &str| {
        lines.push(Line {
            group: g.into(),
            name: n.into(),
            value: v,
            unit: u.into(),
            source: s.into(),
        })
    };
    let wp = &ctx.wp;
    add("Wing", "Area", wing.area(), "m2", "sizing");
    add("Wing", "Span", wing.span(), "m", "AR and area");
    add(
        "Wing",
        "Aspect ratio",
        wing.aspect_ratio(),
        "-",
        "class table / override",
    );
    add(
        "Wing",
        "Taper ratio",
        wp.taper,
        "-",
        "Torenbeek 0.2(2 - sweep)",
    );
    add(
        "Wing",
        "Quarter-chord sweep",
        wp.sweep_c4_deg,
        "deg",
        "Korn / Mach angle",
    );
    add(
        "Wing",
        "Leading-edge sweep",
        wp.sweep_le_deg,
        "deg",
        "geometry",
    );
    add("Wing", "Mean t/c", wp.tc_mean, "-", "Korn");
    add(
        "Wing",
        "Root chord",
        wing.sections[0].chord,
        "m",
        "geometry",
    );
    add(
        "Wing",
        "Tip chord",
        wing.sections.last().unwrap().chord,
        "m",
        "geometry",
    );
    add("Wing", "MAC", m.stab.mac, "m", "geometry");
    add("Wing", "Twist (tip)", wp.twist_deg, "deg", "Raymer ch. 4");
    add(
        "Wing",
        "Dihedral",
        wp.dihedral_deg,
        "deg",
        "Raymer Table 4.2",
    );
    add(
        "Wing",
        "Drag-divergence Mach (Korn)",
        wp.mdd,
        "-",
        "Torenbeek ch. 10",
    );
    add("Wing", "Root LE position", xw, "m", "static margin solve");
    for s in &af.surfaces[1..] {
        add(
            "Tail",
            &format!("{} area", s.name),
            s.area(),
            "m2",
            "Raymer Eqs. 6.28/6.29",
        );
    }
    add(
        "Tail",
        "Horizontal volume coefficient",
        m.stab.tail_volume_h,
        "-",
        "Raymer Table 6.4",
    );
    add(
        "Tail",
        "Vertical volume coefficient",
        m.stab.tail_volume_v,
        "-",
        "Raymer Table 6.4",
    );
    add("Tail", "Tail moment arm", m.stab.tail_arm, "m", "geometry");
    let fus = af.fuselage().unwrap();
    add("Fuselage", "Length", fus.length(), "m", "Raymer Table 6.3");
    add("Fuselage", "Max width", fus.max_width(), "m", "fineness");
    add("Fuselage", "Max height", fus.max_height(), "m", "fineness");
    add("Fuselage", "Volume", fus.volume(), "m3", "section integral");
    add(
        "Balance",
        "Neutral point",
        m.stab.x_np,
        "m",
        "Roskam/Raymer ch. 16 + Munk",
    );
    add("Balance", "Forward CG", m.stab.x_cg_fwd, "m", "mass items");
    add("Balance", "Aft CG", m.stab.x_cg_aft, "m", "mass items");
    add(
        "Balance",
        "Static margin (aft CG)",
        m.stab.margin_aft * 100.0,
        "% MAC",
        "target",
    );
    add(
        "Balance",
        "Static margin (forward CG)",
        m.stab.margin_fwd * 100.0,
        "% MAC",
        "mass items",
    );
    add(
        "Fuel",
        "Required volume",
        fuel.required_m3,
        "m3",
        "mass / density + 3 %",
    );
    add(
        "Fuel",
        "Wing tank capacity",
        fuel.wing_capacity_m3,
        "m3",
        "85 % usable, Raymer ch. 10",
    );
    add("Fuel", "In fuselage", fuel.fuselage_m3, "m3", "remainder");
    add("Gear", "Wheelbase", gear.wheelbase, "m", "Raymer ch. 11");
    add("Gear", "Track", gear.track, "m", "overturn <= 63 deg");
    add(
        "Gear",
        "Strut height",
        gear.height,
        "m",
        "tail strike and clearance",
    );
    add(
        "Gear",
        "Nose load (aft CG)",
        gear.nose_load_aft_cg * 100.0,
        "%",
        "Raymer: 8-15 %",
    );
    add("Gear", "Tipback margin", gear.tipback_deg, "deg", ">= 15");
    add("Gear", "Overturn angle", gear.overturn_deg, "deg", "<= 63");
    add(
        "Gear",
        "Checks failed",
        gear.items.iter().filter(|i| !i.pass).count() as f64,
        "-",
        "gear_checks table",
    );
    for r in &af.rotors {
        add(
            "Rotors",
            &format!("{} radius", r.name),
            r.radius,
            "m",
            "disk loading",
        );
    }
    let e = af.extents();
    notes.push(format!(
        "Overall: length {:.2} m, span {:.2} m, height {:.2} m.",
        e.0, e.1, e.2
    ));
    if !gear.notes.is_empty() {
        notes.extend(gear.notes.clone());
    }
    notes.extend(ctx.wp.notes.clone());
    let f = fuel;
    let _ = &f;
    Report {
        lines,
        notes: notes.clone(),
        cg_cases: m.cases.clone(),
        stability: m.stab.clone(),
        fuel: f,
        gear,
        area_rule: ar,
        extents: e,
        wing_airfoil: crate::airfoil::designation(wp.tc_mean, wp.camber, wp.camber_pos),
    }
}
