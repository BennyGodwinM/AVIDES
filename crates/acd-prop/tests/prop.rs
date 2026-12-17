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

#[test]
fn sweep_marks_pareto_and_tip_mach() {
    use acd_prop::config::PropFile;
    let toml = r#"
[design]
n_blades = 2
diameter = 1.9
power = 120000.0
cl_design = 0.6
[design.point]
speed = 60.0
rpm = 2400.0
[noise]
distance_m = 30.0
[sweep]
diameters_m = [1.7, 1.9, 2.1]
rpms = [2000.0, 2400.0, 3600.0]
blades = [2, 3]
max_tip_mach = 0.85
"#;
    let f = PropFile::from_toml(toml).unwrap();
    let rows = acd_prop::sweep::sweep(&f, Polar::default()).unwrap();
    assert_eq!(rows.len(), 18);
    assert!(rows.iter().any(|r| r.pareto));
    // 2.1 m at 3600 rpm is supersonic at the tip: infeasible.
    assert!(rows
        .iter()
        .filter(|r| r.diameter_m == 2.1 && r.rpm == 3600.0)
        .all(|r| !r.feasible));
    // Quieter at lower rpm for the same diameter and blade count.
    let lo = rows
        .iter()
        .find(|r| r.diameter_m == 1.9 && r.rpm == 2000.0 && r.n_blades == 2)
        .unwrap();
    let hi = rows
        .iter()
        .find(|r| r.diameter_m == 1.9 && r.rpm == 2400.0 && r.n_blades == 2)
        .unwrap();
    if lo.eta > 0.0 && hi.eta > 0.0 {
        assert!(
            lo.level_dba < hi.level_dba,
            "{} {}",
            lo.level_dba,
            hi.level_dba
        );
    }
}

#[test]
fn eta_curves_fixed_and_constant_speed() {
    let text = include_str!("../../../examples/propeller/light_single.toml");
    let f = acd_prop::config::PropFile::from_toml(text).unwrap();
    let polar = f.polar(|_| Ok(String::new())).unwrap();
    let a = acd_prop::analysis::analyze(&f, polar).unwrap();
    assert!(a.eta_fixed.len() >= 8 && a.eta_constant_speed.len() >= 8);
    for c in [&a.eta_fixed, &a.eta_constant_speed] {
        assert!(c.windows(2).all(|w| w[1][0] > w[0][0]));
        assert!(c.iter().all(|p| p[1] > 0.0 && p[1] < 1.0));
    }
    let at = |c: &Vec<[f64; 2]>, v: f64| c.iter().find(|p| p[0] == v).map(|p| p[1]);
    // At the design speed both give the design efficiency; well below it the variable-pitch
    // propeller is clearly better.
    let vd = f.design.point.speed;
    let (e_f, e_c) = (
        at(&a.eta_fixed, vd).unwrap(),
        at(&a.eta_constant_speed, vd).unwrap(),
    );
    assert!((e_f - e_c).abs() < 0.01, "{e_f} {e_c}");
    let lo = (vd * 0.5 * 10.0).round() / 10.0;
    assert!(at(&a.eta_constant_speed, lo).unwrap() > at(&a.eta_fixed, lo).unwrap() + 0.1);
}

/// The Du-Selig rotational augmentation (AIAA-98-0021) raises the thrust and power of the stalled
/// inboard sections, mostly at zero airspeed, and can be switched off to compare with a
/// blade-element code that has no rotation correction.
#[test]
fn rotational_augmentation_switch_changes_static_thrust() {
    use acd_prop::{bemt, config::PropFile};
    let text = include_str!("../../../examples/propeller/light_single.toml");
    let file = PropFile::from_toml(text).unwrap();
    let a = acd_prop::analysis::analyze(&file, acd_prop::polar::Polar::default()).unwrap();
    let on = a.design.propeller.clone();
    let mut off = on.clone();
    off.rotational_augmentation = false;
    let c = file.points[0].condition();
    let (t_on, t_off) = (
        bemt::solve(&on, &c).unwrap().thrust,
        bemt::solve(&off, &c).unwrap().thrust,
    );
    assert!(t_on > 1.1 * t_off, "static thrust {t_on} vs {t_off}");
    let cr = Condition_cruise();
    let (c_on, c_off) = (
        bemt::solve(&on, &cr).unwrap().thrust,
        bemt::solve(&off, &cr).unwrap().thrust,
    );
    assert!(
        (c_on / c_off - 1.0).abs() < 0.02,
        "cruise {c_on} vs {c_off}"
    );

    #[allow(non_snake_case)]
    fn Condition_cruise() -> acd_prop::bemt::Condition {
        acd_prop::bemt::Condition::isa(2000.0, 0.0, 60.0, 2400.0)
    }
}
