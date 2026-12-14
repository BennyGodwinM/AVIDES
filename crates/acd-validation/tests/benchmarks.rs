//! End-to-end benchmarks: each real aircraft redesigned from its public requirements stays within
//! the documented tolerance of the published figures. The same cases run under `acd benchmark`.

use acd_validation::benchmark::{run, CASES};

#[test]
fn every_benchmark_is_within_tolerance() {
    let mut failures = Vec::new();
    for c in CASES {
        let r = run(c).unwrap();
        println!("{}", r.text());
        if !r.pass() {
            failures.push(c.id);
        }
    }
    assert!(failures.is_empty(), "outside tolerance: {failures:?}");
}

#[test]
fn project_files_hold_requirements_only() {
    // No published figure may be an input: the project files must not state them.
    for c in CASES {
        for banned in [
            "mtow",
            "oew",
            "empty_weight",
            "wing_area",
            "takeoff_weight =",
        ] {
            assert!(
                !c.project
                    .lines()
                    .any(|l| l.trim_start().starts_with(banned)),
                "{}: project file sets {banned}",
                c.id
            );
        }
    }
}

#[test]
fn every_published_figure_names_a_source() {
    for c in CASES {
        for p in c.published {
            assert!(!p.source.is_empty(), "{}", c.id);
        }
    }
}
