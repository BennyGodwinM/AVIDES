//! Solar and HALE energy balance against Solar Impulse 2 (HB-SIB), which flew multi-day,
//! day-and-night legs on solar power alone.
//!
//! Published inputs (Wikipedia "Solar Impulse", retrieved 2026-12-18; InsideEVs, "Solar Impulse 2:
//! 154 kWh of high density NMC lithium batteries"):
//! * gross mass 2300 kg, solar cell area about 269.5 m2 (wing, fuselage and tailplane), array rated
//!   66 kW peak, batteries 633 kg holding 154 kWh (Kokam NMC, 260 Wh/kg at cell level, 243 Wh/kg
//!   pack level), four motors of 13 kW, cruise 90 km/h by day and 60 km/h at night, service
//!   ceiling 8500 m.
//!
//! Not published (so they are assumptions of this test, not validation data): the drag polar, the
//! drive efficiency and the payload load. The polar below gives L/D of about 20, a typical figure
//! for a 72 m span glider-like wing; the test therefore checks consistency with the published
//! hardware (the real aircraft closed its energy balance, its battery and array are the published
//! ones, and the cruise power sits below the installed motor power), not an exact power match.

use acd_vehicle::solar::{analyse, SolarContext, SolarInputs};
use acd_vehicle::units::Qty;

fn inputs(day: u32, lat: f64) -> (SolarInputs, SolarContext) {
    let inp = SolarInputs {
        latitude_deg: lat,
        day_of_year: day,
        altitude: Qty(8_500.0),
        speed: Qty(25.0),                   // 90 km/h by day
        night_speed: Some(Qty(60.0 / 3.6)), // 60 km/h at night
        wing_area_m2: Some(269.5),
        mass: Some(Qty(2_300.0)),
        cell_coverage: 1.0,
        // 66 kW peak over 269.5 m2 at 1000 W/m2 is 24.5 percent overall.
        cell_efficiency: 0.245,
        array_efficiency: 1.0,
        battery_specific_energy: 243.0, // 154 kWh over 633 kg
        battery_mass: Some(Qty(633.0)),
        drive_efficiency: 0.75,
        payload_power_w: 1_500.0, // assumption: cockpit, avionics, pilot systems
        ..Default::default()
    };
    let ctx = SolarContext {
        w0_kg: 2_300.0,
        fuel_kg: 633.0,
        wing_area: 269.5,
        cd0: 0.012,
        k1: 0.012,
        k2: 0.0,
        cl_max_clean: 1.4,
    };
    (inp, ctx)
}

#[test]
fn array_rating_matches_published_66_kw() {
    let (inp, ctx) = inputs(172, 35.0);
    let r = analyse(&inp, &ctx).unwrap();
    assert!(
        (r.array_rated_w / 66_000.0 - 1.0).abs() < 0.02,
        "{}",
        r.array_rated_w
    );
}

#[test]
fn battery_energy_matches_published_154_kwh() {
    let wh: f64 = 633.0 * 243.0;
    assert!((wh / 154_000.0 - 1.0).abs() < 0.01, "{wh}");
}

#[test]
fn summer_day_energy_balance_is_consistent_with_published_hardware() {
    let (inp, ctx) = inputs(172, 35.0);
    let r = analyse(&inp, &ctx).unwrap();
    // The array recharges more than the battery gives up over the day.
    assert!(r.margin > 1.05, "margin {}", r.margin);
    // Day cruise power is well under the four 13 kW motors (52 kW installed).
    assert!(r.load_w > 5_000.0 && r.load_w < 52_000.0, "{}", r.load_w);
    // Slowing to 60 km/h at night cuts the load.
    assert!(r.night_load_w < 0.7 * r.load_w, "{}", r.night_load_w);
    // The model sizes the night battery from all deficit hours, with no glide descent and the
    // battery fully usable only to 90 percent, so it is conservative against the real 633 kg
    // pack. Pin the ratio so a drift in either direction is caught: 1.0 to 1.5 times published.
    let ratio = r.battery_mass_needed / 633.0;
    assert!((1.0..1.5).contains(&ratio), "needed/published = {ratio:.2}");
}

#[test]
fn glide_descent_brings_night_battery_to_the_published_pack() {
    // Solar Impulse 1 descended from 28,500 ft to 4,500 ft overnight (AvWeb, "Solar Powered
    // Aircraft's Night Flight", 2010); SI2 flew the same day-climb, night-glide pattern from its
    // 8,500 m ceiling. 7,000 m of descent is an assumption of this test, not a published SI2 figure.
    let (mut inp, ctx) = inputs(172, 35.0);
    inp.night_descent = Some(Qty(7_000.0));
    let r = analyse(&inp, &ctx).unwrap();
    let ratio = r.battery_mass_needed / 633.0;
    println!(
        "with descent: needed/published = {ratio:.2}, margin {:.2}",
        r.margin
    );
    assert!((0.5..1.1).contains(&ratio), "needed/published = {ratio:.2}");
    assert!(r.margin > 1.05);
}
