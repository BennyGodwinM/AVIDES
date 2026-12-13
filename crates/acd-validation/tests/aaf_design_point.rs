//! Mattingly, *Aircraft Engine Design* 2e, Sec. 2.4.2 (p. 46-48) and Fig. 2.E3: the AAF design point
//! T_SL/W_TO = 1.25, W_TO/S = 64 lbf/ft2 (TR 1.07) sits near the junction of the supercruise,
//! 0.9 M / 5 g turn and takeoff boundaries, and the maximum-Mach, 1.6 M turn and acceleration
//! boundaries are not active there (p. 46).

use acd_core::constraints::Constraint;
use acd_core::methods::{self, Method};
use acd_core::propulsion::Propulsion;
use acd_validation::*;

fn set() -> Vec<(Constraint, acd_core::constraints::Aero, Propulsion)> {
    let w = Propulsion::LowBypassMax {
        throttle_ratio: 1.07,
        engine: None,
    };
    let d = Propulsion::LowBypassDry {
        throttle_ratio: 1.07,
        engine: None,
    };
    vec![
        (
            constraint(
                "name='supercruise'\ntype='cruise'\naltitude='30000 ft'\nmach=1.5\nbeta=0.78",
            ),
            aero(0.028, 0.27, 2.0),
            d,
        ),
        (
            constraint(
                "name='turn 1.6M'\ntype='turn'\naltitude='30000 ft'\nmach=1.6\nn=5.0\nbeta=0.78",
            ),
            aero(0.028, 0.288, 2.0),
            w.clone(),
        ),
        (
            constraint(
                "name='turn 0.9M'\ntype='turn'\naltitude='30000 ft'\nmach=0.9\nn=5.0\nbeta=0.78",
            ),
            aero(0.016, 0.18, 2.0),
            w.clone(),
        ),
        (
            constraint("name='max Mach'\ntype='cruise'\naltitude='40000 ft'\nmach=1.8\nbeta=0.78"),
            aero(0.028, 0.324, 2.0),
            w,
        ),
    ]
}

#[test]
fn design_point_is_bounded_by_supercruise_and_the_0_9m_turn_and_not_by_the_others() {
    let req: Vec<(String, f64)> = set()
        .into_iter()
        .map(|(c, a, p)| (c.name.clone(), required(&c, &a, &p, 64.0)))
        .collect();
    let get = |n: &str| req.iter().find(|(k, _)| k == n).unwrap().1;
    // p. 46: supercruise and the 0.9 M turn are boundaries; the others are not important.
    assert!(get("turn 0.9M") > get("max Mach"), "{req:?}");
    assert!(get("turn 0.9M") > get("turn 1.6M"), "{req:?}");
    assert!(get("supercruise") > get("max Mach"), "{req:?}");
    // The chosen 1.25 covers the binding performance constraints at 64 lbf/ft2.
    let binding = get("turn 0.9M").max(get("supercruise"));
    assert!(binding <= 1.25 && binding > 1.0, "binding {binding}");
}

/// The method-aware `boundary` agrees with the per-constraint maximum.
#[test]
fn boundary_is_the_max_of_the_individual_constraints() {
    let one = |c: &Constraint, a, p: &Propulsion| required(c, a, p, 64.0);
    let items = set();
    let want = items
        .iter()
        .map(|(c, a, p)| one(c, a, p))
        .fold(0.0_f64, f64::max);
    // Same aero for every constraint is not possible in the book (each case has its own polar),
    // so evaluate the boundary one constraint at a time and take the maximum.
    let got = items
        .iter()
        .map(|(c, a, p)| {
            methods::boundary(Method::Mattingly, std::slice::from_ref(c), a, p, 64.0 * PSF)
                .required
                .unwrap()
        })
        .fold(0.0_f64, f64::max);
    assert_rel("boundary max", got, want, 1e-12);
}
