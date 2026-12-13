//! Statistics checked against analytic answers, plus determinism and solver consistency.

use acd_core::Project;
use acd_uncertainty::dist::{norm_cdf, norm_inv, Base, Dist, Family};
use acd_uncertainty::sampling;
use acd_uncertainty::spec::{InputSpec, Sampling, UncertaintySpec};
use acd_uncertainty::stats::{self, sobol_indices};
use acd_uncertainty::study::{self, RunOptions};

fn fighter() -> Project {
    Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
}

fn spec_with(inputs: Vec<InputSpec>, n: usize, sampling: Sampling) -> UncertaintySpec {
    UncertaintySpec {
        samples: n,
        sampling,
        inputs,
        ..Default::default()
    }
}

fn normal(name: &str, sd: f64) -> InputSpec {
    let mut i = InputSpec::new(name, Family::Normal);
    i.sd = Some(sd);
    i
}

#[test]
fn normal_cdf_and_inverse_match_tables() {
    for (x, p) in [
        (0.0, 0.5),
        (1.0, 0.841_344_746_068_542_9),
        (2.0, 0.977_249_868_051_820_8),
        (-3.0, 0.001_349_898_031_630_094_6),
        (0.3, 0.617_911_422_188_952_6),
        (-6.0, 9.865_876_450_376_946e-10),
    ] {
        let rel = ((norm_cdf(x) - p) / p).abs();
        assert!(rel < 1e-9, "cdf({x}) = {} expected {p}", norm_cdf(x));
    }
    assert!((norm_inv(0.975) - 1.959_963_984_540_054).abs() < 1e-12);
    assert!((norm_inv(0.5)).abs() < 1e-15);
    for k in 1..200 {
        let p = k as f64 / 200.0;
        assert!((norm_cdf(norm_inv(p)) - p).abs() < 1e-12);
    }
    assert!((norm_inv(1e-10) + 6.361_340_902_404_056).abs() < 1e-6);
}

#[test]
fn distributions_have_the_stated_moments() {
    let cases = [
        Dist::new(
            Base::Normal {
                mean: 10.0,
                sd: 2.0,
            },
            None,
            None,
        ),
        Dist::new(Base::Uniform { a: 1.0, b: 5.0 }, None, None),
        Dist::new(
            Base::Triangular {
                a: 0.0,
                c: 1.0,
                b: 4.0,
            },
            None,
            None,
        ),
        {
            // lognormal with mean 3 and sd 1 (mu, sigma of ln X)
            let s2 = (1.0 + 1.0 / 9.0f64).ln();
            Dist::new(
                Base::Lognormal {
                    mu: 3f64.ln() - 0.5 * s2,
                    sigma: s2.sqrt(),
                },
                None,
                None,
            )
        },
    ];
    for d in cases {
        let n = 20_000;
        let v: Vec<f64> = (0..n).map(|i| d.inv((i as f64 + 0.5) / n as f64)).collect();
        let (m, s) = d.moments();
        assert!(
            (stats::mean(&v) - m).abs() < 0.01 * s.max(1e-9) + 1e-3,
            "{d:?}"
        );
        assert!(
            (stats::sd(&v) - s).abs() < 0.02 * s,
            "{d:?}: {} vs {s}",
            stats::sd(&v)
        );
        // CDF is the inverse of the quantile function.
        for p in [0.05, 0.3, 0.5, 0.9] {
            assert!((d.cdf(d.inv(p)) - p).abs() < 1e-9);
        }
    }
    let (m, s) = cases_lognormal().moments();
    assert!((m - 3.0).abs() < 1e-12 && (s - 1.0).abs() < 1e-12);
}

fn cases_lognormal() -> Dist {
    let s2 = (1.0 + 1.0 / 9.0f64).ln();
    Dist::new(
        Base::Lognormal {
            mu: 3f64.ln() - 0.5 * s2,
            sigma: s2.sqrt(),
        },
        None,
        None,
    )
}

