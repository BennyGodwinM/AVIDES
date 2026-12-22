//! Every `FittedClass` row is recomputed from `data/aircraft/aircraft.toml`, so the constants in
//! `acd_core::weights` cannot drift from the data they claim to come from.

use acd_core::weights::FittedClass;

const DATA: &str = include_str!("../../../data/aircraft/aircraft.toml");
/// Aircraft the benchmarks compare against; they never enter a sample.
const HELD_OUT: [&str; 5] = ["boeing-737", "boeing-777", "pilatus-pc-12", "t-46", "mq-9"];

fn sample(class: FittedClass) -> Vec<(f64, f64)> {
    let db: toml::Table = DATA.parse().unwrap();
    db["aircraft"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| {
            let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("");
            let n = |k: &str| a.get(k).and_then(|v| v.as_float());
            let engines = a.get("n_engines").and_then(|v| v.as_integer());
            if HELD_OUT.iter().any(|h| s("id").contains(h)) {
                return None;
            }
            let kind = s("propulsion");
            let keep = match class {
                FittedClass::JetAirliner => s("class") == "airliner" && kind == "turbofan",
                FittedClass::JetTrainer => {
                    s("class") == "trainer" && (kind == "turbofan" || kind == "turbojet")
                }
                FittedClass::SingleTurboprop => {
                    matches!(s("class"), "ga_single" | "turboprop")
                        && kind == "turboprop"
                        && engines == Some(1)
                }
            };
            if !keep {
                return None;
            }
            Some((n("mtow_kg")?, n("empty_kg")?))
        })
        .collect()
}

#[test]
fn rows_match_a_fresh_fit_of_the_database() {
    for &class in FittedClass::all() {
        let s = sample(class);
        let r = class.row();
        assert_eq!(s.len(), r.n, "{class:?} sample size");
        let n = s.len() as f64;
        let pts: Vec<(f64, f64)> = s
            .iter()
            .map(|(w0, we)| (w0.log10(), (we / w0).log10()))
            .collect();
        let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
        let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
        let c = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>()
            / pts.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>();
        let a = 10f64.powf(my - c * mx);
        let rms = (s
            .iter()
            .map(|(w0, we)| (we / w0 / (a * w0.powf(c)) - 1.0).powi(2))
            .sum::<f64>()
            / n)
            .sqrt();
        assert!((a / r.a - 1.0).abs() < 1e-3, "{class:?} A = {a}");
        assert!((c - r.c).abs() < 1e-4, "{class:?} C = {c}");
        assert!((rms - r.rms).abs() < 1e-3, "{class:?} rms = {rms}");
        let lo = s.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let hi = s.iter().map(|p| p.0).fold(0.0, f64::max);
        assert!(
            (lo - r.w0_min).abs() <= 1.0 && (hi - r.w0_max).abs() <= 1.0,
            "{class:?} range {lo} {hi}"
        );
    }
}
