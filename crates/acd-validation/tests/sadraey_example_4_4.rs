//! Sadraey, *Aircraft Design: A Systems Engineering Approach* (Wiley 2013), Ch. 4, Example 4.4
//! "Wing and Engine Sizing" (p. 149-152), turboprop transport, MTOW 20 000 lb.
//! Only the stall-speed limit is a like-for-like comparison: Sadraey's other boundaries use his
//! own closed forms (Eqs. 4.56, 4.76) with a different lapse and a sea-level reference density.

use acd_core::constraints::Limit;
use acd_core::methods::{self, Method};
use acd_core::propulsion::{PropLapse, Propulsion};
use acd_validation::*;

/// Eq. (4.31): W/S = 1/2 rho Vs^2 CLmax = 44.8 lb/ft2 for 70 KEAS, CLmax 2.7, rho 0.002378 slug/ft3.
#[test]
fn stall_speed_wing_loading_limit_eq_4_31() {
    let a = aero(0.025, 0.031, 2.7);
    let p = Propulsion::Propeller {
        eta: 0.7,
        eta_curve: vec![],
        lapse: PropLapse::Piston,
        engine: None,
    };
    // 70 KEAS is an equivalent airspeed: at sea level equivalent equals true airspeed.
    let c = constraint("name='stall'\ntype='stall'\naltitude='0 m'\nspeed='70 kt'");
    match methods::evaluate(Method::Mattingly, &c, &a, &p, 1.0) {
        Limit::MaxWingLoading(w) => assert_rel("Sadraey Eq. 4.31", w / PSF, 44.8, 5e-3),
        other => panic!("{other:?}"),
    }
}