#[test]
fn truncation_keeps_every_sample_inside_the_window() {
    let d = Dist::new(Base::Normal { mean: 0.0, sd: 1.0 }, Some(-0.5), Some(2.0));
    for i in 0..1000 {
        let x = d.inv((i as f64 + 0.5) / 1000.0);
        assert!((-0.5..=2.0).contains(&x));
    }
    assert!((d.cdf(0.0) - (0.5 - norm_cdf(-0.5)) / (norm_cdf(2.0) - norm_cdf(-0.5))).abs() < 1e-12);
}

#[test]
fn latin_hypercube_puts_one_point_in_every_stratum() {
    let (n, d) = (500, 4);
    let u = sampling::uniforms(Sampling::Lhs, 7, n, d);
    for k in 0..d {
        let mut hit = vec![0; n];
        for i in 0..n {
            hit[(u[i * d + k] * n as f64) as usize] += 1;
        }
        assert!(
            hit.iter().all(|&h| h == 1),
            "dimension {k} is not stratified"
        );
    }
}

#[test]
fn sampling_is_seeded_and_independent_of_thread_count() {
    let p = fighter();
    let spec = spec_with(
        vec![normal("aero.cd0", 0.07), normal("masses.payload", 0.05)],
        300,
        Sampling::Lhs,
    );
    let run_in = |threads: usize| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                serde_json::to_string(&study::run(&p, &spec, &RunOptions::default(), None).unwrap())
                    .unwrap()
            })
    };
    let one = run_in(1);
    assert_eq!(one, run_in(4));
    let other = RunOptions {
        seed: Some(43),
        ..Default::default()
    };
    let b = serde_json::to_string(&study::run(&p, &spec, &other, None).unwrap()).unwrap();
    assert_ne!(one, b);
}

#[test]
fn correlated_inputs_reach_the_requested_rank_correlation() {
    let mut spec = spec_with(
        vec![normal("aero.cd0", 0.05), normal("aero.k1", 0.05)],
        4000,
        Sampling::Lhs,
    );
    spec.correlations.push(acd_uncertainty::Correlation {
        a: "aero.cd0".into(),
        b: "aero.k1".into(),
        rho: 0.7,
    });
    let dists: Vec<Dist> = spec
        .inputs
        .iter()
        .map(|i| i.distribution(1.0).unwrap())
        .collect();
    let set = sampling::draw(&spec, &dists, 4000, 1).unwrap();
    let a: Vec<f64> = (0..4000).map(|i| set.row(i)[0]).collect();
    let b: Vec<f64> = (0..4000).map(|i| set.row(i)[1]).collect();
    // Gaussian-copula normal-score correlation 0.7 means Spearman 6/pi asin(0.7/2) = 0.683.
    let want = 6.0 / std::f64::consts::PI * (0.7f64 / 2.0).asin();
    assert!((stats::spearman(&a, &b) - want).abs() < 0.02);
    assert!((stats::mean(&a) - 1.0).abs() < 1e-3);
    // Contradictory correlations are rejected.
    let mut bad = spec_with(
        vec![
            normal("aero.cd0", 0.05),
            normal("aero.k1", 0.05),
            normal("masses.payload", 0.05),
        ],
        100,
        Sampling::Lhs,
    );
    for (a, b, r) in [
        ("aero.cd0", "aero.k1", 0.9),
        ("aero.k1", "masses.payload", 0.9),
        ("aero.cd0", "masses.payload", -0.9),
    ] {
        bad.correlations.push(acd_uncertainty::Correlation {
            a: a.into(),
            b: b.into(),
            rho: r,
        });
    }
    assert!(bad.validate().is_err());
}

#[test]
fn sobol_indices_match_the_ishigami_function() {
    // Ishigami with a = 7, b = 0.1 on [-pi, pi]^3: S1 = (0.3139, 0.4424, 0), ST = (0.5576, 0.4424, 0.2437).
    let (a, b) = (7.0f64, 0.1f64);
    let f = |u: &[f64]| {
        let x: Vec<f64> = u
            .iter()
            .map(|v| (2.0 * v - 1.0) * std::f64::consts::PI)
            .collect();
        x[0].sin() + a * x[1].sin().powi(2) + b * x[2].powi(4) * x[0].sin()
    };
    let r = sobol_indices(3, 1 << 15, 99, f);
    for (got, want) in r.first.iter().zip([0.3139, 0.4424, 0.0]) {
        assert!((got - want).abs() < 0.03, "S1 {got} vs {want}");
    }
    for (got, want) in r.total.iter().zip([0.5576, 0.4424, 0.2437]) {
        assert!((got - want).abs() < 0.03, "ST {got} vs {want}");
    }
}

