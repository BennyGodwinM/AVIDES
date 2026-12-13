//! Mattingly, Heiser & Pratt, *Aircraft Engine Design* 2e, Ch. 2, AAF takeoff (pp. 42-43 and 50),
//! Case 5 / Case 6 ground roll, Eqs. (2.22) to (2.26).
//!
//! The book evaluates takeoff on a hot day (2000 ft pressure altitude, 100 F, theta0 = 1.0796).
//! `acd-core` has only the ISA day (no temperature offset), so the book tables are reproduced here
//! by an independent transcription of the book's equations with the book's own constants, and the
//! engine is checked against the same equations on the ISA day by forward-evaluating the takeoff
//! distance from the thrust loading the engine returns.

use acd_core::atmosphere::isa;
use acd_core::propulsion::Propulsion;
use acd_validation::*;

/// Book equation: S_TO = a (W/S) + b sqrt(W/S), solved for W/S (lbf/ft2). US units.
/// `a = -(beta / (rho g psi)) ln{1 - psi k^2 beta / (CLmax (alpha T/W - beta mu))}`,
/// `b = t_R k sqrt(2 beta / (rho CLmax))`.
#[allow(clippy::too_many_arguments)]
fn book_ws_case6(
    tw: f64,
    alpha: f64,
    beta: f64,
    mu: f64,
    k: f64,
    t_r: f64,
    rho: f64,
    cl_max: f64,
    psi: f64,
    s_to: f64,
) -> f64 {
    let a = -(beta / (rho * G_FT * psi))
        * (1.0 - psi * k * k * beta / (cl_max * (alpha * tw - beta * mu))).ln();
    let b = t_r * k * (2.0 * beta / (rho * cl_max)).sqrt();
    let x = (-b + (b * b + 4.0 * a * s_to).sqrt()) / (2.0 * a);
    x * x
}

/// Case 6, p. 50 (Table of T_SL/W_TO versus W_TO/S), hot day constants as printed:
/// beta 1, rho 0.002047 slug/ft3, CLmax 2, k_TO 1.2, mu 0.05, t_R 3 s, alpha 0.9006, psi 0.3612.
#[test]
fn book_case_6_table_p50_is_reproduced_by_the_closed_form() {
    for (tw, want) in [
        (0.4, 15.5),
        (0.8, 46.4),
        (1.2, 68.7),
        (1.6, 86.9),
        (2.0, 103.0),
    ] {
        let got = book_ws_case6(
            tw, 0.9006, 1.0, 0.05, 1.2, 3.0, 0.002047, 2.0, 0.3612, 1500.0,
        );
        assert_rel(&format!("Case 6 T/W={tw}"), got, want, 5e-3);
    }
}

/// Case 5 (thrust only), p. 42-43 matrix: a = 10.93 / (alpha T/W), b = 79.57, c = 1500.
#[test]
fn book_case_5_matrix_p43_is_reproduced_by_the_closed_form() {
    // TR -> alpha (Table 2.E2) and the printed W/S rows for T/W = 0.4 ... 2.4.
    let rows = [
        (0.6885, [27.3, 47.9, 64.9, 79.6, 92.5, 104.0]),
        (0.9006, [34.1, 58.7, 78.6, 95.3, 110.0, 122.0]),
        (0.9309, [35.1, 60.2, 80.4, 97.4, 112.0, 125.0]),
    ];
    for (alpha, vals) in rows {
        for (tw, want) in [0.4, 0.8, 1.2, 1.6, 2.0, 2.4].into_iter().zip(vals) {
            let a = 10.93 / (alpha * tw);
            let b: f64 = 79.57;
            let x = (-b + (b * b + 4.0 * a * 1500.0).sqrt()) / (2.0 * a);
            assert_rel(&format!("Case 5 alpha={alpha} T/W={tw}"), x * x, want, 6e-3);
        }
    }
}

/// The engine's takeoff constraint, on the ISA day, forward-evaluated: take the thrust loading the
/// engine says is needed at a given wing loading, recompute the ground roll plus rotation with the
/// book's closed form using the lapse the engine used, and recover the 1500 ft field length.
#[test]
fn engine_takeoff_constraint_recovers_the_field_length_via_the_book_equations() {
    let (cl_max, k, mu, t_r) = (2.0, 1.2, 0.05, 3.0);
    let (cd0, k1) = (0.014, 0.18);
    let a = aero(cd0, k1, cl_max);
    let p = Propulsion::LowBypassMax {
        throttle_ratio: 1.07,
        engine: None,
    };
    let c = constraint("name='takeoff'\ntype='takeoff_roll'\naltitude='2000 ft'\ndistance='1500 ft'\nmu=0.05\nliftoff_speed_factor=1.2\nrotation_time=3.0\nbeta=1.0");
    let atm = isa(2000.0 * FT);
    let rho = atm.density / SLUG_FT3 * 1.0; // slug/ft3
    for ws in [30.0, 50.0, 70.0, 90.0] {
        let tw = required(&c, &a, &p, ws);
        // Engine evaluates alpha at 0.7 V_TO.
        let v_to = k * (2.0 * ws * PSF / (atm.density * cl_max)).sqrt();
        let alpha = p.alpha(2000.0 * FT, 0.7 * v_to / atm.sound_speed);
        let cl = cl_max / (k * k);
        let psi = cd0 + k1 * cl * cl - mu * cl; // book: CD at CL = CLmax/k^2, with (CDR - mu CL) -> -mu CL
        let got = book_ws_case6(tw, alpha, 1.0, mu, k, t_r, rho, cl_max, psi, 1500.0);
        assert_rel(&format!("recovered W/S for W/S={ws}"), got, ws, 2e-3);
    }
}

/// Case 5 limit: with no drag and no rolling friction the roll is thrust-only, S_G = V_TO^2/(2 g alpha T/W).
#[test]
fn engine_takeoff_reduces_to_case_5_without_drag_or_friction() {
    let a = aero(0.0, 0.0, 2.0);
    let p = Propulsion::LowBypassMax {
        throttle_ratio: 1.0,
        engine: None,
    };
    let c = constraint("name='to'\ntype='takeoff_roll'\naltitude='2000 ft'\ndistance='1500 ft'\nmu=0.0\nliftoff_speed_factor=1.2\nrotation_time=3.0\nbeta=1.0");
    let atm = isa(2000.0 * FT);
    for ws in [30.0, 60.0, 90.0] {
        let tw = required(&c, &a, &p, ws);
        let v_to = 1.2 * (2.0 * ws * PSF / (atm.density * 2.0)).sqrt();
        let alpha = p.alpha(2000.0 * FT, 0.7 * v_to / atm.sound_speed);
        let s = v_to * v_to / (2.0 * acd_core::atmosphere::G0 * alpha * tw) + 3.0 * v_to;
        assert_rel(
            &format!("Case 5 field length W/S={ws}"),
            s / FT,
            1500.0,
            1e-9,
        );
    }
}
