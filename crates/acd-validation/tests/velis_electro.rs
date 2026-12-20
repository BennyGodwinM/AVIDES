//! Electric swap (drop-in) endurance against the Pipistrel Velis Electro.
//!
//! Published (Wikipedia "Pipistrel Velis Electro", retrieved 2026-11; the page lists a 20 kWh pack
//! in the text and 24.8 kWh in the infobox, this test uses the lower figure): MTOW 600 kg, empty
//! mass 428 kg, two 70 kg batteries (140 kg, so about 143 Wh/kg at pack level), motor 49.2 kW
//! continuous and 57.6 kW for 90 s at takeoff, wing area 9.51 m2, span 10.71 m, cruise 170 km/h,
//! endurance 50 minutes plus VFR reserves.
//!
//! Not published, so assumptions of this test: the drag polar (CD0 0.022 and an Oswald factor of
//! 0.8 on the aspect ratio 12.06 give L/D about 15.7 at cruise), propeller efficiency 0.80, the
//! 15 kg motor and controller. The test therefore checks that the swap calculation, with the
//! fitted 140 kg pack, lands in the neighbourhood of the quoted 50 min (which includes climb and
//! circuits, so the pure cruise figure should sit a little below it), not an exact match.

use acd_core::atmosphere::G0;
use acd_core::constraints::Aero;
use acd_core::mission::{fuel_fraction, Segment};
use acd_core::powertrain::{analyse, PowertrainContext, PowertrainInputs};
use acd_core::propulsion::Propulsion;
use acd_core::units::Qty;

fn run(pack_wh_per_kg: f64) -> f64 {
    let aero = Aero {
        cd0: 0.022,
        k1: 1.0 / (std::f64::consts::PI * 12.06 * 0.8),
        k2: 0.0,
        cl_max_clean: 1.4,
        cl_max_takeoff: 1.6,
        cl_max_landing: 2.0,
        delta_cd0_takeoff: 0.0,
        wave: None,
        ground_effect_h_over_b: None,
    };
    let segs = vec![Segment::Cruise {
        name: "cruise".into(),
        range: Qty(100_000.0),
        altitude: Qty(300.0),
        mach: None,
        speed: Some(Qty(170.0 / 3.6)),
        sfc: Qty(0.3 / 3600.0),
    }];
    let ws = 600.0 * G0 / 9.51;
    let base = fuel_fraction(&segs, &aero, ws, 1.0);
    let prop = Propulsion::Propeller {
        eta: 0.80,
        lapse: Default::default(),
        eta_curve: Vec::new(),
        engine: None,
    };
    let ctx = PowertrainContext {
        w0_kg: 600.0,
        empty_kg: 428.0,
        engine_kg: 140.0 + 15.0, // pack plus motor and controller: what the swap replaces
        payload_kg: 172.0,       // 600 minus empty 428
        fuel_kg: 0.0,
        ws,
        installed_w: 57_600.0,
        fuel_reserve_factor: 1.0,
        aero: &aero,
        propulsion: &prop,
        segments: &segs,
        baseline: &base,
    };
    let inp = PowertrainInputs {
        battery_mass: Some(Qty(140.0)),
        battery_specific_energy: pack_wh_per_kg,
        battery_usable_fraction: 0.90,
        ..PowertrainInputs::default()
    };
    let r = analyse(&inp, &ctx).unwrap();
    let d = r.drop_in.unwrap();
    assert!((d.battery_kg - 140.0).abs() < 1e-9);
    d.cruise_endurance_h * 60.0
}

#[test]
fn cruise_endurance_is_near_the_published_50_minutes() {
    let minutes = run(20_000.0 / 140.0);
    println!("Velis Electro cruise endurance: {minutes:.1} min (published 50 min total)");
    assert!(
        (40.0..55.0).contains(&minutes),
        "{minutes:.1} min against published 50 min"
    );
}

#[test]
fn endurance_scales_with_pack_energy() {
    let a = run(143.0);
    let b = run(2.0 * 143.0);
    assert!((b / a - 2.0).abs() < 1e-6);
}
