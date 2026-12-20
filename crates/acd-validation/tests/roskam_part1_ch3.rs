//! Roskam, *Airplane Design Part I*, Ch. 3 "Sizing to Stall Speed, Take-off Distance, Landing
//! Distance, Climb, Maneuvering and Cruise Speed Requirements": stall speed sizing example 3.1.1
//! (p. 92), landing sizing for the twin-engine propeller airplane 3.7.2.2 (p. 171), military
//! landing sizing 3.3.6 (pp. 115-116), and the jet maximum-speed example 3.6.5 (p. 168).

use acd_core::constraints::{Aero, Limit};
use acd_core::methods::{self, Method};
use acd_core::propulsion::{PropLapse, Propulsion};
use acd_validation::*;

fn max_ws(c: &str, cl: f64) -> f64 {
    let a = aero(0.03, 0.05, cl);
    let p = Propulsion::Propeller {
        eta: 0.8,
        eta_curve: vec![],
        lapse: PropLapse::Piston,
        engine: None,
    };
    match methods::evaluate(Method::Mattingly, &constraint(c), &a, &p, 1.0) {
        Limit::MaxWingLoading(w) => w / PSF,
        o => panic!("{o:?}"),
    }
}

/// p. 92: 50 kt stall with landing flaps (CLmax 2.0) and 60 kt clean (CLmax 1.6): 17.0 and 19.5 psf.
#[test]
fn stall_speed_sizing_example_3_1_1() {
    assert_rel(
        "flaps down 50 kt",
        max_ws("name='s'\ntype='stall'\naltitude='0 m'\nspeed='50 kt'", 2.0),
        17.0,
        5e-3,
    );
    assert_rel(
        "flaps up 60 kt",
        max_ws("name='s'\ntype='stall'\naltitude='0 m'\nspeed='60 kt'", 1.6),
        19.5,
        5e-3,
    );
}

/// p. 171: landing at W_L = 0.95 W_TO with V_s = 75.2 kt gives (W/S)_TO = 20.2 CLmax; CLmax 1.7,
/// 2.0, 2.3 give 34.3, 40.4, 46.5 psf (p. 172).
#[test]
fn far_23_landing_sizing_p171() {
    for (cl, want) in [(1.7, 34.3), (2.0, 40.4), (2.3, 46.5)] {
        let got = max_ws(
            "name='s'\ntype='stall'\naltitude='0 m'\nspeed='75.2 kt'\nbeta=0.95",
            cl,
        );
        assert_rel(&format!("CLmax {cl}"), got, want, 6e-3);
    }
}

/// pp. 115-116: Navy attack airplane, shore landing: approach 108.6 kt, stall 90.5 kt, W_L = 0.8 W_TO
/// gives (W/S)_TO = 34.7 CLmax; carrier landing: V_A = 145 kt, stall 126.1 kt gives 67.3 CLmax.
#[test]
fn military_landing_sizing_p115() {
    let cl = 1.0;
    assert_rel(
        "shore",
        max_ws(
            "name='s'\ntype='stall'\naltitude='0 m'\nspeed='90.5 kt'\nbeta=0.8",
            cl,
        ),
        34.7,
        6e-3,
    );
    assert_rel(
        "carrier",
        max_ws(
            "name='s'\ntype='stall'\naltitude='0 m'\nspeed='126.1 kt'\nbeta=0.8",
            cl,
        ),
        67.3,
        6e-3,
    );
}

/// p. 168 (Example 3.6.5): 10 000 lb jet, M 0.9 at sea level, CD0 = 0.0192 + 0.0030 (compressibility),
/// A = 5, e = 0.8: T/W = 26.6 / (W/S) + (W/S) / 15 080, tabulated at W/S 40 to 100 psf. The engine
/// returns the sea-level static value, so the lapse is divided out to compare the installed T/W.
#[test]
fn jet_maximum_speed_example_3_6_5() {
    let k1 = 1.0 / (std::f64::consts::PI * 5.0 * 0.8);
    let a = Aero {
        cd0: 0.0222,
        k1,
        k2: 0.0,
        cl_max_clean: 1.6,
        cl_max_takeoff: 1.6,
        cl_max_landing: 1.6,
        delta_cd0_takeoff: 0.0,
        wave: None,
        ground_effect_h_over_b: None,
    };
    let p = Propulsion::LowBypassMax {
        throttle_ratio: 1.0,
        engine: None,
    };
    let c = constraint("name='vmax'\ntype='cruise'\naltitude='0 m'\nmach=0.9\nbeta=1.0");
    let alpha = p.alpha(0.0, 0.9);
    for (ws, want) in [(40.0, 0.668), (60.0, 0.447), (80.0, 0.338), (100.0, 0.273)] {
        let installed = required(&c, &a, &p, ws) * alpha;
        assert_rel(
            &format!("T/W installed at W/S={ws}"),
            installed,
            want,
            1.5e-2,
        );
    }
}
