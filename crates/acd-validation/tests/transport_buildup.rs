//! The Torenbeek jet transport buildup against published operating empty weights: every airliner of
//! `data/jenkinson_airliners.toml` at its printed takeoff weight, geometry and thrust. Nothing is
//! fitted here. Where the tables print no thickness ratio, 0.11 is assumed.

use acd_core::weights::{TransportGeometry, KG_TO_LB, TRANSPORT_RMS};

const DATA: &str = include_str!("../data/jenkinson_airliners.toml");

fn errors() -> Vec<(String, f64, f64)> {
    let db: toml::Table = DATA.parse().unwrap();
    db["aircraft"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            let n = |k: &str| {
                a.get(k)
                    .and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64)))
            };
            let f = |k: &str| n(k).unwrap_or_else(|| panic!("{k}"));
            let g = TransportGeometry {
                aspect_ratio: f("span_m").powi(2) / f("wing_area_m2"),
                taper: f("taper"),
                thickness_ratio: n("thickness_percent").unwrap_or(11.0) / 100.0,
                sweep_deg: f("sweep_quarter_deg"),
                fuselage_length_m: f("length_m"),
                fuselage_diameter_m: f("width_m"),
                seats: f("seats_two_class") as u32,
                engines: f("engines") as u32,
                decks: 1,
                operator_items_n_per_seat: None,
            };
            g.validate().unwrap();
            let w0 = f("mtow_kg");
            let ws = w0 * 9.80665 / f("wing_area_m2");
            let loading = f("engines") * f("thrust_per_engine_kn") * 1000.0 / (w0 * 9.80665);
            // Eq. 8.1 uses the zero-fuel weight; the buildup adds the two-class payload to its own
            // empty weight.
            let payload = f("seats_two_class") * 93.0;
            let empty = g.buildup(w0, ws, loading, payload).total_lb() / KG_TO_LB;
            (
                a["name"].as_str().unwrap().to_string(),
                empty / f("oew_kg") - 1.0,
                w0,
            )
        })
        .collect()
}

#[test]
fn buildup_scatter_matches_the_stated_rms() {
    let e = errors();
    for (name, err, _) in &e {
        println!("{name:14} {:+.1} %", 100.0 * err);
    }
    let n = e.len() as f64;
    let mean = e.iter().map(|x| x.1).sum::<f64>() / n;
    let rms = (e.iter().map(|x| x.1 * x.1).sum::<f64>() / n).sqrt();
    let w_min = e.iter().map(|x| x.2).fold(f64::INFINITY, f64::min);
    let w_max = e.iter().map(|x| x.2).fold(0.0, f64::max);
    println!("n {n} mean {mean:.4} rms {rms:.4} w0 {w_min} to {w_max}");
    assert_eq!(e.len(), 54);
    assert!((rms - TRANSPORT_RMS).abs() < 0.002, "rms {rms}");
    assert!(mean.abs() < 0.05, "mean {mean}");
}
