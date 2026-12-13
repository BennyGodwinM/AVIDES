use acd_prop::acoustics::tonal::{gutin_rms, tonal, Observer};
use acd_prop::bemt::{solve, Condition};
use acd_prop::design::{design, DesignSpec, Target};
use acd_prop::polar::Polar;

fn spec(v: f64, target: Target) -> DesignSpec {
    DesignSpec {
        n_blades: 2,
        diameter: 1.9,
        hub_ratio: 0.15,
        condition: Condition::isa(0.0, 0.0, v, 2400.0),
        target,
        cl_design: Some(0.6),
        polar: Polar::default(),
        n_stations: 21,
        max_chord_ratio: 0.3,
        t_c_root: 0.18,
        t_c_tip: 0.07,
    }
}

#[test]
fn design_hits_power_and_is_efficient() {
    let d = design(&spec(60.0, Target::Power(120_000.0))).unwrap();
    let p = &d.performance;
    println!(
        "zeta {:.3} T {:.0} P {:.0} eta {:.3} J {:.3} beta75 {:.1}",
        d.zeta,
        p.thrust,
        p.power,
        p.eta,
        p.j,
        d.propeller.blade.beta_75_deg()
    );
    for s in &d.propeller.blade.stations {
        println!("r {:.3} c {:.3} beta {:.1}", s.r, s.chord, s.beta_deg);
    }
    assert!((p.power - 120_000.0).abs() < 200.0);
    assert!(p.eta > 0.80 && p.eta < 0.93, "eta {}", p.eta);
    assert!(d
        .propeller
        .blade
        .stations
        .iter()
        .all(|s| s.chord / 0.95 < 0.3));
}

#[test]
fn thrust_target_and_static() {
    let d = design(&spec(60.0, Target::Thrust(1500.0))).unwrap();
    assert!((d.performance.thrust - 1500.0).abs() < 2.0);
    let c = Condition::isa(0.0, 0.0, 0.0, 2400.0);
    let s = solve(&d.propeller, &c).unwrap();
    println!(
        "static T {:.0} P {:.0} fom {:.2}",
        s.thrust, s.power, s.figure_of_merit
    );
    assert!(s.thrust > 0.0 && s.converged);
    assert!(s.figure_of_merit > 0.15 && s.figure_of_merit < 0.95);
}

#[test]
fn gutin_agreement_static() {
    let d = design(&spec(60.0, Target::Power(120_000.0))).unwrap();
    let c = Condition::isa(0.0, 0.0, 0.0, 2400.0);
    let p = solve(&d.propeller, &c).unwrap();
    for th in [30.0, 60.0, 90.0, 120.0, 150.0] {
        let t = tonal(
            &d.propeller,
            &p,
            &c,
            Observer {
                s: 30.0,
                theta_deg: th,
            },
            3,
            256,
        );
        let g = gutin_rms(
            2,
            1,
            0.95,
            p.thrust,
            p.power,
            2400.0,
            c.sound_speed,
            30.0,
            th,
        );
        let gl = 20.0 * (g / 20e-6).log10();
        println!(
            "th {th} mine loading {:.1} thick {:.1} tot {:.1} gutin {:.1}",
            t.harmonics[0].spl_loading, t.harmonics[0].spl_thickness, t.harmonics[0].spl, gl
        );
        if th >= 90.0 {
            assert!((t.harmonics[0].spl_loading - gl).abs() < 3.0, "theta {th}");
        }
    }
}

#[test]
fn blade_export_sections() {
    let d = design(&spec(60.0, Target::Power(120_000.0))).unwrap();
    let e = acd_prop::export::blade_export(&d.propeller.with_pitch(2.0));
    assert_eq!(e.sections.len(), d.propeller.blade.stations.len());
    let s = &e.sections[5];
    let c = ((s.leading_edge[1] - s.trailing_edge[1]).powi(2)
        + (s.leading_edge[2] - s.trailing_edge[2]).powi(2))
    .sqrt();
    assert!((c - s.chord).abs() < 1e-9);
    assert!((s.beta_deg - d.propeller.blade.stations[5].beta_deg - 2.0).abs() < 1e-9);
}
