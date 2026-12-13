//! Mattingly, Heiser & Pratt, *Aircraft Engine Design*, 2nd ed. (AIAA 2002), Chapter 2
//! "Constraint Analysis", Air-to-Air Fighter (AAF) worked example, Sec. 2.4.1 to 2.4.3 (pp. 40-54).
//! Specifications are Table 2.E1 (p. 40). Book tables are quoted to 3 or 4 significant figures,
//! so a tolerance of 1 % is used for T/W values and 0.2 % for lapse values.

use acd_core::atmosphere::isa;
use acd_core::propulsion::Propulsion;
use acd_validation::*;

fn wet(tr: f64) -> Propulsion {
    Propulsion::LowBypassMax {
        throttle_ratio: tr,
        engine: None,
    }
}
fn dry(tr: f64) -> Propulsion {
    Propulsion::LowBypassDry {
        throttle_ratio: tr,
        engine: None,
    }
}

/// Appendix B standard atmosphere values quoted in the example (pp. 41, 44, 51-53).
#[test]
fn atmosphere_matches_appendix_b_values_quoted_in_the_example() {
    let a30 = isa(30_000.0 * FT);
    assert_rel("theta 30 kft", a30.theta, 0.7940, 5e-4);
    assert_rel("delta 30 kft", a30.delta, 0.2975, 3e-3);
    let a40 = isa(40_000.0 * FT);
    assert_rel("theta 40 kft", a40.theta, 0.7519, 5e-4);
    assert_rel("delta 40 kft", a40.delta, 0.1858, 5e-3);
    let a2 = isa(2_000.0 * FT);
    assert_rel("delta 2000 ft", a2.delta, 0.9298, 3e-3);
}

/// p. 44, Table 2.E3: alpha (dry, Eq. 2.54b) at 1.5 M / 30 kft versus throttle ratio.
#[test]
fn table_2_e3_dry_thrust_lapse_versus_throttle_ratio() {
    let h = 30_000.0 * FT;
    for (tr, want) in [
        (1.00, 0.3278),
        (1.05, 0.4359),
        (1.06, 0.4576),
        (1.07, 0.4792),
        (1.08, 0.5008),
    ] {
        assert_rel(
            &format!("alpha_dry TR={tr}"),
            dry(tr).alpha(h, 1.5),
            want,
            2e-3,
        );
    }
}

/// The book rounds theta and delta to 4 digits (0.7937 is quoted as 0.7940), and delta is 0.1 % off the ISA value, so 0.5 % is used.
/// pp. 51-53: the afterburning (Eq. 2.54a) alphas quoted for each constraint, TR = 1.07.
#[test]
fn wet_thrust_lapse_values_quoted_for_each_constraint() {
    let p = wet(1.07);
    assert_rel(
        "alpha_wet 1.6M/30kft (combat turn 1)",
        p.alpha(30_000.0 * FT, 1.6),
        0.7829,
        5e-3,
    );
    assert_rel(
        "alpha_wet 0.9M/30kft (combat turn 2)",
        p.alpha(30_000.0 * FT, 0.9),
        0.5033,
        5e-3,
    );
    assert_rel(
        "alpha_wet 1.2M/30kft (acceleration)",
        p.alpha(30_000.0 * FT, 1.2),
        0.7216,
        5e-3,
    );
    assert_rel(
        "alpha_wet 1.8M/40kft (max Mach)",
        p.alpha(40_000.0 * FT, 1.8),
        0.5575,
        5e-3,
    );
}

/// p. 51: supersonic penetration and escape dash, 1.5 M / 30 kft, no afterburning, beta 0.78.
#[test]
fn supercruise_constraint_table_p51() {
    let c =
        constraint("name='supercruise'\ntype='cruise'\naltitude='30000 ft'\nmach=1.5\nbeta=0.78");
    let a = aero(0.028, 0.27, 2.0);
    let p = dry(1.07);
    for (ws, want) in [
        (20.0, 2.90),
        (40.0, 1.46),
        (60.0, 0.986),
        (80.0, 0.752),
        (100.0, 0.614),
        (120.0, 0.524),
    ] {
        assert_rel(
            &format!("supercruise W/S={ws}"),
            required(&c, &a, &p, ws),
            want,
            1e-2,
        );
    }
}

/// p. 44, Sec. 2.4.1: the same constraint for the other throttle ratios (T_SL/W_TO table).
#[test]
fn supercruise_throttle_ratio_matrix_p45() {
    let c =
        constraint("name='supercruise'\ntype='cruise'\naltitude='30000 ft'\nmach=1.5\nbeta=0.78");
    let a = aero(0.028, 0.27, 2.0);
    // The p. 45 matrix is for beta = 0.78 with the dry lapse of Table 2.E3.
    let rows = [
        (1.00, [4.25, 2.14, 1.44, 1.10, 0.898, 0.767]),
        (1.05, [3.19, 1.61, 1.08, 0.827, 0.675, 0.576]),
        (1.06, [3.04, 1.53, 1.03, 0.788, 0.643, 0.549]),
        (1.07, [2.90, 1.46, 0.986, 0.752, 0.614, 0.524]),
        (1.08, [2.80, 1.40, 0.944, 0.720, 0.588, 0.502]),
    ];
    for (tr, vals) in rows {
        for (ws, want) in [20.0, 40.0, 60.0, 80.0, 100.0, 120.0].into_iter().zip(vals) {
            assert_rel(
                &format!("TR={tr} W/S={ws}"),
                required(&c, &a, &dry(tr), ws),
                want,
                1.5e-2,
            );
        }
    }
}