#[test]
fn binned_first_order_index_recovers_a_known_variance_share() {
    // y = 2 x1 + x2 with independent standard normals: S1 = (4/5, 1/5).
    let n = 20_000;
    let x1: Vec<f64> = (0..n)
        .map(|i| norm_inv(sampling::unit(1, i as u64, 0)))
        .collect();
    let x2: Vec<f64> = (0..n)
        .map(|i| norm_inv(sampling::unit(1, i as u64, 1)))
        .collect();
    let y: Vec<f64> = x1.iter().zip(&x2).map(|(a, b)| 2.0 * a + b).collect();
    assert!((stats::first_order_binned(&x1, &y) - 0.8).abs() < 0.03);
    assert!((stats::first_order_binned(&x2, &y) - 0.2).abs() < 0.03);
}

#[test]
fn spearman_and_wilson_known_values() {
    let x = [1.0, 2.0, 3.0, 4.0, 5.0];
    assert!((stats::spearman(&x, &[2.0, 4.0, 6.0, 8.0, 100.0]) - 1.0).abs() < 1e-12);
    assert!((stats::spearman(&x, &[5.0, 4.0, 3.0, 2.0, 1.0]) + 1.0).abs() < 1e-12);
    // Wilson interval for 8 / 10 is (0.4902, 0.9433).
    let (lo, hi) = stats::wilson(8, 10);
    assert!((lo - 0.4902).abs() < 1e-3 && (hi - 0.9433).abs() < 1e-3);
}

#[test]
fn payload_uncertainty_scales_the_simple_closure_linearly() {
    // With the simple weight model W0 is proportional to payload, and payload does not touch any
    // constraint, so the fixed design is always feasible and mass has the payload's relative spread.
    let p = fighter();
    let spec = spec_with(vec![normal("masses.payload", 0.05)], 4000, Sampling::Lhs);
    let r = study::run(&p, &spec, &RunOptions::default(), None).unwrap();
    assert!((r.fixed.p_feasible - 1.0).abs() < 1e-12);
    let rel_sd = r.fixed.mass.sd / r.fixed.mass.mean;
    assert!((rel_sd - 0.05).abs() < 0.002, "relative sd {rel_sd}");
    assert!((r.fixed.mass.mean / r.nominal.w0 - 1.0).abs() < 0.002);
    // The design minimum mass scales the same way.
    assert!((r.mass.sd / r.mass.mean - 0.05).abs() < 0.003);
    assert!(r.convergence.last().unwrap().n == 4000);
}

#[test]
fn stall_limited_design_is_feasible_half_the_time() {
    // Put the fixed design exactly at the stall ceiling: it stays feasible only when the sampled
    // CLmax is at least the nominal one, i.e. with probability 0.5 for a symmetric distribution.
    let p = fighter();
    let sol = acd_core::solve(&p);
    let ws_cap = sol.wing_loading_limit;
    let l = sol.design.as_ref().unwrap().loading * 1.5; // plenty of thrust
    let mut spec = spec_with(
        vec![
            normal("aero.cl_max_clean", 0.05),
            normal("aero.cl_max_takeoff", 0.05),
            normal("aero.cl_max_landing", 0.05),
        ],
        6000,
        Sampling::Lhs,
    );
    spec.design_point = Some(acd_uncertainty::DesignPointSpec {
        ws: acd_core::units::Qty(ws_cap),
        loading: l,
    });
    let r = study::run(&p, &spec, &RunOptions::default(), None).unwrap();
    // Three CLmax values: the cap is set by whichever limits; the design is feasible only if all
    // three limits allow it, so the probability is at most 0.5 and above 0.5^3.
    assert!(
        r.fixed.p_feasible <= 0.52 && r.fixed.p_feasible > 0.10,
        "{}",
        r.fixed.p_feasible
    );
}

