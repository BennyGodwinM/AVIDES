//! Landing-gear placement (Raymer ch. 11).
//!
//! Nose-gear load 8-15 % of weight, tipback angle at least 15 deg (and beyond the takeoff
//! rotation angle), overturn angle at most 63 deg, ground clearance and tail-strike angle,
//! tires from the statistical fits of Table 11.1 (metric form).

use crate::inputs::AircraftClass;
use crate::model::*;
use serde::Serialize;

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
    pub ok: bool,
    pub notes: Vec<String>,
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

pub fn place(g: &GearInput) -> (Vec<GearLeg>, GearCheck) {
    let l = g.fuselage.x_start() + g.fuselage.length();
    let nose_frac = 0.08;
    let x_n0 = (0.13 * l).max(g.fuselage.x_start() + 1.0);
    let x_m0 = ((g.x_cg_aft - nose_frac * x_n0) / (1.0 - nose_frac)).max(x_n0 + 0.5);
    // A wide CG range needs a long wheelbase: nose load goes from 8 % (aft CG) to at most 19 % (forward CG).
    let dx = (g.x_cg_aft - g.x_cg_fwd).max(0.0);
    let base = (x_m0 - x_n0).max(dx / 0.11);
    let x_m = g.x_cg_aft + nose_frac * base;
    let x_n = (x_m - base).max(g.fuselage.x_start() + 0.5);
    let (a_d, b_d, a_w, b_w) = g.class.tire_fit();
    let leg_wheels_main: u32 = {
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
    let w_wheel = g.w0 * (1.0 - nose_frac) / (2.0 * leg_wheels_main as f64);
    let dia = a_d * w_wheel.powf(b_d) / 100.0;
    let wid = a_w * w_wheel.powf(b_w) / 100.0;
    // Tail strike: rotation angle 12 deg (transport/GA) or 14 deg (fighter); the tail bottom
    // must clear the ground by the tail arm times tan(angle).
    let rot = if g.class.is_fighter_like() {
        14.0f64
    } else {
        12.0
    };
    let tail_bottom = {
        let s = g.fuselage.at(l - 0.05);
        s.zc - s.height / 2.0
    };
    let mut h = ((l - x_m) * rot.to_radians().tan() - tail_bottom).max(0.0);
    // Fuselage belly clearance of 0.35 m and, if given, lowest engine part.
    let belly = g
        .fuselage
        .sections
        .iter()
        .map(|s| s.zc - s.height / 2.0)
        .fold(f64::MAX, f64::min);
    h = h.max(-belly + 0.35 + dia / 2.0 * 0.0);
    if let Some((z, _)) = g.lowest {
        h = h.max(-z + 0.5);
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
    let d = y_m * a / (b * b + y_m * y_m).sqrt();
    let overturn = (hcg / d).atan().to_degrees();
    let tip = ((x_m - g.x_cg_aft) / hcg).atan().to_degrees();
    let tip_req = 15.0f64.max(rot);
    let ts_angle = ((tail_bottom + h) / (l - x_m)).atan().to_degrees();
    let nose_aft = (x_m - g.x_cg_aft) / b;
    let nose_fwd = (x_m - g.x_cg_fwd) / b;
    let mut notes = Vec::new();
    if nose_fwd > 0.20 {
        notes.push(format!(
            "Nose gear carries {:.0} % at the forward CG (over 20 %): main gear too far aft.",
            nose_fwd * 100.0
        ));
    }
    if nose_aft < 0.05 {
        notes.push("Nose gear carries under 5 % at the aft CG: steering traction is poor.".into());
    }
    if tip < tip_req {
        notes.push(format!(
            "Tipback margin {tip:.1} deg is below the {tip_req:.0} deg needed."
        ));
    }
    if overturn > 63.0 + 0.5 {
        notes.push(format!("Overturn angle {overturn:.0} deg exceeds 63 deg."));
    }
    let nose_dia = 0.8 * dia;
    let nose_wid = 0.8 * wid;
    let belly_z = 0.0;
    let mk_main = |y: f64| GearLeg {
        name: "Main gear".into(),
        attach: [
            x_m,
            y.signum() * y.abs().min(g.fuselage.max_width() / 2.0),
            belly_z + belly * 0.5 + g.fuselage.at(x_m).zc * 0.0,
        ],
        wheel: [x_m, y, -h + dia / 2.0],
        tire_diameter: dia,
        tire_width: wid,
        wheels: leg_wheels_main,
        symmetric: false,
    };
    let legs = vec![
        GearLeg {
            name: "Nose gear".into(),
            attach: [x_n, 0.0, belly * 0.5],
            wheel: [x_n, 0.0, -h + nose_dia / 2.0],
            tire_diameter: nose_dia,
            tire_width: nose_wid,
            wheels: if g.w0 > 12_000.0 { 2 } else { 1 },
            symmetric: false,
        },
        mk_main(y_m),
        mk_main(-y_m),
    ];
    let ok = notes.is_empty();
    (
        legs,
        GearCheck {
            nose_load_aft_cg: nose_aft,
            nose_load_fwd_cg: nose_fwd,
            wheelbase: b,
            track: 2.0 * y_m,
            height: h,
            tipback_deg: tip,
            tipback_required_deg: tip_req,
            overturn_deg: overturn,
            tail_strike_deg: ts_angle,
            rotation_deg: rot,
            ok,
            notes,
        },
    )
}
