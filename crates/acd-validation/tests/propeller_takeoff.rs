//! Takeoff distances of two propeller airplanes against manufacturer-published figures: the
//! Cessna 172S (piston) and the Cessna Caravan (turboprop).
//!
//! Sources: Cessna 172S Skyhawk SP Quick Reference Handbook, "Performance - Standard
//! Specifications" (https://www.manualslib.com/manual/1253878/Cessna-172s.html?page=5) and the
//! manufacturer's Skyhawk specification page (https://cessna.txtav.com/en/piston/cessna-skyhawk),
//! which agree: maximum takeoff weight 2550 lb, wing loading 14.7 lb/ft2 (so S = 173.5 ft2),
//! 180 hp, wing span 36 ft 1 in, stall 48 KIAS flaps up power off, takeoff ground roll 960 ft
//! and 1630 ft over a 50 ft obstacle (sea level, standard day, 2550 lb, hard dry runway).
//!
//! Generic assumptions, not tuned to this aircraft: CD0 0.030 (GA single, fixed gear), e = 0.75,
//! mu 0.04, liftoff at 1.2 Vs, 3 s rotation, propeller efficiency 0.6 during the run, CLmax from
//! the published stall speed (flaps up, W/S 14.7 lb/ft2). The prediction is compared with the
//! published figure. This is a conceptual-level check.

use acd_core::constraints::{Aero, Limit};
use acd_core::methods::{self, Method};
use acd_core::propulsion::{PropLapse, Propulsion};
use acd_validation::*;

const LBF: f64 = 4.4482216152605;
const FT2: f64 = 0.09290304;
const HP: f64 = 745.699_87;

struct Plane {
    name: &'static str,
    /// Maximum takeoff weight (lb), wing area (ft2), span (ft), power (hp), stall speed (kt),
    /// CD0, published ground roll and distance over the obstacle (ft), obstacle height (ft).
    w_lb: f64,
    s_ft2: f64,
    span_ft: f64,
    power_hp: f64,
    stall_kt: f64,
    cd0: f64,
    lapse: PropLapse,
    roll_ft: f64,
    total_ft: f64,
    obstacle_ft: f64,
}

/// Cessna 172S: see the module note.
const C172S: Plane = Plane {
    name: "Cessna 172S Skyhawk SP (IO-360-L2A, 180 hp)",
    w_lb: 2550.0,
    s_ft2: 2550.0 / 14.7,
    span_ft: 36.0 + 1.0 / 12.0,
    power_hp: 180.0,
    stall_kt: 48.0,
    cd0: 0.030,
    lapse: PropLapse::Piston,
    roll_ft: 960.0,
    total_ft: 1630.0,
    obstacle_ft: 50.0,
};

/// Cessna Caravan (land), https://cessna.txtav.com/en/turboprop/caravan: MTOW 8000 lb, PT6A-114A
/// 675 shp, span 52 ft 1 in, wing area 279 ft2, stall 61 kcas, takeoff ground roll 1160 ft and
/// takeoff distance 2055 ft. The page does not state the obstacle height of the second figure; the
/// usual 50 ft is assumed, so treat that comparison as indicative.
const CARAVAN: Plane = Plane {
    name: "Cessna Caravan (PT6A-114A, 675 shp)",
    w_lb: 8000.0,
    s_ft2: 279.0,
    span_ft: 52.0 + 1.0 / 12.0,
    power_hp: 675.0,
    stall_kt: 61.0,
    cd0: 0.033,
    lapse: PropLapse::PressureRatio,
    roll_ft: 1160.0,
    total_ft: 2055.0,
    obstacle_ft: 50.0,
};

fn setup(p: &Plane) -> (Aero, Propulsion, f64, f64) {
    let w = p.w_lb * LBF;
    let s = p.s_ft2 * FT2;
    let span = p.span_ft * FT;
    let ar = span * span / s;
    let vs = p.stall_kt * KT;
    let cl_max = 2.0 * (w / s) / (1.225 * vs * vs);
    let a = Aero {
        cd0: p.cd0,
        k1: 1.0 / (std::f64::consts::PI * ar * 0.75),
        k2: 0.0,
        cl_max_clean: cl_max,
        cl_max_takeoff: cl_max,
        cl_max_landing: cl_max,
        delta_cd0_takeoff: 0.0,
        wave: None,
        ground_effect_h_over_b: None,
    };
    let prop = Propulsion::Propeller {
        eta: 0.6,
        lapse: p.lapse,
        eta_curve: vec![],
        engine: None,
    };
    (a, prop, w, s)
}

fn required_pw(p: &Plane, distance_m: f64, obstacle: Option<f64>) -> f64 {
    let (a, prop, w, s) = setup(p);
    let obs = match obstacle {
        Some(h) => format!("obstacle_height = {h}"),
        None => String::new(),
    };
    let c = constraint(&format!(
        "name = \"to\"\ntype = \"takeoff_roll\"\naltitude = 0.0\ndistance = {distance_m}\nmu = 0.04\n{obs}\n"
    ));
    // Distances too short for any thrust loading count as unreachable.
    match methods::evaluate(Method::Mattingly, &c, &a, &prop, w / s) {
        Limit::Loading(t) => t,
        _ => f64::INFINITY,
    }
}

fn predicted(p: &Plane, obstacle: Option<f64>) -> f64 {
    let (_, _, w, _) = setup(p);
    let avail = p.power_hp * HP / w; // W/N
    let (mut lo, mut hi) = (50.0_f64, 8000.0_f64);
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if required_pw(p, mid, obstacle) > avail {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

#[test]
fn propeller_airplane_takeoff_against_published_figures() {
    let mut table = String::from(
        "| Aircraft | Ground roll published (ft) | predicted (ft) | Residual | Over obstacle published (ft) | predicted (ft) | Residual |\n|---|---|---|---|---|---|---|\n",
    );
    for p in [&C172S, &CARAVAN] {
        let roll = predicted(p, None) / FT;
        let total = predicted(p, Some(p.obstacle_ft * FT)) / FT;
        let (rr, rt) = (roll / p.roll_ft - 1.0, total / p.total_ft - 1.0);
        table += &format!(
            "| {} | {:.0} | {:.0} | {:+.1}% | {:.0} | {:.0} | {:+.1}% |\n",
            p.name,
            p.roll_ft,
            roll,
            rr * 100.0,
            p.total_ft,
            total,
            rt * 100.0
        );
        assert_rel(&format!("{} ground roll", p.name), roll, p.roll_ft, 0.30);
        assert_rel(&format!("{} obstacle", p.name), total, p.total_ft, 0.30);
    }
    println!("{table}");
}