#[test]
fn nominal_design_agrees_with_the_core_solver() {
    let p = fighter();
    let spec = spec_with(vec![normal("aero.cd0", 0.01)], 50, Sampling::Lhs);
    let r = study::run(&p, &spec, &RunOptions::default(), None).unwrap();
    let d = acd_core::solve(&p).design.unwrap();
    assert!(
        (r.nominal.w0 / d.sized.w0 - 1.0).abs() < 2e-3,
        "{} vs {}",
        r.nominal.w0,
        d.sized.w0
    );
    assert!((r.nominal.ws / d.ws - 1.0).abs() < 2e-2);
}

#[test]
fn robust_point_meets_the_reliability_target_on_fresh_samples() {
    let p = fighter();
    let mut spec = spec_with(
        vec![
            normal("aero.cd0", 0.08),
            normal("aero.k1", 0.06),
            normal("aero.cl_max_landing", 0.05),
            normal("masses.payload", 0.05),
        ],
        800,
        Sampling::Lhs,
    );
    spec.reliability = 0.9;
    let r = acd_uncertainty::find_robust(&p, &spec, &RunOptions::default(), None).unwrap();
    assert!(r.p_feasible >= 0.9 - 1e-9, "in-sample {}", r.p_feasible);
    assert!(
        r.p_validation_ci.1 >= 0.9 && r.p_validation > 0.8,
        "validation {:?}",
        r.p_validation
    );
    assert!(
        r.mass_penalty_pct >= 0.0,
        "robust design cannot be lighter than the nominal minimum"
    );
    assert!(r.nominal_p_feasible < r.p_feasible);
}

#[test]
fn bad_paths_are_reported_with_suggestions() {
    let p = fighter();
    let spec = spec_with(vec![normal("aero.cd00", 0.1)], 50, Sampling::Lhs);
    let e = study::run(&p, &spec, &RunOptions::default(), None)
        .unwrap_err()
        .to_string();
    assert!(e.contains("aero.cd00") && e.contains("aero.cd0"), "{e}");
    let spec = spec_with(
        vec![normal(
            "constraints.Supercruise-ish Mach 1.2 at 30k.mach",
            0.02,
        )],
        50,
        Sampling::Lhs,
    );
    study::run(&p, &spec, &RunOptions::default(), None).unwrap();
}

#[test]
fn example_project_declares_a_valid_uncertainty_table_that_survives_a_round_trip() {
    let text = include_str!("../../../examples/uncertainty_fighter.toml");
    let p = Project::from_toml(text).unwrap();
    let spec = UncertaintySpec::from_project(&p).unwrap().unwrap();
    assert_eq!(spec.inputs.len(), 8);
    assert_eq!(spec.correlations.len(), 1);
    let again = Project::from_toml(&toml::to_string(&p).unwrap()).unwrap();
    assert_eq!(
        UncertaintySpec::from_project(&again).unwrap().unwrap(),
        spec
    );
    // Unknown keys inside the table are rejected by name.
    let bad = text.replace("reliability = 0.95", "reliabilty = 0.95");
    let p = Project::from_toml(&bad).unwrap();
    assert!(UncertaintySpec::from_project(&p)
        .unwrap_err()
        .to_string()
        .contains("reliabilty"));
}

#[test]
fn presets_build_a_runnable_study_for_every_example_class() {
    for text in [
        include_str!("../../../examples/fighter.toml"),
        include_str!("../../../examples/turboprop_trainer.toml"),
        include_str!("../../../examples/weights_raymer.toml"),
        include_str!("../../../examples/aero_cfd_fighter.toml"),
    ] {
        let p = Project::from_toml(text).unwrap();
        let spec = UncertaintySpec {
            inputs: acd_uncertainty::presets::default_inputs(&p),
            samples: 60,
            ..Default::default()
        };
        assert!(spec.inputs.len() >= 5, "{}", p.name);
        let r = study::run(&p, &spec, &RunOptions::default(), None).unwrap();
        assert!(r.mass.mean > 0.0, "{}", p.name);
    }
}