/// p. 51: combat turn 1, 1.6 M / 30 kft, one 360 deg 5 g sustained turn, afterburning.
#[test]
fn combat_turn_1_table_p51() {
    let c =
        constraint("name='turn1'\ntype='turn'\naltitude='30000 ft'\nmach=1.6\nn=5.0\nbeta=0.78");
    let a = aero(0.028, 0.288, 2.0);
    for (ws, want) in [
        (20.0, 2.12),
        (40.0, 1.21),
        (60.0, 0.970),
        (80.0, 0.901),
        (100.0, 0.899),
        (120.0, 0.931),
    ] {
        assert_rel(
            &format!("turn 1 W/S={ws}"),
            required(&c, &a, &wet(1.07), ws),
            want,
            1e-2,
        );
    }
}

/// p. 52: combat turn 2, 0.9 M / 30 kft, afterburning.
#[test]
fn combat_turn_2_table_p52() {
    let c =
        constraint("name='turn2'\ntype='turn'\naltitude='30000 ft'\nmach=0.9\nn=5.0\nbeta=0.78");
    let a = aero(0.016, 0.18, 2.0);
    for (ws, want) in [
        (20.0, 0.872),
        (40.0, 0.893),
        (60.0, 1.10),
        (80.0, 1.36),
        (100.0, 1.64),
        (120.0, 1.92),
    ] {
        assert_rel(
            &format!("turn 2 W/S={ws}"),
            required(&c, &a, &wet(1.07), ws),
            want,
            1e-2,
        );
    }
}

/// pp. 52-53: horizontal acceleration 0.8 -> 1.6 M at 30 kft in 50 s (Case 4), evaluated at the
/// mean Mach 1.2. The book's Ps/V term is a dM / (g dt) = 994.8 ft/s * 0.8 / (g * 50 s).
#[test]
fn horizontal_acceleration_table_p53() {
    let a30 = isa(30_000.0 * FT);
    let v = 1.2 * a30.sound_speed;
    let accel = a30.sound_speed * 0.8 / (acd_core::atmosphere::G0 * 50.0);
    let ps = v * accel; // m/s, so that Ps/V equals the book's acceleration term
    let text = format!("name='accel'\ntype='specific_excess_power'\naltitude='30000 ft'\nmach=1.2\nn=1.0\nps={ps}\nbeta=0.78");
    let c = constraint(&text);
    let a = aero(0.028, 0.216, 2.0);
    for (ws, want) in [
        (20.0, 1.77),
        (40.0, 1.16),
        (60.0, 0.963),
        (80.0, 0.866),
        (100.0, 0.810),
        (120.0, 0.775),
    ] {
        assert_rel(
            &format!("acceleration W/S={ws}"),
            required(&c, &a, &wet(1.07), ws),
            want,
            1e-2,
        );
    }
}

/// p. 54: maximum Mach 1.8 at 40 kft, maximum power.
#[test]
fn maximum_mach_table_p54() {
    let c = constraint("name='vmax'\ntype='cruise'\naltitude='40000 ft'\nmach=1.8\nbeta=0.78");
    let a = aero(0.028, 0.324, 2.0);
    for (ws, want) in [
        (20.0, 2.25),
        (40.0, 1.14),
        (60.0, 0.770),
        (80.0, 0.592),
        (100.0, 0.487),
        (120.0, 0.421),
    ] {
        assert_rel(
            &format!("max Mach W/S={ws}"),
            required(&c, &a, &wet(1.07), ws),
            want,
            1e-2,
        );
    }
}

/// Eq. (2.E4), p. 48: Ps from the selected design point (T/W 1.25, W/S 64 lbf/ft2, TR 1.07,
/// beta 0.97, military power, n = 1) is the inverse of the constraint equation: feeding the Ps
/// back as the requirement must return the design thrust loading.
#[test]
fn eq_2_e4_ps_is_the_inverse_of_the_constraint_equation() {
    let a = aero(0.028, 0.18, 2.0);
    let p = dry(1.07);
    let h = 20_000.0 * FT;
    let m = 0.9;
    let v = m * isa(h).sound_speed;
    let (ws, beta, tw) = (64.0 * PSF, 0.97, 1.25);
    let q = 0.5 * isa(h).density * v * v;
    let alpha = p.alpha(h, m);
    let ps = v * (alpha / beta * tw - (q / (beta * ws)) * (a.k1 * (beta * ws / q).powi(2) + a.cd0));
    let text = format!("name='ps'\ntype='specific_excess_power'\naltitude='20000 ft'\nmach={m}\nn=1.0\nps={ps}\nbeta={beta}");
    let c = constraint(&text);
    assert_rel("Ps round trip", required(&c, &a, &p, 64.0), tw, 1e-9);
}
